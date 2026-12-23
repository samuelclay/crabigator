import SwiftUI
import OSLog

@MainActor final class SessionStream: ObservableObject {
    @Published var selected: Session?
    @Published var screen = ""
    @Published var history = ""
    @Published var screenLoaded = false
    @Published var historyLoaded = false
    @Published var connected = false
    @Published var desktopStatusKnown = false
    @Published var sending = false
    @Published var prompt: JSON?
    @Published var revision: Int?
    @Published var suggestion: String?
    @Published var details: [String: JSON] = [:]
    @Published var error: String?
    private var task: Task<Void, Never>?, heartbeat: Task<Void, Never>?, promptTask: Task<Void, Never>?
    private var socket: URLSessionWebSocketTask?
    private var terminalTask: Task<Void, Never>?, screenWatchdog: Task<Void, Never>?
    private var socketScreenReceived = false, socketHistoryReceived = false
    private var historyRevision = 0
    private var inputReported = false
    private let log = Logger(subsystem: "com.newsblur.crabigator", category: "TerminalStream")
    private var generation = 0, snapshotRequest = 0
    private let api = API.shared
    var foreground = false

    func select(_ session: Session) {
        if selected?.id == session.id { return }
        inputReported = false
        stop(); selected = session; screen = ""; history = ""; screenLoaded = false; historyLoaded = false
        prompt = nil; suggestion = nil; details = [:]; error = nil; sending = false
        if foreground { start() }
    }
    func close() { stop(); selected = nil; screen = ""; history = ""; details = [:]; prompt = nil; suggestion = nil; sending = false }
    func stop() {
        generation += 1; snapshotRequest += 1; task?.cancel(); task = nil; heartbeat?.cancel(); heartbeat = nil
        promptTask?.cancel(); promptTask = nil
        terminalTask?.cancel(); terminalTask = nil; screenWatchdog?.cancel(); screenWatchdog = nil
        socket?.cancel(with: .goingAway, reason: nil); socket = nil; connected = false; desktopStatusKnown = false; revision = nil
    }
    func start() {
        #if DEBUG
        // UI regression tests hold the real loading page without changing saved credentials.
        if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_HOLD_SESSION_LOADING"] == "1" { return }
        #endif
        guard foreground, let id = selected?.id, task == nil else { return }
        let epoch = generation
        task = Task {
            while !Task.isCancelled && epoch == generation {
                do {
                    let ws = api.session.webSocketTask(with: try api.request("/api/sessions/\(id)/events"))
                    // The server caps history at 500K characters; JSON escaping can multiply its byte size.
                    ws.maximumMessageSize = 8 * 1024 * 1024
                    socket = ws; socketScreenReceived = false; socketHistoryReceived = false
                    #if DEBUG
                    if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_STALL_TERMINAL_SOCKET"] != "1" { ws.resume() }
                    #else
                    ws.resume()
                    #endif
                    log.info("Connecting terminal session \(id, privacy: .public)")
                    if terminalTask == nil { terminalTask = Task { await recoverTerminal(id: id, epoch: epoch) } }
                    screenWatchdog?.cancel()
                    screenWatchdog = Task {
                        try? await Task.sleep(for: .seconds(10))
                        guard !Task.isCancelled, epoch == generation, socket === ws, !socketScreenReceived else { return }
                        log.notice("Restarting terminal socket without a screen for \(id, privacy: .public)")
                        ws.cancel(with: .goingAway, reason: nil)
                    }
                    // Cached terminal frames must not wait for the separate HTTP metadata request.
                    schedulePromptRefresh()
                    heartbeat?.cancel()
                    heartbeat = Task {
                        while !Task.isCancelled && epoch == generation {
                            _ = try? await api.call("/api/sessions/\(id)/viewer-active", body: [:])
                            ws.sendPing { error in
                                if error != nil { ws.cancel(with: .goingAway, reason: nil) }
                            }
                            try? await Task.sleep(for: .seconds(5))
                        }
                    }
                    while !Task.isCancelled && epoch == generation {
                        let message = try await ws.receive()
                        guard epoch == generation else { return }
                        let data: Data
                        switch message { case .string(let s): data = Data(s.utf8); case .data(let d): data = d; @unknown default: continue }
                        guard let event = try? JSONSerialization.jsonObject(with: data) as? JSON else { continue }
                        receive(event)
                    }
                } catch {
                    guard !Task.isCancelled, epoch == generation else { return }
                    log.error("Terminal socket failed for \(id, privacy: .public): \(error.localizedDescription, privacy: .public)")
                    screenWatchdog?.cancel(); screenWatchdog = nil
                    snapshotRequest += 1; promptTask?.cancel(); promptTask = nil
                    connected = false; desktopStatusKnown = false; revision = nil; heartbeat?.cancel(); socket?.cancel(with: .goingAway, reason: nil)
                    try? await Task.sleep(for: .seconds(3))
                }
            }
        }
    }
    private func recoverTerminal(id: String, epoch: Int) async {
        let started = Date()
        while !Task.isCancelled && epoch == generation && !socketScreenReceived {
            do {
                let previousHistoryRevision = historyRevision
                let snapshot = try await api.terminalSnapshot(id)
                guard !Task.isCancelled, epoch == generation else { return }
                // A late HTTP response must never replace newer WebSocket output.
                if !socketScreenReceived, let content = snapshot["screen"] as? String {
                    if !screenLoaded { log.info("Cached terminal loaded for \(id, privacy: .public) after \(Date().timeIntervalSince(started)) seconds") }
                    screen = content; screenLoaded = true
                }
                if !socketHistoryReceived, historyRevision == previousHistoryRevision, let content = snapshot["scrollback"] as? String {
                    history = String(content.suffix(250000)); historyLoaded = true
                }
            } catch {
                guard !Task.isCancelled else { return }
                log.error("Terminal cache request failed for \(id, privacy: .public): \(error.localizedDescription, privacy: .public)")
            }
            try? await Task.sleep(for: .seconds(2))
        }
    }
    // Local turn events can arrive before the next board title.
    private func clearNewTitle() {
        guard var session = selected, session.isNew else { return }
        session.isNew = false
        session.title = session.projectKey.isEmpty ? Session.assistantName(session.platform) : session.projectKey
        selected = session
    }
    func receive(_ e: JSON) {
        switch e.text("type") {
        case "screen":
            if !socketScreenReceived { log.info("Received terminal screen for \(self.selected?.id ?? "", privacy: .public)") }
            socketScreenReceived = true; terminalTask?.cancel(); terminalTask = nil
            screenWatchdog?.cancel(); screenWatchdog = nil
            screen = e.text("content"); screenLoaded = true
        case "scrollback_history": historyRevision += 1; socketHistoryReceived = true; history = String(e.text("content").suffix(250000)); historyLoaded = true
        case "scrollback": historyRevision += 1; socketHistoryReceived = true; history = String((history + e.text("diff")).suffix(250000)); historyLoaded = true
        case "desktop_status":
            connected = e.bool("connected"); desktopStatusKnown = true
            if !connected { prompt = nil; suggestion = nil }
        // Socket replays can still contain a consumed prompt. Only the snapshot
        // knows whether it is answerable; keep the card disabled until it arrives.
        case "prompt": revision = nil
        case "state":
            let nextState = e.text("state")
            if nextState == "complete" { inputReported = false }
            if nextState != "ready" { clearNewTitle() }
            selected?.state = nextState; revision = nil
            if !["question", "permission"].contains(nextState) { prompt = nil }
            if !["ready", "complete"].contains(nextState) { suggestion = nil }
        case "stats":
            if e.int("prompts") > 0 || e.int("completions") > 0 || e.int("tools") > 0 { clearNewTitle() }
            details["stats"] = e
            let next = e.text("suggestion").trimmingCharacters(in: .whitespacesAndNewlines)
            suggestion = next.isEmpty ? nil : next
        case "git", "changes", "recap", "recap_history", "prs", "commit_history", "flow", "title_history", "topline_history": details[e.text("type")] = e
        default: break
        }
        if ["prompt", "state", "desktop_status"].contains(e.text("type")) { schedulePromptRefresh(reconcile: true) }
    }
    private func schedulePromptRefresh(reconcile: Bool = false) {
        snapshotRequest += 1
        promptTask?.cancel()
        let id = selected?.id
        promptTask = Task {
            await refreshPrompt()
            if !Task.isCancelled, reconcile, let id { await Notifications.shared.reconcile(id: id) }
        }
    }
    func refreshPrompt() async {
        guard !Task.isCancelled, let id = selected?.id else { return }
        snapshotRequest += 1; let request = snapshotRequest, epoch = generation
        do {
            #if DEBUG
            // Exercise a stalled metadata request without delaying the terminal socket.
            if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_SLOW_PROMPT"] == "1" {
                try await Task.sleep(for: .seconds(15))
            }
            #endif
            let snap = try await api.snapshot(id)
            guard !Task.isCancelled, request == snapshotRequest, epoch == generation, id == selected?.id else { return }
            prompt = NotificationContent.answerable(snap) ? snap["prompt"] as? JSON : nil
            revision = snap["prompt_revision"] as? Int; connected = snap.bool("desktop_connected"); desktopStatusKnown = true
        } catch { /* Screen streaming still works with servers without the mobile snapshot route. */ }
    }
    /// Opening a session or editing its draft clears the last completion on linked phones.
    /// The interaction signal carries no draft text.
    func interact(with id: String, opening: Bool = false) {
        guard foreground, selected?.id == id, opening || !inputReported else { return }
        inputReported = true
        Task { await NotificationContent.removeCompletions(id: id) }
        Task { _ = try? await api.call("/api/sessions/\(id)/viewer-active?interaction=1", body: [:]) }
    }

    @discardableResult
    func send(_ action: TerminalAction, guarded: Bool = false, expectedRevision: Int? = nil, completion: @escaping (Bool) -> Void = { _ in }) -> Bool {
        guard let id = selected?.id, connected, !sending else { return false }
        if guarded && (expectedRevision == nil || expectedRevision != revision) { error = "This question changed. Please review it again."; Task { await refreshPrompt() }; return false }
        snapshotRequest += 1
        let epoch = generation; sending = true; error = nil
        Task {
            defer { if epoch == generation { sending = false } }
            do {
                try await api.action(id, action, revision: guarded ? expectedRevision : nil)
                completion(true)
                if guarded { await Notifications.shared.reconcile(id: id) }
                if epoch == generation { await refreshPrompt() }
            } catch {
                completion(false)
                if epoch == generation { self.error = error.localizedDescription; if (error as? APIError)?.status == 409 { await refreshPrompt() } }
            }
        }
        return true
    }
}

