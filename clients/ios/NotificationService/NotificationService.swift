import UserNotifications

final class NotificationService: UNNotificationServiceExtension {
    private var handler: ((UNNotificationContent) -> Void)?
    private var fallback: UNMutableNotificationContent?
    private var work: Task<Void, Never>?
    private let lock = NSLock()
    override func didReceive(_ request: UNNotificationRequest, withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void) {
        let info = request.content.userInfo
        let completedID = info[NotificationContent.completedSessionKey] as? String
        let isDismiss = info["dismiss"] as? Bool == true
        let isSilentUpdate = info["silent_update"] as? Bool == true
        lock.lock()
        handler = contentHandler
        fallback = request.content.mutableCopy() as? UNMutableNotificationContent
        if completedID != nil {
            fallback?.sound = .default
        } else if isDismiss || isSilentUpdate {
            fallback?.sound = nil
            fallback?.interruptionLevel = .passive
        } else if let question = info["question"] as? Bool {
            fallback?.sound = NotificationContent.soundEnabled(question: question) ? .default : nil
        } else { fallback?.sound = nil }
        lock.unlock()
        work = Task {
            if let completedID {
                let turn = info[NotificationContent.completionKey] as? String
                if let snapshot = try? await API.shared.snapshot(completedID) {
                    let content = NotificationContent.completion(snapshot, id: completedID, turn: turn)
                    if let turn, snapshot.keys.contains(NotificationContent.completionKey),
                       snapshot[NotificationContent.completionKey] as? String != turn {
                        // A delayed alert arrived after the user had already interacted.
                        #if CRABIGATOR_NOTIFICATION_FILTERING
                        finish(UNNotificationContent())
                        return
                        #else
                        content.sound = nil
                        content.interruptionLevel = .passive
                        #endif
                    }
                    finish(content)
                } else { finish(fallback ?? UNMutableNotificationContent()) }
                return
            }
            guard let id = info["session_id"] as? String else { finish(fallback ?? UNMutableNotificationContent()); return }
            if isDismiss {
                let resolved = info["resolved_revision"] as? Int ?? Int.max
                _ = await NotificationContent.removeResolved(id: id, resolvedRevision: resolved)
                await NotificationContent.removeStale(excluding: id, timeout: .milliseconds(800))
                finish(Self.suppressedOrPassive(id: id))
                return
            }
            // Clear stale notifications from other sessions in parallel with fetching this prompt
            // so new alerts are not delayed while other sessions' snapshots resolve.
            let staleCleanup = Task { await NotificationContent.removeStale(excluding: id, timeout: .milliseconds(1200)) }
            do {
                let snapshot = try await API.shared.snapshot(id)
                await NotificationContent.remove(id: id)
                if NotificationContent.answerable(snapshot) {
                    let content = NotificationContent.content(snapshot, id: id, silent: isSilentUpdate)
                    if !isSilentUpdate && info["question"] as? Bool == false && !NotificationContent.soundEnabled(question: false) {
                        // If the server upgraded this silent permission to a question,
                        // its question push owns the sound.
                        content.sound = nil
                    }
                    await NotificationContent.register()
                    staleCleanup.cancel()
                    finish(content)
                } else {
                    staleCleanup.cancel()
                    finish(Self.suppressedOrPassive(id: id))
                }
            } catch {
                staleCleanup.cancel()
                finish(fallback ?? UNMutableNotificationContent())
            }
        }
    }
    override func serviceExtensionTimeWillExpire() { work?.cancel(); finish(fallback ?? UNMutableNotificationContent()) }
    private static func suppressedOrPassive(id: String) -> UNNotificationContent {
        #if CRABIGATOR_NOTIFICATION_FILTERING
        return UNNotificationContent()
        #else
        // Without Apple's notification-filtering entitlement, a service extension cannot suppress
        // an alert in transit. Make a stale arrival passive so reconciliation removes it cleanly.
        let content = UNMutableNotificationContent()
        content.title = "Crabigator"
        content.body = "This request has been resolved."
        content.interruptionLevel = .passive
        content.threadIdentifier = id
        content.userInfo = ["session_id": id]
        return content
        #endif
    }
    private func finish(_ content: UNNotificationContent) {
        lock.lock(); let callback = handler; handler = nil; lock.unlock(); callback?(content)
    }
}
