import Foundation
import UserNotifications

/// Shared by the app and both notification extensions. Answers always re-fetch state.
enum NotificationContent {
    static let category = "CRABIGATOR_PROMPT"
    // Completion banners aren't answerable and must survive prompt reconciliation.
    static let completedSessionKey = "completed_session_id"
    static let completionKey = "completion_id"
    static func targetSession(_ info: [AnyHashable: Any]) -> String? {
        info[completedSessionKey] as? String ?? info["session_id"] as? String
    }
    static func completion(_ snapshot: JSON, id: String, turn: String? = nil) -> UNMutableNotificationContent {
        let content = UNMutableNotificationContent()
        let assistant = Session.assistantName(snapshot.text("platform"))
        let title = snapshot.text("title").trimmingCharacters(in: .whitespacesAndNewlines)
        content.title = assistant.isEmpty ? "Turn complete" : "\(assistant) finished"
        content.body = title.isEmpty ? "Your response is ready in session \(id.prefix(8))." : title
        content.userInfo = [completedSessionKey: id]
        if let turn { content.userInfo[completionKey] = turn }
        content.threadIdentifier = id
        content.sound = .default
        return content
    }

    /// Opening the app clears all completions. A remote dismissal must match one exact turn.
    static func completionRequests(_ requests: [UNNotificationRequest], id: String? = nil, turn: String? = nil) -> [String] {
        requests.compactMap { request in
            let info = request.content.userInfo
            guard let session = info[completedSessionKey] as? String,
                  id == nil || session == id,
                  turn == nil || info[completionKey] as? String == turn else { return nil }
            return request.identifier
        }
    }
    @discardableResult
    static func removeCompletions(id: String? = nil, turn: String? = nil) async -> Int {
        let center = UNUserNotificationCenter.current()
        let requests = await center.deliveredNotifications().map(\.request)
        let ids = completionRequests(requests, id: id, turn: turn)
        if !ids.isEmpty { center.removeDeliveredNotifications(withIdentifiers: ids) }
        return ids.count
    }

    /// If iOS coalesced silent pushes, the authenticated snapshot is authoritative.
    static func staleCompletions(_ requests: [UNNotificationRequest], id: String, snapshot: JSON) -> [String] {
        guard snapshot.keys.contains(completionKey) else { return [] }
        let current = snapshot[completionKey] as? String
        return requests.compactMap { request in
            let info = request.content.userInfo
            guard info[completedSessionKey] as? String == id, let turn = info[completionKey] as? String,
                  turn != current else { return nil }
            return request.identifier
        }
    }
    /// Keep old identifiers registered so already-delivered notifications also
    /// lose their system buttons when the app updates.
    static var extensionCategories: [String] {
        [category] + (0...3).flatMap { count in ["\(category)_\(count)_0", "\(category)_\(count)_1"] }
            + (0..<24).map { "CRABIGATOR_PROMPT_SLOT_" + String($0) }
    }
    static var questionSound: Bool {
        let defaults = Credentials.defaults
        return defaults.object(forKey: "questionSound") as? Bool
            ?? defaults.object(forKey: "notificationSound") as? Bool ?? true
    }

    static var permissionSound: Bool {
        #if targetEnvironment(macCatalyst)
        let fallback = true
        #else
        let fallback = false
        #endif
        return Credentials.defaults.object(forKey: "notificationSound") as? Bool ?? fallback
    }

    static func soundEnabled(question: Bool) -> Bool {
        question ? questionSound : permissionSound
    }

    static let detailLimit = 2000

    /// True when this build carries Apple's notification-filtering entitlement,
    /// letting the service extension silently dismiss delivered notifications.
    static var supportsFiltering: Bool {
        #if CRABIGATOR_NOTIFICATION_FILTERING
        true
        #else
        false
        #endif
    }

