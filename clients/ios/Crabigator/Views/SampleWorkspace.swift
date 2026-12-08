import Foundation
import SwiftUI

enum CliAgent: String, CaseIterable, Identifiable {
    case claude, codex, opencode, grok, antigravity
    var id: String { rawValue }
    var name: String {
        switch self {
        case .claude: "Claude Code"
        case .codex: "Codex"
        case .opencode: "OpenCode"
        case .grok: "Grok"
        case .antigravity: "Antigravity"
        }
    }
    var command: String {
        self == .claude ? "crabigator" : "crabigator \(rawValue)"
    }
    var previewFlow: SessionFlow {
        switch self {
        case .claude:
            SessionFlow(["scene": "balloon", "seed": 109, "hue": 210.0, "level": 3.5, "waiting": false, "night": false, "tint": "normal", "boost": 0.0])!
        case .codex:
            SessionFlow(["scene": "starship", "seed": 317, "hue": 205.0, "level": 5.0, "waiting": false, "night": false, "tint": "normal", "boost": 0.0])!
        case .opencode:
            SessionFlow(["scene": "fire", "seed": 412, "hue": 45.0, "level": 6.0, "waiting": false, "night": false, "tint": "normal", "boost": 0.0])!
        case .grok:
            SessionFlow(["scene": "train", "seed": 737, "hue": 290.0, "level": 7.0, "waiting": false, "night": false, "tint": "normal", "boost": 0.0])!
        case .antigravity:
            SessionFlow(["scene": "surf", "seed": 88, "hue": 155.0, "level": 5.5, "waiting": false, "night": false, "tint": "normal", "boost": 0.0])!
        }
    }
    var previewMark: (glyph: String, fg: String, bg: String) {
        switch self {
        case .claude: ("╱◆╲", "#180e09", "#c8752c")
        case .codex: ("⢸⣿⡇", "#0c1320", "#79b8ff")
        case .opencode: ("ᛝ", "#5FD7FF", "#17333D")
        case .grok: ("◆", "#AF87FF", "#2A2440")
        case .antigravity: ("¬‿¬", "#AFFFD7", "#243B35")
        }
    }
    var shareCommandsBlock: String {
        "npm install -g crabigator\n\(command)\ncrabigator pair"
    }
    static let installCommand = "npm install -g crabigator"
    static let pairCommand = "crabigator pair"
    static let oneStepMacPairCommand = "open \"crabigator://pair?code=$(crabigator pair)\""
}

/// Offline sample sessions for the pre-pairing 3-mode demo (`Topline`, `List`, `PRs`).
/// Never opens a socket, touches `Credentials`, or writes saved `Preferences`.
@MainActor final class SampleWorkspace: ObservableObject {
    @Published var sessions: [Session] = []
    @Published var prs: [PullRequest] = []
    @Published var screens: [String: String] = [:]
    @Published var details: [String: [String: JSON]] = [:]
    @Published var prompts: [String: JSON] = [:]
    @Published var preferences = SampleWorkspace.defaultPreferences()
    @Published var hasChanges = false
    let ordering = RosterOrder()

    private struct PromptOutcome {
        var label: String
        var reply: String
        var followUp: String
        var nextState: String
        var nextTopline: String
    }
    private var outcomes: [String: [PromptOutcome]] = [:]

    init() { reset() }

    static func defaultPreferences() -> Preferences {
        var prefs = Preferences()
        prefs.boardRecaps = true
        for set in [Preferences.Shown.listRow, .boardRow] {
            for key in ["recap", "flow", "context", "git"] where !prefs.shows(key, in: set) {
                prefs.toggle(key, in: set)
            }
        }
        if !prefs.shows("context", in: .sessionStats) {
            prefs.toggle("context", in: .sessionStats)
        }
        return prefs
    }

    func updateOrder() {
        ordering.update(sessions, prs: prs, prefs: preferences)
    }

    func prs(for sessionID: String) -> [PullRequest] {
        prs.filter { $0.sessions.contains { $0.id == sessionID } }
    }

