import Foundation
import UserNotifications

/// Shared by the app and both notification extensions. Answers always re-fetch state.
enum NotificationContent {
    static let category = "CRABIGATOR_PROMPT"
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

    static func prompt(_ snapshot: JSON) -> JSON { snapshot["prompt"] as? JSON ?? ["prompt_type": "text", "state": snapshot.text("state")] }
    /// A prompt is waiting and its desktop can still receive the answer.
    static func answerable(_ snapshot: JSON) -> Bool { snapshot.bool("attention_pending") && snapshot.bool("desktop_connected") }
    static func content(_ snapshot: JSON, id: String) -> UNMutableNotificationContent {
        let content = UNMutableNotificationContent()
        content.title = snapshot.text("title", "Crabigator")
        let prompt = prompt(snapshot), questions = prompt.array("questions")
        if questions.count > 1 && prompt["review"] == nil { content.subtitle = "Question \(prompt.int("current_question") + 1) of \(questions.count)" }
        content.body = body(prompt)
        content.categoryIdentifier = category
        content.threadIdentifier = id
        var info: [String: Any] = ["session_id": id, "revision": snapshot.int("prompt_revision")]
        // The content extension draws this copy at once; it never leaves the device.
        if let data = try? JSONSerialization.data(withJSONObject: prompt), data.count <= 32_000 { info["prompt"] = String(decoding: data, as: UTF8.self) }
        content.userInfo = info
        let question = snapshot.text("state") == "question" || prompt.text("prompt_type") == "question"
        content.sound = soundEnabled(question: question) ? .default : nil
        content.interruptionLevel = .active
        return content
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
    static func resolvedRequests(_ requests: [UNNotificationRequest], by info: [AnyHashable: Any]) -> [String] {
        guard let id = info["session_id"] as? String,
              let resolved = info["resolved_revision"] as? Int, resolved >= 0 else { return [] }
        return requests.filter {
            let shown = $0.content.userInfo
            guard shown["session_id"] as? String == id, let revision = shown["revision"] as? Int else { return false }
            return revision <= resolved
        }.map(\.identifier)
    }
    static func removeResolved(by info: [AnyHashable: Any]) async {
        let center = UNUserNotificationCenter.current()
        let shown = await center.deliveredNotifications().map(\.request)
        center.removeDeliveredNotifications(withIdentifiers: resolvedRequests(shown, by: info))
        let pending = await center.pendingNotificationRequests()
        center.removePendingNotificationRequests(withIdentifiers: resolvedRequests(pending, by: info))
    }

    /// An alert wakes the service extension even when iOS delays silent pushes.
    /// Use that opportunity to clear answered questions from other sessions too.
    static func removeStale(excluding id: String) async {
        let center = UNUserNotificationCenter.current()
        let requests = await center.deliveredNotifications().map(\.request)
        let ids = Set(requests.compactMap { $0.content.userInfo["session_id"] as? String }).subtracting([id, ""])
        // Cleanup must not hold a new alert behind another session's slow request.
        await withTaskGroup(of: Void.self) { work in
            work.addTask {
                await withTaskGroup(of: Void.self) { group in
                    for session in ids {
                        group.addTask {
                            do {
                                let snapshot = try await API.shared.snapshot(session)
                                guard !Task.isCancelled, !answerable(snapshot) else { return }
                                let resolved: [AnyHashable: Any] = ["session_id": session, "resolved_revision": snapshot.int("prompt_revision")]
                                center.removeDeliveredNotifications(withIdentifiers: resolvedRequests(requests, by: resolved))
                            } catch {
                                // Keep the notification if its state could not be read.
                            }
                        }
                    }
                }
            }
            work.addTask { try? await Task.sleep(for: .milliseconds(500)) }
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