    static func prompt(_ snapshot: JSON) -> JSON { snapshot["prompt"] as? JSON ?? ["prompt_type": "text", "state": snapshot.text("state")] }
    /// A prompt is waiting and its desktop can still receive the answer.
    static func answerable(_ snapshot: JSON) -> Bool { snapshot.bool("attention_pending") && snapshot.bool("desktop_connected") }
    static func content(_ snapshot: JSON, id: String, silent: Bool = false) -> UNMutableNotificationContent {
        let content = UNMutableNotificationContent()
        content.title = snapshot.text("title", "Crabigator")
        let prompt = prompt(snapshot), questions = prompt.array("questions")
        if questions.count > 1 && prompt["review"] == nil { content.subtitle = "Question \(prompt.int("current_question") + 1) of \(questions.count)" }
        content.body = body(prompt)
        content.categoryIdentifier = category
        content.threadIdentifier = id
        var info: [String: Any] = ["session_id": id, "revision": snapshot.int("prompt_revision"), "page_id": PromptActions.pageID(prompt)]
        // The content extension draws this copy at once; it never leaves the device.
        if let data = try? JSONSerialization.data(withJSONObject: prompt), data.count <= 32_000 { info["prompt"] = String(decoding: data, as: UTF8.self) }
        content.userInfo = info
        let question = snapshot.text("state") == "question" || prompt.text("prompt_type") == "question"
        content.sound = !silent && soundEnabled(question: question) ? .default : nil
        content.interruptionLevel = silent ? .passive : .active
        return content
    }
    /// Page identity of a previously delivered notification, if it carried one.
    static func pageID(of request: UNNotificationRequest) -> String? {
        let info = request.content.userInfo
        if let pageID = info["page_id"] as? String, !pageID.isEmpty { return pageID }
        if let text = info["prompt"] as? String,
           let prompt = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? JSON {
            return PromptActions.pageID(prompt)
        }
        return nil
    }
    /// Whether an already-delivered notification for `id` is showing an older page
    /// (e.g., Question 1 while the session moved to Question 2 or Review) and should
    /// be silently replaced in place. Never posts when no notification is delivered.
    static func needsReplacement(delivered requests: [UNNotificationRequest], id: String, snapshot: JSON) -> Bool {
        let matching = requests.filter { $0.content.userInfo["session_id"] as? String == id }
        guard !matching.isEmpty else { return false }
        let currentRevision = snapshot.int("prompt_revision")
        let currentPage = PromptActions.pageID(prompt(snapshot))
        if matching.contains(where: { ($0.content.userInfo["revision"] as? Int) == currentRevision }) { return false }
        if matching.contains(where: {
            guard let rev = $0.content.userInfo["revision"] as? Int else { return false }
            if rev > currentRevision { return true }
            return pageID(of: $0) == currentPage
        }) { return false }
        return true
    }
    /// The question first, then every choice on one line, so a collapsed banner keeps both.
    static func body(_ prompt: JSON) -> String {
        let details = PromptActions.details(prompt)
        let labels = PromptActions.options(prompt).map { $0.text("label") }.filter { !$0.isEmpty }
        return ([PromptActions.title(prompt)] + [String(details.prefix(detailLimit)), labels.joined(separator: " · ")].filter { !$0.isEmpty }).joined(separator: "\n")
    }
    static func quickAnswers(_ prompt: JSON) -> Bool { PromptActions.details(prompt).count <= detailLimit }

    // MARK: Actions

    /// Retained for actions on notifications delivered by older app versions.
    static let open = "open"
    struct Choice: Equatable {
        var option: Int?
        var revision: Int?
    }
    /// The answer an action stands for, or nil when it was made for another session.
    /// Fallback actions carry no revision; the notification's own revision applies.
    static func choice(_ identifier: String, id: String) -> Choice? {
        let parts = identifier.split(separator: "@", maxSplits: 2, omittingEmptySubsequences: false).map(String.init)
        var choice = Choice()
        if parts.count == 3 {
            guard parts[2] == id, let revision = Int(parts[1]) else { return nil }
            choice.revision = revision
        } else if parts.count != 1 { return nil }
        if parts[0] == "reply" { return choice }
        guard parts[0].hasPrefix("option_"), let option = Int(parts[0].dropFirst(7)), option >= 0 else { return nil }
        choice.option = option
        return choice
    }

    // MARK: Categories

    /// All interaction lives in the expanded card, including typed answers.
    /// Register no system actions, so they cannot appear before the card loads.
    static func categories() -> Set<UNNotificationCategory> {
        Set(extensionCategories.map {
            UNNotificationCategory(identifier: $0, actions: [], intentIdentifiers: [],
                hiddenPreviewsBodyPlaceholder: "A session needs your attention", options: [.customDismissAction])
        })
    }
    static func register() async {
        let center = UNUserNotificationCenter.current()
        center.setNotificationCategories(categories())
        _ = await center.notificationCategories()
    }