    func reset() {
        let now = Int(Date().timeIntervalSince1970)
        func makeSession(
            id: String, title: String, topline: String, machine: String, repo: String,
            branch: String, platform: String, state: String, minutes: Int,
            mark: (String, String, String), recap: String,
            workSeconds: Int, thinkingSeconds: Int, tools: Int, compactions: Int = 0,
            uncommitted: Int = 0, additions: Int = 0, deletions: Int = 0,
            contextUsed: Int, contextLimit: Int, active: Bool = true,
            flow: (scene: String, seed: Int, hue: Double, level: Double, tint: String)? = nil
        ) -> JSON {
            let promptAt = now - minutes * 60
            let completionAt = min(now, promptAt + 45)
            let needsYou = active && (state == "question" || state == "permission")
            var out: JSON = [
                "session_id": id,
                "title": title,
                "device_name": machine,
                "repo_owner": "acme",
                "repo_name": repo,
                "cwd": (machine == "linux-dev" ? "/srv/work/" : "~/projects/") + repo,
                "branch": branch,
                "state": state,
                "platform": platform,
                "active": active,
                "session_mark": ["glyph": mark.0, "fg_hex": mark.1, "bg_hex": mark.2],
                "started_at": now - workSeconds,
                "ended_at": active ? 0 : completionAt,
                "prompts_changed_at": promptAt,
                "completions_changed_at": completionAt,
                "uncommitted": uncommitted,
                "additions": additions,
                "deletions": deletions,
                "stats": [
                    "work_seconds": workSeconds,
                    "thinking_seconds": thinkingSeconds,
                    "tools": tools,
                    "compressions": compactions,
                    "prompts": max(3, tools / 5),
                    "completions": max(2, tools / 5 - (needsYou ? 1 : 0)),
                    "context_used": contextUsed,
                    "context_limit": contextLimit,
                ],
                "recap": ["headline": recap, "generated_at": completionAt * 1000],
                "topline": ["text": topline, "kind": needsYou ? state : (state == "thinking" ? "working" : "done"), "needs_you": needsYou, "updated_at": completionAt],
            ]
            if let flow {
                out["flow"] = [
                    "scene": flow.scene,
                    "seed": flow.seed,
                    "hue": flow.hue,
                    "level": flow.level,
                    "waiting": needsYou,
                    "night": false,
                    "tint": flow.tint,
                    "boost": 0.0,
                ]
            }
            return out
        }

        let rawSessions: [JSON] = [
            makeSession(
                id: "sample-retry", title: "Webhook delivery retries",
                topline: "Asking whether failed webhooks retry with backoff",
                machine: "ClayBook", repo: "billing-api", branch: "webhook-backoff",
                platform: "claude", state: "question", minutes: 4,
                mark: ("╱◆╲", "#180e09", "#c8752c"),
                recap: "Retry queue and dead-letter table ready.",
                workSeconds: 1320, thinkingSeconds: 840, tools: 38,
                uncommitted: 4, additions: 148, deletions: 32,
                contextUsed: 186_000, contextLimit: 1_000_000,
                flow: ("balloon", 109, 210, 3.0, "normal")
            ),
            makeSession(
                id: "sample-migrate", title: "Invoice lookup index",
                topline: "Waiting to run database migration on staging",
                machine: "Mac Studio", repo: "billing-api", branch: "invoice-idx",
                platform: "codex", state: "permission", minutes: 9,
                mark: ("⢸⣿⡇", "#0c1320", "#79b8ff"),
                recap: "Composite index migration ready for staging.",
                workSeconds: 960, thinkingSeconds: 540, tools: 19,
                uncommitted: 2, additions: 42, deletions: 4,
                contextUsed: 94_000, contextLimit: 258_000,
                flow: ("starship", 317, 205, 4.0, "normal")
            ),
            makeSession(
                id: "sample-mobile", title: "Live updates for mobile",
                topline: "Streaming socket tests running on Android",
                machine: "Mac Studio", repo: "mobile-app", branch: "mobile-realtime",
                platform: "claude", state: "thinking", minutes: 2,
                mark: ("◆", "#AF87FF", "#2A2440"),
                recap: "Events arrive live over WebSocket with a new-items pill.",
                workSeconds: 4680, thinkingSeconds: 1860, tools: 74, compactions: 1,
                uncommitted: 3, additions: 412, deletions: 88,
                contextUsed: 312_000, contextLimit: 1_000_000,
                flow: ("train", 737, 290, 8.0, "normal")
            ),
            makeSession(
                id: "sample-dark", title: "Dark palette for charts",
                topline: "Resolving rebase conflict in theme tokens",
                machine: "linux-dev", repo: "web-console", branch: "dark-charts",
                platform: "antigravity", state: "thinking", minutes: 18,
                mark: ("¬‿¬", "#AFFFD7", "#243B35"),
                recap: "High context (88%) turns the Flow scene blue.",
                workSeconds: 7440, thinkingSeconds: 3120, tools: 129, compactions: 2,
                uncommitted: 5, additions: 640, deletions: 212,
                contextUsed: 884_000, contextLimit: 1_000_000,
                flow: ("surf", 88, 155, 5.5, "blue")
            ),
            makeSession(
                id: "sample-sync", title: "Fix flaky sync test",
                topline: "Merged PR #209 after replacing timer sleep",
                machine: "ClayBook", repo: "mobile-app", branch: "fix-sync-test",
                platform: "opencode", state: "complete", minutes: 52,
                mark: ("ᛝ", "#5FD7FF", "#17333D"),
                recap: "Test now awaits the sync ack instead of sleeping 500ms.",
                workSeconds: 2040, thinkingSeconds: 660, tools: 28,
                uncommitted: 0, additions: 24, deletions: 31,
                contextUsed: 64_000, contextLimit: 200_000,
                flow: ("fire", 412, 45, 2.0, "normal")
            ),
            makeSession(
                id: "sample-notes", title: "Draft release notes",
                topline: "Saved v1.3 release notes draft",
                machine: "linux-dev", repo: "web-console", branch: "main",
                platform: "claude", state: "complete", minutes: 300,
                mark: ("❖", "#FF87D7", "#3D2437"),
                recap: "Drafted notes for the next release in CHANGELOG.md.",
                workSeconds: 720, thinkingSeconds: 240, tools: 9,
                uncommitted: 0, additions: 56, deletions: 2,
                contextUsed: 42_000, contextLimit: 1_000_000, active: false,
                flow: ("earthrise", 512, 95, 1.0, "normal")
            ),
        ]

        func makePR(_ repo: String, _ number: Int, _ title: String, sessionIndex: Int, _ extra: JSON) -> JSON {
            let row = rawSessions[sessionIndex]
            return [
                "owner": "acme",
                "repo": repo,
                "number": number,
                "sessions": [row],
                "pr": extra.merging([
                    "title": title,
                    "primary": true,
                    "branch": row.text("branch"),
                    "updated_at": row.int("prompts_changed_at") * 1000,
                ]) { _, new in new },
            ]
        }

        let rawPRs: [JSON] = [
            makePR("billing-api", 418, "Retry failed webhooks on transient 5xx", sessionIndex: 0, [
                "state": "OPEN", "additions": 148, "deletions": 32, "checks_total": 8,
                "unresolved_comments": 2, "mergeable": "MERGEABLE",
            ]),
            makePR("billing-api", 415, "Add composite org and created_at index", sessionIndex: 1, [
                "state": "OPEN", "additions": 42, "deletions": 4, "checks_total": 6,
                "review_decision": "APPROVED", "mergeable": "MERGEABLE",
            ]),
            makePR("mobile-app", 217, "Stream live feed updates with pill indicator", sessionIndex: 2, [
                "state": "OPEN", "additions": 412, "deletions": 88, "checks_total": 5,
                "checks_pending": 1, "unresolved_comments": 1, "mergeable": "MERGEABLE",
            ]),
            makePR("web-console", 87, "Dark theme contrast pass for analytics charts", sessionIndex: 3, [
                "state": "OPEN", "additions": 640, "deletions": 212, "checks_total": 5,
                "checks_failed": 1, "unresolved_comments": 3, "review_decision": "CHANGES_REQUESTED",
                "mergeable": "CONFLICTING",
            ]),
            makePR("mobile-app", 209, "Await sync ack instead of fixed sleep", sessionIndex: 4, [
                "state": "MERGED", "additions": 24, "deletions": 31, "checks_total": 4,
            ]),
        ]

        sessions = rawSessions.map(Session.init)
        prs = rawPRs.map(PullRequest.init)

        screens = [
            "sample-retry":
                "\u{1b}[2mSample session · Claude Code · ClayBook\u{1b}[0m\n\n" +
                Self.promptLine("Make webhook retries resilient to short gateway outages.") + "\n\n" +
                "\u{1b}[32m●\u{1b}[0m Updated \u{1b}[1msrc/webhooks/dispatch.ts\u{1b}[0m — retry queue and dead-letter table ready.\n" +
                "\u{1b}[32m  + const MAX_ATTEMPTS = 4;\u{1b}[0m\n" +
                "\u{1b}[32m  + await enqueueRetry(event.id, nextWindow(attempt));\u{1b}[0m\n\n" +
                "  \u{1b}[32m✓\u{1b}[0m 12 tests passed   \u{1b}[32m+148\u{1b}[0m \u{1b}[31m−32\u{1b}[0m\n\n" +
                "\u{1b}[38;5;208m●\u{1b}[0m Before I wire the schedule, how should failed deliveries back off?",
            "sample-migrate":
                "\u{1b}[2mSample session · Codex · Mac Studio\u{1b}[0m\n\n" +
                Self.promptLine("Add the composite index and verify the query plan on staging.") + "\n\n" +
                "\u{1b}[36m•\u{1b}[0m Created \u{1b}[1mmigrations/0047_invoice_idx.sql\u{1b}[0m\n" +
                "\u{1b}[32m  + CREATE INDEX CONCURRENTLY idx_invoices_org_created\u{1b}[0m\n" +
                "\u{1b}[32m  +   ON invoices (org_id, created_at DESC);\u{1b}[0m\n\n" +
                "\u{1b}[33m!\u{1b}[0m Ready to run on staging and inspect \u{1b}[1mEXPLAIN ANALYZE\u{1b}[0m.",
            "sample-mobile":
                "\u{1b}[2mSample session · Claude Code · Mac Studio\u{1b}[0m\n\n" +
                Self.promptLine("Keep the feed pinned when new items arrive off-screen.") + "\n\n" +
                "\u{1b}[32m●\u{1b}[0m Updated \u{1b}[1mShared/SocketClient.swift\u{1b}[0m\n" +
                "\u{1b}[31m  − self.reloadVisible()\u{1b}[0m\n" +
                "\u{1b}[32m  + self.bufferIncoming(events)\u{1b}[0m\n\n" +
                "\u{1b}[36m✻\u{1b}[0m Running ReconnectTests (11/14 passed)…",
            "sample-dark":
                "\u{1b}[2mSample session · Antigravity · linux-dev\u{1b}[0m\n\n" +
                Self.promptLine("Rebase dark-charts onto main and fix the contrast snapshot.") + "\n\n" +
                "\u{1b}[36m◆\u{1b}[0m Context window at \u{1b}[31m884k / 1M (88%)\u{1b}[0m — Flow scene turns blue automatically.\n" +
                "\u{1b}[31m  − gridStroke: \"#d0d7de\",\u{1b}[0m\n" +
                "\u{1b}[32m  + gridStroke: \"rgba(230,237,243,0.09)\",\u{1b}[0m\n\n" +
                "\u{1b}[36m✻\u{1b}[0m Regenerating chart visual snapshot…",
            "sample-sync":
                "\u{1b}[2mSample session · OpenCode · ClayBook\u{1b}[0m\n\n" +
                Self.promptLine("Deflake testDeltaSync in CI.") + "\n\n" +
                "\u{1b}[32m●\u{1b}[0m Replaced fixed 500ms sleep with explicit sync ack.\n\n" +
                "  \u{1b}[32m✓\u{1b}[0m 18 tests passed   \u{1b}[32m+24\u{1b}[0m \u{1b}[31m−31\u{1b}[0m\n\n" +
                "\u{1b}[35mPR #209 · Merged\u{1b}[0m",
            "sample-notes":
                "\u{1b}[2mSample session · Claude Code · linux-dev · Ended\u{1b}[0m\n\n" +
                Self.promptLine("Draft the v1.3 release notes.") + "\n\n" +
                "\u{1b}[32m●\u{1b}[0m Saved summary to \u{1b}[1mCHANGELOG.md\u{1b}[0m. Ended transcripts remain readable.",
        ]

        let retryFiles: [JSON] = [
            ["path": "src/webhooks/dispatch.ts", "status": "M", "additions": 94, "deletions": 18],
            ["path": "src/webhooks/dead_letter.ts", "status": "A", "additions": 42, "deletions": 0],
            ["path": "tests/webhooks.test.ts", "status": "M", "additions": 12, "deletions": 14],
        ]
        let retrySymbols: [JSON] = [
            ["name": "dispatchWebhook", "kind": "fn", "additions": 62, "deletions": 14],
            ["name": "nextRetryWindow", "kind": "fn", "additions": 32, "deletions": 4],
        ]
        let migrateFiles: [JSON] = [
            ["path": "migrations/0047_invoice_idx.sql", "status": "A", "additions": 18, "deletions": 0],
            ["path": "src/queries/invoices.ts", "status": "M", "additions": 24, "deletions": 4],
        ]
        let mobileFiles: [JSON] = [
            ["path": "Views/LiveFeed.swift", "status": "M", "additions": 210, "deletions": 44],
            ["path": "Shared/SocketClient.swift", "status": "M", "additions": 162, "deletions": 38],
            ["path": "Tests/ReconnectTests.swift", "status": "A", "additions": 40, "deletions": 6],
        ]
        let darkFiles: [JSON] = [
            ["path": "src/charts/palette.ts", "status": "M", "additions": 182, "deletions": 94],
            ["path": "src/charts/Sparkline.tsx", "status": "M", "additions": 96, "deletions": 31],
        ]

        let filesByID: [String: [JSON]] = [
            "sample-retry": retryFiles,
            "sample-migrate": migrateFiles,
            "sample-mobile": mobileFiles,
            "sample-dark": darkFiles,
            "sample-sync": [["path": "Tests/SyncTests.swift", "status": "M", "additions": 24, "deletions": 31]],
            "sample-notes": [["path": "CHANGELOG.md", "status": "M", "additions": 56, "deletions": 2]],
        ]
        let symbolsByID: [String: [JSON]] = [
            "sample-retry": retrySymbols,
            "sample-migrate": [["name": "listOrgInvoices", "kind": "fn", "additions": 24, "deletions": 4]],
            "sample-mobile": [["name": "SocketClient", "kind": "class", "additions": 162, "deletions": 38]],
            "sample-dark": [["name": "resolveSeriesTone", "kind": "fn", "additions": 44, "deletions": 18]],
            "sample-sync": [["name": "testDeltaSync", "kind": "fn", "additions": 24, "deletions": 31]],
        ]

        var nextDetails: [String: [String: JSON]] = [:]
        for (index, raw) in rawSessions.enumerated() {
            let session = sessions[index]
            var entry: [String: JSON] = [
                "stats": raw.object("stats").merging([
                    "prompts_changed_at": session.promptAt,
                    "completions_changed_at": session.completionAt,
                ]) { _, new in new },
                "recap": ["latest": [
                    "headline": session.recap,
                    "generated_at": session.recapAt * 1000,
                    "bullets": ["Sample data: nothing here came from a computer."],
                ]],
                "git": ["branch": session.branch, "is_repo": true, "files": filesByID[session.id] ?? []],
                "commit_history": ["history": [["short_hash": "a1b2c3d", "subject": session.title, "timestamp": session.promptAt - 600]]],
            ]
            if let syms = symbolsByID[session.id] {
                entry["changes"] = ["by_language": [["changes": syms]]]
            }
            if let flow = raw["flow"] as? JSON {
                entry["flow"] = flow
            }
            nextDetails[session.id] = entry
        }
        details = nextDetails

        prompts = [
            "sample-retry": [
                "prompt_type": "question",
                "current_question": 0,
                "questions": [[
                    "question": "How should failed deliveries back off?",
                    "allows_other": true,
                    "options": [
                        ["label": "Exponential backoff (1m, 5m, 30m)", "description": "Recommended for transient 5xx outages"],
                        ["label": "Fixed 2-minute intervals", "description": "Simpler alerting, higher retry volume"],
                        ["label": "Retry once, then dead-letter", "description": "Surfaces broken customer endpoints faster"],
                    ],
                ]],
            ],
            "sample-migrate": [
                "prompt_type": "permission",
                "tool_name": "Bash",
                "tool_input": ["command": "psql \"$STAGING_DB\" -f migrations/0047_invoice_idx.sql"],
                "options": [
                    ["label": "Allow once", "description": "Run this migration on staging", "value": "1"],
                    ["label": "Allow for session", "description": "Permit staging psql commands", "value": "2"],
                    ["label": "Deny", "description": "Stay paused and wait for guidance", "value": "3"],
                ],
            ],
        ]

        outcomes = [
            "sample-retry": [
                PromptOutcome(label: "Exponential backoff (1m, 5m, 30m)", reply: "Exponential backoff (1m, 5m, 30m)", followUp: "Wiring 1m → 5m → 30m retry windows and updating worker tests…", nextState: "thinking", nextTopline: "Adding exponential backoff to webhook retries"),
                PromptOutcome(label: "Fixed 2-minute intervals", reply: "Fixed 2-minute intervals", followUp: "Setting a fixed 120s retry interval and updating worker tests…", nextState: "thinking", nextTopline: "Adding fixed 2-minute webhook retry interval"),
                PromptOutcome(label: "Retry once, then dead-letter", reply: "Retry once, then dead-letter", followUp: "Adding single retry pass with immediate dead-letter alert…", nextState: "thinking", nextTopline: "Adding single retry pass before dead-letter"),
            ],
            "sample-migrate": [
                PromptOutcome(label: "Allow once", reply: "Allow once", followUp: "CREATE INDEX CONCURRENTLY finished in 312ms — checking EXPLAIN plan…", nextState: "thinking", nextTopline: "Running staging migration and EXPLAIN ANALYZE"),
                PromptOutcome(label: "Allow for session", reply: "Allow for session", followUp: "CREATE INDEX finished in 312ms — Index Scan cost 0.42..8.44.", nextState: "thinking", nextTopline: "Verified staging index query plan"),
                PromptOutcome(label: "Deny", reply: "Deny", followUp: "Skipped staging run. Ready for your next instruction.", nextState: "complete", nextTopline: "Skipped staging migration — awaiting instructions"),
            ],
        ]

        hasChanges = false
        updateOrder()
    }