@MainActor final class SessionModel: ObservableObject {
    struct SessionLaunch {
        var computer = ""
        var computerName = ""
        var path = ""
        var platform = "codex"
        var busy = false
        var message = ""
        var failed = false
        var openedID: String?

        func matches(_ session: Session, since: Int, excluding known: Set<String>) -> Bool {
            guard session.active, session.computerKey == computer, session.platform == platform,
                  !known.contains(session.id), session.startedAt >= since else { return false }
            // Compare actual working directories. A sibling worktree can share the same project root.
            return URL(fileURLWithPath: session.cwd, isDirectory: true).standardized.path
                == URL(fileURLWithPath: path, isDirectory: true).standardized.path
        }
    }
    @Published var sessionLaunch = SessionLaunch()
    private var launchTask: Task<Void, Never>?
    var boardRequest: (String, JSON?) async throws -> JSON = API.shared.call

    func stopWaitingForSession() {
        guard launchTask != nil else { return }
        launchTask?.cancel()
        launchTask = nil
        sessionLaunch = SessionLaunch()
    }

    func startSession(on source: Session, path: String, platform: String) {
        guard !sessionLaunch.busy else { return }
        let known = Set(sessions.map(\.id))
        let started = Int(Date().timeIntervalSince1970)
        let assistant = Session.assistantName(platform)
        sessionLaunch = SessionLaunch(computer: source.computerKey, computerName: source.machine, path: path,
                                      platform: platform, busy: true, message: "Starting \(assistant) on \(source.machine)…")
        launchTask = Task {
            do {
                // Only send the launch once. Polling a delayed desktop must never create a second tab.
                let result = try await boardRequest("/api/sessions/\(source.id)/spawn", ["cwd": path, "platform": platform])
                try Task.checkCancellation()
                let since = result.int("requested_at", started)
                let deadline = ContinuousClock.now + .seconds(60)
                sessionLaunch.message = "Waiting for \(assistant) to connect…"
                while ContinuousClock.now < deadline {
                    await refresh(duringLaunch: true)
                    try Task.checkCancellation()
                    let matches = sessions.filter { sessionLaunch.matches($0, since: since, excluding: known) }
                    if matches.count > 1 {
                        sessionLaunch.message = "Several new sessions match. Choose one from the list."
                        break
                    }
                    if let match = matches.first {
                        sessionLaunch = SessionLaunch(openedID: match.id)
                        navigation.conductor = false
                        select(match, order: sessions)
                        return
                    }
                    try await Task.sleep(for: .seconds(1.5))
                }
                if ContinuousClock.now >= deadline {
                    sessionLaunch.message = "\(assistant) hasn’t connected. Check \(source.machine) before starting another session."
                }
            } catch {
                guard !Task.isCancelled else { return }
                sessionLaunch.message = "\(error.localizedDescription) Check \(source.machine) before trying again."
            }
            sessionLaunch.busy = false
            sessionLaunch.failed = true
        }
    }