    /// A delayed dismissal must never remove a newer question from the same session.
    /// Fallback or passive banners without a revision are always cleared for that session.
    static func resolvedRequests(_ requests: [UNNotificationRequest], id: String, resolvedRevision: Int) -> [String] {
        guard !id.isEmpty, resolvedRevision >= 0 else { return [] }
        return requests.filter {
            let shown = $0.content.userInfo
            guard shown["session_id"] as? String == id else { return false }
            guard let revision = shown["revision"] as? Int else { return true }
            return revision <= resolvedRevision
        }.map(\.identifier)
    }
    static func resolvedRequests(_ requests: [UNNotificationRequest], by info: [AnyHashable: Any]) -> [String] {
        guard let id = info["session_id"] as? String,
              let resolved = info["resolved_revision"] as? Int else { return [] }
        return resolvedRequests(requests, id: id, resolvedRevision: resolved)
    }
    @discardableResult
    static func removeResolved(id: String, resolvedRevision: Int) async -> Int {
        let center = UNUserNotificationCenter.current()
        let shown = await center.deliveredNotifications().map(\.request)
        let deliveredIds = resolvedRequests(shown, id: id, resolvedRevision: resolvedRevision)
        if !deliveredIds.isEmpty { center.removeDeliveredNotifications(withIdentifiers: deliveredIds) }
        let pending = await center.pendingNotificationRequests()
        let pendingIds = resolvedRequests(pending, id: id, resolvedRevision: resolvedRevision)
        if !pendingIds.isEmpty { center.removePendingNotificationRequests(withIdentifiers: pendingIds) }
        return deliveredIds.count + pendingIds.count
    }
    @discardableResult
    static func removeResolved(by info: [AnyHashable: Any]) async -> Int {
        if let session = info["clear_completed_session_id"] as? String,
           let turn = info[completionKey] as? String, !session.isEmpty, !turn.isEmpty {
            return await removeCompletions(id: session, turn: turn)
        }
        guard let id = info["session_id"] as? String,
              let resolved = info["resolved_revision"] as? Int else { return 0 }
        return await removeResolved(id: id, resolvedRevision: resolved)
    }

    /// An alert wakes the service extension even when iOS delays silent pushes.
    /// Use that opportunity to clear answered questions from other sessions too.
    static func removeStale(excluding id: String, timeout: Duration = .milliseconds(1200)) async {
        let center = UNUserNotificationCenter.current()
        let requests = await center.deliveredNotifications().map(\.request)
        let ids = Set(requests.compactMap { targetSession($0.content.userInfo) }).subtracting([id, ""])
        guard !ids.isEmpty else { return }
        // Cleanup must not hold a new alert behind another session's slow request.
        await withTaskGroup(of: Void.self) { work in
            work.addTask {
                await withTaskGroup(of: Void.self) { group in
                    for session in ids {
                        group.addTask {
                            do {
                                let snapshot = try await API.shared.snapshot(session)
                                guard !Task.isCancelled else { return }
                                var matching = staleCompletions(requests, id: session, snapshot: snapshot)
                                if !answerable(snapshot) {
                                    matching += resolvedRequests(requests, id: session, resolvedRevision: snapshot.int("prompt_revision"))
                                }
                                if !matching.isEmpty { center.removeDeliveredNotifications(withIdentifiers: matching) }
                            } catch {
                                // Keep the notification if its state could not be read.
                            }
                        }
                    }
                }
            }
            work.addTask { try? await Task.sleep(for: timeout) }
            await work.next()
            work.cancelAll()
        }
    }

    static func remove(id: String) async {
        let center = UNUserNotificationCenter.current()
        let shown = await center.deliveredNotifications()
        center.removeDeliveredNotifications(withIdentifiers: shown.filter { $0.request.content.userInfo["session_id"] as? String == id }.map { $0.request.identifier })
        center.removePendingNotificationRequests(withIdentifiers: [id])
    }
}

enum PromptAnswer {
    /// Answers only the revision the person saw, or a later repaint of the page
    /// they saw (`seen`). A changed, answered or disconnected prompt throws 409
    /// before anything reaches the terminal. Returns the revision answered.
    @discardableResult
    static func send(_ id: String, revision: Int, seen: JSON? = nil, option: Int? = nil, text: String? = nil, submit: Bool = false, toggling: [Int] = [], navigate: Int? = nil) async throws -> Int {
        let snap = try await API.shared.snapshot(id)
        let prompt = NotificationContent.prompt(snap), current = snap.int("prompt_revision")
        guard NotificationContent.answerable(snap), current == revision || seen.map({ PromptActions.samePage($0, prompt) }) == true else {
            throw APIError(status: 409, message: "This question has changed or was already answered.")
        }
        let action = try PromptActions.action(prompt, option: option, text: text, submit: submit, toggling: toggling, navigate: navigate)
        try await API.shared.action(id, action, revision: current)
        return current
    }
}
