import Network
import UIKit
import UserNotifications

@MainActor final class Notifications {
    enum StreamAction: Equatable {
        case reconcileAll
        case removeResolved(id: String, revision: Int)
        case remove(id: String)
        case reconcile(id: String)
        case watch
    }

    static let shared = Notifications()
    var onToplineHandled: (() -> Void)?
    var onSessionStateUpdated: ((String, String) -> Void)?
    private let api = API.shared
    private var generation = 0
    private var dirty = Set<String>()
    private var tasks: [String: Task<Void, Never>] = [:]
    private var streamGeneration = 0
    private var streamTask: Task<Void, Never>?
    private var streamSocket: URLSessionWebSocketTask?
    private var streamPingTask: Task<Void, Never>?
    #if targetEnvironment(macCatalyst)
    private var activeWatchActivity: NSObjectProtocol?
    private var fallbackWatchTask: Task<Void, Never>?
    private var pathMonitor: NWPathMonitor?
    private var lastPathSatisfied: Bool?
    #endif
    // Also replaces legacy categories to remove their duplicate system actions.
    func installCategories() async { await NotificationContent.register() }
    func requestPermissionIfNeeded() async {
        let settings = await UNUserNotificationCenter.current().notificationSettings()
        guard settings.authorizationStatus == .notDetermined, !Task.isCancelled else { return }
        await requestPermission()
    }
    func requestPermission() async {
        do { _ = try await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]); UIApplication.shared.registerForRemoteNotifications(); await register() }
        catch { Credentials.defaults.set(error.localizedDescription, forKey: "pushError") }
    }
    func status() async -> String {
        let settings = await UNUserNotificationCenter.current().notificationSettings()
        if settings.authorizationStatus == .denied || settings.authorizationStatus == .notDetermined { return "Notifications off" }
        if let error = Credentials.defaults.string(forKey: "pushError"), !error.isEmpty { return error }
        return Credentials.defaults.bool(forKey: "pushConfigured") ? "Notifications on" : "Push not configured"
    }
    func register() async {
        guard !api.credentials.connection().token.isEmpty, let token = Credentials.defaults.string(forKey: "apnsToken") else { return }
        do {
            let result = try await api.call("/api/mobile/push", body: [
                "platform": "ios", "token": token, "environment": Self.pushEnvironment,
                "sound": NotificationContent.permissionSound, "question_sound": NotificationContent.questionSound,
                "supports_filter": NotificationContent.supportsFiltering,
            ])
            Credentials.defaults.set(result.bool("configured"), forKey: "pushConfigured"); Credentials.defaults.removeObject(forKey: "pushError")
        } catch { Credentials.defaults.set(error.localizedDescription, forKey: "pushError") }
    }

    /// Parses a `/api/sessions/stream` event into its notification synchronization action.
    static func streamAction(for event: JSON) -> StreamAction? {
        let type = event.text("type")
        if type == "connected" { return .reconcileAll }
        let session = event.object("session")
        let id = session.text("id")
        guard !id.isEmpty else { return nil }
        switch type {
        case "attention_cleared":
            if let revision = session["resolved_revision"] as? Int, revision >= 0 {
                return .removeResolved(id: id, revision: revision)
            }
            return .reconcile(id: id)
        case "prompt_updated":
            return .reconcile(id: id)
        case "question":
            return .watch
        case "deleted":
            return .remove(id: id)
        case "updated":
            if session["is_active"] as? Bool == false || (session["ended_at"] != nil && !(session["ended_at"] is NSNull)) {
                return .remove(id: id)
            }
            let state = session.text("state")
            if state.isEmpty { return nil }
            if ["question", "permission"].contains(state) { return .watch }
            return .reconcile(id: id)
        default:
            return nil
        }
    }

    /// Keeps a lightweight WebSocket to `/api/sessions/stream` so answered or advancing
    /// prompts update Notification Center immediately without waiting for APNs silent pushes.
    /// On Mac Catalyst this stays connected even when all windows are closed or hidden.
    func startStream() {
        #if DEBUG
        let env = ProcessInfo.processInfo.environment
        if env["CRABIGATOR_TEST_CONDUCTOR_ROSTER"] == "1" || env["CRABIGATOR_TEST_LAYOUT"] == "1" { return }
        #endif
        guard !api.credentials.connection().token.isEmpty else { stopStream(); return }
        #if targetEnvironment(macCatalyst)
        startPathMonitorIfNeeded()
        #endif
        guard streamTask == nil else { return }
        streamGeneration += 1
        let epoch = streamGeneration
        streamTask = Task {
            var backoff: Double = 1
            while !Task.isCancelled && epoch == streamGeneration {
                guard !api.credentials.connection().token.isEmpty else { break }
                do {
                    let ws = api.session.webSocketTask(with: try api.request("/api/sessions/stream"))
                    streamSocket = ws
                    ws.resume()
                    streamPingTask?.cancel()
                    streamPingTask = Task {
                        while !Task.isCancelled && epoch == streamGeneration && streamSocket === ws {
                            try? await Task.sleep(for: .seconds(25))
                            guard !Task.isCancelled, epoch == streamGeneration, streamSocket === ws else { return }
                            ws.sendPing { error in
                                if error != nil { ws.cancel(with: .goingAway, reason: nil) }
                            }
                        }
                    }
                    backoff = 1
                    while !Task.isCancelled && epoch == streamGeneration {
                        let message = try await ws.receive()
                        guard epoch == streamGeneration else { return }
                        let data: Data
                        switch message {
                        case .string(let text): data = Data(text.utf8)
                        case .data(let bytes): data = bytes
                        @unknown default: continue
                        }
                        guard let event = try? JSONSerialization.jsonObject(with: data) as? JSON else { continue }
                        await handleStreamEvent(event)
                    }
                } catch {
                    guard !Task.isCancelled && epoch == streamGeneration else { return }
                    streamPingTask?.cancel(); streamPingTask = nil
                    streamSocket?.cancel(with: .goingAway, reason: nil); streamSocket = nil
                    try? await Task.sleep(for: .seconds(backoff))
                    backoff = min(backoff * 2, 15)
                }
            }
            if epoch == streamGeneration {
                streamPingTask?.cancel(); streamPingTask = nil
                streamSocket?.cancel(with: .goingAway, reason: nil); streamSocket = nil
                streamTask = nil
            }
        }
        Task { await refreshWatchActivity() }
    }

    func stopStream() {
        streamGeneration += 1
        streamTask?.cancel(); streamTask = nil
        streamPingTask?.cancel(); streamPingTask = nil
        streamSocket?.cancel(with: .goingAway, reason: nil); streamSocket = nil
        #if targetEnvironment(macCatalyst)
        endWatchActivity()
        pathMonitor?.cancel(); pathMonitor = nil; lastPathSatisfied = nil
        #endif
    }

    func handleStreamEvent(_ event: JSON) async {
        let eventType = event.text("type")
        if eventType == "topline_handled" || eventType == "topline_done" {
            onToplineHandled?()
            return
        }
        if eventType == "updated" {
            let session = event.object("session")
            let id = session.text("id")
            let state = session.text("state")
            if !id.isEmpty && !state.isEmpty {
                onSessionStateUpdated?(id, state)
            }
        }
        guard let action = Self.streamAction(for: event) else { return }
        switch action {
        case .reconcileAll:
            await reconcile()
        case .removeResolved(let id, let revision):
            _ = await NotificationContent.removeResolved(id: id, resolvedRevision: revision)
            await refreshWatchActivity()
        case .remove(let id):
            await NotificationContent.remove(id: id)
            await refreshWatchActivity()
        case .reconcile(let id):
            let delivered = await UNUserNotificationCenter.current().deliveredNotifications()
            if delivered.contains(where: { $0.request.content.userInfo["session_id"] as? String == id }) {
                await reconcile(id: id)
            } else {
                await refreshWatchActivity()
            }
        case .watch:
            await refreshWatchActivity(expectingDelivery: true)
        }
    }

    #if targetEnvironment(macCatalyst)
    private func startPathMonitorIfNeeded() {
        guard pathMonitor == nil else { return }
        let monitor = NWPathMonitor()
        monitor.pathUpdateHandler = { [weak self] path in
            let satisfied = path.status == .satisfied
            Task { @MainActor [weak self] in
                guard let self else { return }
                let recovered = satisfied && self.lastPathSatisfied != true
                self.lastPathSatisfied = satisfied
                if recovered && !self.api.credentials.connection().token.isEmpty {
                    // After Mac sleep or Wi-Fi change, recycle any stale socket and reconcile immediately.
                    self.streamSocket?.cancel(with: .goingAway, reason: nil)
                    await self.reconcile()
                }
            }
        }
        monitor.start(queue: DispatchQueue.global(qos: .utility))
        pathMonitor = monitor
    }

    private func endWatchActivity() {
        fallbackWatchTask?.cancel(); fallbackWatchTask = nil
        if let token = activeWatchActivity {
            ProcessInfo.processInfo.endActivity(token)
            activeWatchActivity = nil
        }
    }
    #endif

    /// On Mac Catalyst, holds an anti-App-Nap activity token and a light fallback
    /// reconcile loop only while notifications sit in Notification Center. Releases both
    /// immediately once Notification Center is clear so idle background CPU stays near zero.
    func refreshWatchActivity(expectingDelivery: Bool = false) async {
        #if targetEnvironment(macCatalyst)
        guard !api.credentials.connection().token.isEmpty else { endWatchActivity(); return }
        let delivered = await UNUserNotificationCenter.current().deliveredNotifications()
        guard !delivered.isEmpty || expectingDelivery else { endWatchActivity(); return }
        if activeWatchActivity == nil {
            activeWatchActivity = ProcessInfo.processInfo.beginActivity(
                options: .userInitiatedAllowingIdleSystemSleep,
                reason: "Keep Crabigator notifications synchronized"
            )
        }
        if fallbackWatchTask == nil {
            let epoch = generation
            fallbackWatchTask = Task {
                while !Task.isCancelled && epoch == generation {
                    try? await Task.sleep(for: .seconds(15))
                    guard !Task.isCancelled, epoch == generation else { return }
                    let current = await UNUserNotificationCenter.current().deliveredNotifications()
                    if current.isEmpty {
                        endWatchActivity()
                        return
                    }
                    await reconcile()
                }
            }
        }
        #endif
    }

    func reconcile(id: String? = nil) async {
        guard !api.credentials.connection().token.isEmpty else { clear(); return }
        let epoch = generation
        if let id { await sync(id); await refreshWatchActivity(); return }
        let ids = Set(await UNUserNotificationCenter.current().deliveredNotifications().compactMap { NotificationContent.targetSession($0.request.content.userInfo) })
        // One slow session must not use the entire background execution window
        // before another session's answered notification can be removed.
        await withTaskGroup(of: Void.self) { group in
            for id in ids where !id.isEmpty {
                group.addTask { @MainActor in
                    guard epoch == self.generation else { return }
                    await self.sync(id)
                }
            }
        }
        await refreshWatchActivity()
    }

    /// Bounded reconcile for background push handlers so slow networks cannot burn
    /// Apple's 30-second background execution budget and throttle future silent pushes.
    func reconcileBackground(timeout: Duration = .seconds(5)) async {
        await withTaskGroup(of: Void.self) { group in
            group.addTask { @MainActor in await self.reconcile() }
            group.addTask { try? await Task.sleep(for: timeout) }
            await group.next()
            group.cancelAll()
        }
    }

    /// Uses an already-fetched roster snapshot to immediately remove notifications
    /// for sessions that are no longer waiting, without extra per-session requests.
    func reconcileFromBoard(_ sessions: [Session]) async {
        guard !api.credentials.connection().token.isEmpty else { return }
        let delivered = await UNUserNotificationCenter.current().deliveredNotifications()
        let ids = Set(delivered.compactMap { $0.request.content.userInfo["session_id"] as? String }).filter { !$0.isEmpty }
        guard !ids.isEmpty else { await refreshWatchActivity(); return }
        let byId = Dictionary(uniqueKeysWithValues: sessions.map { ($0.id, $0) })
        var toSync: [String] = []
        for id in ids {
            if let session = byId[id], !session.attention {
                await NotificationContent.remove(id: id)
            } else {
                toSync.append(id)
            }
        }
        let epoch = generation
        await withTaskGroup(of: Void.self) { group in
            for id in toSync {
                group.addTask { @MainActor in
                    guard epoch == self.generation else { return }
                    await self.sync(id)
                }
            }
        }
        await refreshWatchActivity()
    }

    // Release builds can also be development-signed. The profile determines APNs,
    // not the compiler's optimization configuration. Store builds use production.
    static var pushEnvironment: String {
        #if targetEnvironment(macCatalyst)
        let url: URL? = Bundle.main.bundleURL.appendingPathComponent("Contents/embedded.provisionprofile")
        let key = "com.apple.developer.aps-environment"
        #else
        let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision")
        let key = "aps-environment"
        #endif
        if let url, let data = try? Data(contentsOf: url), let environment = pushEnvironment(fromProfile: data, key: key) {
            return environment
        }
        #if targetEnvironment(simulator)
        return "sandbox"
        #else
        return "production"
        #endif
    }
    static func pushEnvironment(fromProfile data: Data, key: String) -> String? {
        guard let start = data.range(of: Data("<?xml".utf8)),
              let end = data.range(of: Data("</plist>".utf8), in: start.lowerBound..<data.endIndex),
              let profile = try? PropertyListSerialization.propertyList(from: data[start.lowerBound..<end.upperBound], format: nil) as? JSON else { return nil }
        return profile.object("Entitlements").text(key) == "development" ? "sandbox" : "production"
    }
    private func sync(_ id: String) async {
        // A hint received during a snapshot must trigger another read after that snapshot.
        // Merely awaiting the first read could leave an answered prompt on the lock screen.
        dirty.insert(id)
        if let task = tasks[id] { await task.value; return }
        let epoch = generation
        let task = Task {
            defer { if epoch == generation { tasks[id] = nil } }
            while epoch == generation && !Task.isCancelled && dirty.remove(id) != nil {
                await syncCurrent(id, generation: epoch)
            }
        }
        tasks[id] = task; await task.value
    }
    private func syncCurrent(_ id: String, generation epoch: Int) async {
        do {
            let center = UNUserNotificationCenter.current()
            let delivered = await center.deliveredNotifications().map(\.request)
            let snap = try await api.snapshot(id)
            guard epoch == generation, !Task.isCancelled else { return }
            let stale = NotificationContent.staleCompletions(delivered, id: id, snapshot: snap)
            if !stale.isEmpty { center.removeDeliveredNotifications(withIdentifiers: stale) }
            guard NotificationContent.answerable(snap) else { await NotificationContent.remove(id: id); return }
            guard NotificationContent.needsReplacement(delivered: delivered, id: id, snapshot: snap) else { return }
            // Silently replace an already-delivered banner in place when the prompt moved
            // to a newer question page (e.g., Question 1 -> Question 2 or Review).
            let content = NotificationContent.content(snap, id: id, silent: true)
            await NotificationContent.register()
            await NotificationContent.remove(id: id)
            try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: id, content: content, trigger: nil))
        } catch {
            guard epoch == generation, !Task.isCancelled else { return }
            if let error = error as? APIError, [401, 403, 404].contains(error.status) { await NotificationContent.remove(id: id) }
        }
    }
    func respond(_ response: UNNotificationResponse, id: String) async {
        let epoch = generation
        guard let choice = NotificationContent.choice(response.actionIdentifier, id: id),
              let revision = choice.revision ?? response.notification.request.content.userInfo["revision"] as? Int else { await reconcile(id: id); return }
        do {
            try await PromptAnswer.send(id, revision: revision, option: choice.option, text: (response as? UNTextInputNotificationResponse)?.userText)
            guard epoch == generation else { return }
            await NotificationContent.remove(id: id); await reconcile(id: id)
        } catch {
            guard epoch == generation else { return }
            if (error as? APIError)?.status == 409 { await reconcile(id: id); return }
            let content = UNMutableNotificationContent(); content.title = "Answer was not sent"; content.body = "Open the session to review before trying again."; content.userInfo = ["session_id": id]; content.threadIdentifier = id
            try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: id, content: content, trigger: nil))
        }
    }
    func clear() {
        generation += 1; dirty.removeAll()
        tasks.values.forEach { $0.cancel() }; tasks.removeAll()
        stopStream()
        UNUserNotificationCenter.current().removeAllDeliveredNotifications()
        UNUserNotificationCenter.current().removeAllPendingNotificationRequests()
    }
}