    struct ToplineUndo: Equatable {
        enum Kind: Equatable {
            case handled
            case done(targetDone: Bool)
        }
        var sessionID: String
        var text: String
        var kind: Kind = .handled
        var message: String {
            switch kind {
            case .handled: return "Marked as handled"
            case .done(true): return "Moved to Done"
            case .done(false): return "Moved back to Active"
            }
        }
    }
    enum RosterStatus { case loading, ready, failed }
    @Published var paired = !Credentials.shared.connection().token.isEmpty
    @Published var sessions: [Session] = []
    @Published var prs: [PullRequest] = []
    @Published var rosterStatus = RosterStatus.loading
    @Published var loading = false
    @Published var error: String?
    @Published var toplineUndo: ToplineUndo?
    @Published var preferences = Preferences.load() { didSet { preferences.save(); updateOrder() } }
    @Published var layoutVersion = 0
    @Published var selectionID: String?
    @Published var navigation = NavigationState.load() { didSet { navigation.save() } }
    @Published var pageDirection = 1
    let stream = SessionStream(), ordering = RosterOrder(), api = API.shared
    private var polling: Task<Void, Never>?
    private var undoTask: Task<Void, Never>?
    private var epoch = 0, foreground = false
    private var rosterRequest = 0
    private var restoreSelection = true
    /// A session a notification opened, selected once the roster has loaded.
    private var pendingOpen: String?
    private var drafts: [String: SessionDraft] = [:]
    func draft(for sessionID: String) -> SessionDraft {
        if let existing = drafts[sessionID] { return existing }
        let draft = SessionDraft()
        drafts[sessionID] = draft
        return draft
    }
    var origin: String { api.credentials.connection().origin }
    func start() {
        #if DEBUG
        if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_CONDUCTOR_ROSTER"] == "1" || ProcessInfo.processInfo.environment["CRABIGATOR_TEST_LAYOUT"] == "1" { return }
        #endif
        foreground = true; stream.foreground = true
        guard paired, polling == nil else { return }
        polling = Task {
            while !Task.isCancelled {
                if !sessionLaunch.busy { await refresh() }
                await stream.refreshPrompt()
                await Notifications.shared.reconcile()
                try? await Task.sleep(for: .seconds(12))
            }
        }
        stream.start()
        Notifications.shared.onToplineHandled = { [weak self] in
            Task { @MainActor [weak self] in await self?.refresh() }
        }
        Notifications.shared.onSessionStateUpdated = { [weak self] id, state in
            Task { @MainActor [weak self] in
                guard let self else { return }
                if ["thinking", "question", "permission"].contains(state),
                   self.sessions.contains(where: { $0.id == id && $0.topline?.done == true }) {
                    self.applyToplineDoneLocally(sessionID: id, done: false)
                    await self.refresh()
                }
            }
        }
        Notifications.shared.startStream()
        Task { await Notifications.shared.register(); await Notifications.shared.reconcile() }
    }
    func stop() {
        foreground = false; stream.foreground = false; epoch += 1; polling?.cancel(); polling = nil; stream.stop()
        #if !targetEnvironment(macCatalyst)
        Notifications.shared.stopStream()
        #endif
    }
    func refresh(duringLaunch: Bool = false) async {
        // A slower Topline request from before the launch must not replace the updated list.
        rosterRequest += 1
        let request = rosterRequest
        let generation = epoch
        if rosterStatus != .ready { rosterStatus = .loading }
        do {
            let path = navigation.topline && !duringLaunch ? "/api/prs/board?topline=1" : "/api/prs/board"
            let result = try await boardRequest(path, nil)
            guard !Task.isCancelled, generation == epoch, request == rosterRequest else { return }
            prs = result.array("prs").map(PullRequest.init)
            var seen = Set<String>()
            sessions = (result.array("sessions").map(Session.init) + prs.flatMap(\.sessions)).filter { !$0.id.isEmpty && seen.insert($0.id).inserted }
            if let id = stream.selected?.id, let current = sessions.first(where: { $0.id == id }),
               !current.isNew, stream.selected?.title != current.title || stream.selected?.isNew == true {
                stream.selected?.isNew = false
                stream.selected?.title = current.title
            }
            rosterStatus = .ready; error = nil; updateOrder()
            if !duringLaunch { Task { await Notifications.shared.reconcileFromBoard(sessions) } }
            if let id = pendingOpen {
                pendingOpen = nil
                if let session = sessions.first(where: { $0.id == id }) { select(session, order: sessions) }
            } else if restoreSelection {
                restoreSelection = false
                if let id = navigation.selectedID {
                    if let session = sessions.first(where: { $0.id == id }) {
                        // Keep the saved full-width/sidebar choice during restoration.
                        selectionID = id; stream.select(session)
                    } else {
                        navigation.selectedID = nil; navigation.expanded = true
                    }
                }
            }
        } catch {
            guard !Task.isCancelled, generation == epoch, request == rosterRequest else { return }
            self.error = error.localizedDescription; if rosterStatus != .ready { rosterStatus = .failed }
        }
    }
    private func updateOrder() { ordering.update(sessions, prs: prs, prefs: preferences); layoutVersion += 1 }
    /// Marks or restores a Topline recap ask as handled for the session's current turn.
    /// Live interactive `?` / `!` prompts cannot be marked handled.
    func setToplineHandled(_ session: Session, handled: Bool) {
        if handled && session.attention { return }
        applyToplineHandledLocally(sessionID: session.id, handled: handled)
        if handled {
            showToplineUndo(sessionID: session.id, text: toplineDisplayText(session), kind: .handled)
        } else if toplineUndo?.sessionID == session.id {
            dismissToplineUndo()
        }
        Task {
            do {
                _ = try await api.call("/api/sessions/\(session.id)/topline/handled", body: ["handled": handled])
            } catch {
                if toplineUndo?.sessionID == session.id { dismissToplineUndo() }
                self.error = error.localizedDescription
                await refresh()
            }
        }
    }
    func applyToplineHandledLocally(sessionID: String, handled: Bool) {
        func update(_ list: inout [Session]) {
            for i in list.indices where list[i].id == sessionID {
                guard !list[i].attention, var tl = list[i].topline else { continue }
                tl.needsYou = !handled
                tl.handled = handled
                tl.kind = handled ? "done" : "ask"
                list[i].topline = tl
            }
        }
        update(&sessions)
        for i in prs.indices { update(&prs[i].sessions) }
        updateOrder()
    }
    /// Moves a completed/idle session into or out of the Topline "Done" band
    /// until its next prompt arrives. Live prompts and actively thinking
    /// sessions cannot be moved to Done.
    func setToplineDone(_ session: Session, done: Bool, showUndo: Bool = true) {
        if done && (session.attention || session.state == "thinking") { return }
        applyToplineDoneLocally(sessionID: session.id, done: done)
        if showUndo {
            showToplineUndo(sessionID: session.id, text: toplineDisplayText(session), kind: .done(targetDone: done))
        } else if toplineUndo?.sessionID == session.id {
            dismissToplineUndo()
        }
        Task {
            do {
                _ = try await api.call("/api/sessions/\(session.id)/topline/done", body: ["done": done])
            } catch {
                if toplineUndo?.sessionID == session.id { dismissToplineUndo() }
                self.error = error.localizedDescription
                await refresh()
            }
        }
    }
    func applyToplineDoneLocally(sessionID: String, done: Bool) {
        let now = Int(Date().timeIntervalSince1970)
        func update(_ list: inout [Session]) {
            for i in list.indices where list[i].id == sessionID {
                if done && (list[i].attention || list[i].state == "thinking") { continue }
                if var tl = list[i].topline {
                    tl.done = done
                    if done {
                        tl.needsYou = false
                        tl.kind = "done"
                    }
                    list[i].topline = tl
                } else if done {
                    list[i].topline = SessionTopline(
                        text: toplineDisplayText(list[i]),
                        kind: "done",
                        needsYou: false,
                        handled: false,
                        done: true,
                        updatedAt: now
                    )
                }
            }
        }
        update(&sessions)
        for i in prs.indices { update(&prs[i].sessions) }
        updateOrder()
    }
    func undoToplineAction() {
        guard let undo = toplineUndo else { return }
        dismissToplineUndo()
        switch undo.kind {
        case .handled:
            if let session = sessions.first(where: { $0.id == undo.sessionID }) {
                setToplineHandled(session, handled: false)
            } else {
                Task {
                    _ = try? await api.call("/api/sessions/\(undo.sessionID)/topline/handled", body: ["handled": false])
                    await refresh()
                }
            }
        case .done(let targetDone):
            let revertDone = !targetDone
            if let session = sessions.first(where: { $0.id == undo.sessionID }) {
                setToplineDone(session, done: revertDone, showUndo: false)
            } else {
                Task {
                    _ = try? await api.call("/api/sessions/\(undo.sessionID)/topline/done", body: ["done": revertDone])
                    await refresh()
                }
            }
        }
    }
    func dismissToplineUndo() {
        undoTask?.cancel(); undoTask = nil
        toplineUndo = nil
    }
    private func showToplineUndo(sessionID: String, text: String, kind: ToplineUndo.Kind) {
        undoTask?.cancel()
        toplineUndo = ToplineUndo(sessionID: sessionID, text: text, kind: kind)
        undoTask = Task {
            try? await Task.sleep(for: .seconds(5.5))
            guard !Task.isCancelled else { return }
            if toplineUndo?.sessionID == sessionID { toplineUndo = nil }
        }
    }
    func select(_ session: Session, order: [Session]) {
        pendingOpen = nil
        restoreSelection = false
        navigation.selectedID = session.id; navigation.expanded = false
        pageDirection = (order.firstIndex(where: { $0.id == session.id }) ?? 0) < (order.firstIndex(where: { $0.id == selectionID }) ?? 0) ? -1 : 1
        selectionID = session.id; stream.select(session)
        stream.interact(with: session.id, opening: true)
    }
    /// Opens a session from a notification. The app may still be launching or
    /// coming to the foreground, so the next roster refresh selects it.
    func open(_ id: String) async {
        guard paired else { return }
        navigation.conductor = false
        restoreSelection = false; pendingOpen = id
        if foreground { await refresh() }
    }
    func close() { pendingOpen = nil; restoreSelection = false; navigation.selectedID = nil; navigation.expanded = true; selectionID = nil; stream.close() }
    func pair(code: String, origin: String) async {
        guard !loading else { return }; loading = true; error = nil; defer { loading = false }
        do {
            try await api.pair(code, origin: origin, name: DeviceIdentity.displayName)
            let resume = foreground; stop(); close(); sessions = []; prs = []; rosterStatus = .loading; paired = true
            if resume { start() }
        } catch { self.error = error.localizedDescription }
    }
    func unpair() async {
        do { _ = try await api.call("/api/account/logout", body: [:]); stop(); close(); api.credentials.clear(); paired = false; sessions = []; prs = []; drafts = [:]; Notifications.shared.clear() }
        catch { self.error = error.localizedDescription }
    }
}