    func handlePromptAction(_ action: TerminalAction, for sessionID: String) {
        let steps = action.body.array("steps")
        let texts = steps.compactMap { step -> String? in
            step.text("type") == "text" ? step.text("text") : nil
        }
        // Custom free-text replies send the "other" index digit followed by the user's answer.
        if let custom = texts.last, texts.count > 1, !custom.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            applyAnswer(
                sessionID: sessionID,
                reply: custom.trimmingCharacters(in: .whitespacesAndNewlines),
                followUp: "Sample answer received locally. Pair a computer to send real replies.",
                nextState: "thinking",
                nextTopline: "Working on your custom answer"
            )
            return
        }
        let digitText = texts.first ?? action.body.text("text")
        if let digit = Int(digitText.trimmingCharacters(in: .whitespacesAndNewlines)),
           let list = outcomes[sessionID],
           list.indices.contains(digit - 1) {
            let outcome = list[digit - 1]
            applyAnswer(
                sessionID: sessionID,
                reply: outcome.reply,
                followUp: outcome.followUp,
                nextState: outcome.nextState,
                nextTopline: outcome.nextTopline
            )
        } else if let list = outcomes[sessionID], let first = list.first {
            applyAnswer(
                sessionID: sessionID,
                reply: first.reply,
                followUp: first.followUp,
                nextState: first.nextState,
                nextTopline: first.nextTopline
            )
        }
    }

    func answer(sessionID: String, optionIndex: Int) {
        guard let list = outcomes[sessionID], list.indices.contains(optionIndex) else { return }
        let outcome = list[optionIndex]
        applyAnswer(
            sessionID: sessionID,
            reply: outcome.reply,
            followUp: outcome.followUp,
            nextState: outcome.nextState,
            nextTopline: outcome.nextTopline
        )
    }

    private func applyAnswer(sessionID: String, reply: String, followUp: String, nextState: String, nextTopline: String) {
        guard let index = sessions.firstIndex(where: { $0.id == sessionID }) else { return }
        prompts.removeValue(forKey: sessionID)
        sessions[index].state = nextState
        let now = Int(Date().timeIntervalSince1970)
        sessions[index].promptAt = now
        sessions[index].topline = SessionTopline([
            "text": nextTopline,
            "kind": nextState == "thinking" ? "working" : "done",
            "needs_you": false,
            "updated_at": now,
        ])
        let waiting = nextState != "thinking"
        sessions[index].flow?.waiting = waiting
        if var flow = details[sessionID]?["flow"] {
            flow["waiting"] = waiting
            details[sessionID]?["flow"] = flow
        }
        screens[sessionID, default: ""] +=
            "\n\n" + Self.promptLine(reply) + "\n\n" +
            "\u{1b}[36m✻\u{1b}[0m \(followUp)\n" +
            "\u{1b}[2mDemo only: your answer stayed on this device.\u{1b}[0m"
        hasChanges = true
        updateOrder()
    }

    func sendMessage(sessionID: String, text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        screens[sessionID, default: ""] +=
            "\n\n" + Self.promptLine(trimmed) + "\n\n" +
            "\u{1b}[2mDemo only: your message stayed on this device. Pair a computer to send real prompts.\u{1b}[0m"
        hasChanges = true
    }

    private static func promptLine(_ text: String) -> String {
        "\u{1b}[48;5;236m› \(text) \u{1b}[0m"
    }

    func needsYouCount(now: Int = Int(Date().timeIntervalSince1970)) -> Int {
        buildToplineBands(sessions: sessions, prsBySession: ordering.prsBySession, preferences: preferences, query: "", now: now).needsYou.count
    }
}
