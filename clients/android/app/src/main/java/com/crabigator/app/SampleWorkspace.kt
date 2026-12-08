package com.crabigator.app

import org.json.JSONArray
import org.json.JSONObject

internal enum class CliAgent(
    val displayName: String,
    val command: String,
    val previewGlyph: String,
    val previewFg: String,
    val previewBg: String,
    val previewFlow: SessionFlow,
) {
    Claude("Claude Code", "crabigator", "╱◆╲", "#180e09", "#c8752c", SessionFlow("balloon", 109, 210.0, 3.5)),
    Codex("Codex", "crabigator codex", "⢸⣿⡇", "#0c1320", "#79b8ff", SessionFlow("starship", 317, 205.0, 5.0)),
    OpenCode("OpenCode", "crabigator opencode", "ᛝ", "#5FD7FF", "#17333D", SessionFlow("fire", 412, 45.0, 6.0)),
    Grok("Grok", "crabigator grok", "◆", "#AF87FF", "#2A2440", SessionFlow("train", 737, 290.0, 7.0)),
    Antigravity("Antigravity", "crabigator antigravity", "¬‿¬", "#AFFFD7", "#243B35", SessionFlow("surf", 88, 155.0, 5.5));

    val shareCommandsBlock: String
        get() = "$INSTALL_COMMAND\n$command\n$PAIR_COMMAND"

    companion object {
        const val INSTALL_COMMAND = "npm install -g crabigator"
        const val PAIR_COMMAND = "crabigator pair"
    }
}

internal data class SamplePromptOutcome(
    val reply: String,
    val followUp: String,
    val nextState: String,
    val nextTopline: String,
)

/** Offline state for the 3-mode demo (`Topline`, `List`, `PRs`). Never touches network or Keystore. */
internal data class SampleWorkspaceState(
    val sessions: List<Session>,
    val prs: List<PullRequest>,
    val screens: Map<String, String>,
    val details: Map<String, Map<String, JSONObject>>,
    val prompts: Map<String, JSONObject>,
    val outcomes: Map<String, List<SamplePromptOutcome>>,
    val hasChanges: Boolean = false,
) {
    fun prsFor(sessionId: String): List<PullRequest> =
        prs.filter { pr -> pr.sessions.any { it.id == sessionId } }

    fun needsYouCount(prefs: UiPreferences, now: Long = System.currentTimeMillis() / 1000): Int =
        buildToplineBands(sessions, prs, prefs, "", now).needsYou.size

    fun answer(sessionId: String, optionIndex: Int, now: Long = System.currentTimeMillis() / 1000): SampleWorkspaceState {
        val outcome = outcomes[sessionId]?.getOrNull(optionIndex) ?: return this
        return applyAnswer(sessionId, outcome.reply, outcome.followUp, outcome.nextState, outcome.nextTopline, now)
    }

    fun handlePromptAction(sessionId: String, action: PromptActions.Action, now: Long = System.currentTimeMillis() / 1000): SampleWorkspaceState {
        val steps = action.body.optJSONArray("steps")
        val texts = buildList {
            if (steps != null) {
                for (i in 0 until steps.length()) {
                    val step = steps.optJSONObject(i) ?: continue
                    if (step.optString("type") == "text") add(step.optString("text"))
                }
            }
        }
        val custom = texts.lastOrNull()?.trim().orEmpty()
        if (texts.size > 1 && custom.isNotEmpty()) {
            return applyAnswer(
                sessionId = sessionId,
                reply = custom,
                followUp = "Sample answer received locally. Pair a computer to send real replies.",
                nextState = "thinking",
                nextTopline = "Working on your custom answer",
                now = now,
            )
        }
        val digit = (texts.firstOrNull() ?: action.body.optString("text")).trim().toIntOrNull()
        val list = outcomes[sessionId].orEmpty()
        val outcome = if (digit != null && digit - 1 in list.indices) list[digit - 1] else list.firstOrNull()
        return outcome?.let { applyAnswer(sessionId, it.reply, it.followUp, it.nextState, it.nextTopline, now) } ?: this
    }

    private fun applyAnswer(
        sessionId: String,
        reply: String,
        followUp: String,
        nextState: String,
        nextTopline: String,
        now: Long,
    ): SampleWorkspaceState {
        if (sessions.none { it.id == sessionId }) return this
        val waiting = nextState != "thinking"
        val updatedSessions = sessions.map { session ->
            if (session.id != sessionId) session
            else session.copy(
                state = nextState,
                stats = session.stats.copy(promptAt = now),
                flow = session.flow?.copy(waiting = waiting),
                topline = SessionTopline(
                    text = nextTopline,
                    kind = if (nextState == "thinking") "working" else "done",
                    needsYou = false,
                    updatedAt = now,
                ),
            )
        }
        val updatedById = updatedSessions.associateBy { it.id }
        val updatedPrs = prs.map { pr ->
            pr.copy(sessions = pr.sessions.map { updatedById[it.id] ?: it })
        }
        val updatedDetails = details.toMutableMap()
        val sessionDetails = updatedDetails[sessionId]?.toMutableMap()
        val flowJson = sessionDetails?.get("flow")
        if (flowJson != null) {
            sessionDetails["flow"] = JSONObject(flowJson.toString()).put("waiting", waiting)
            updatedDetails[sessionId] = sessionDetails
        }
        val nextScreen = (screens[sessionId].orEmpty()) +
            "\n\n" + promptLine(reply) + "\n\n" +
            "\u001b[36m✻\u001b[0m $followUp\n" +
            "\u001b[2mDemo only: your answer stayed on this device.\u001b[0m"
        return copy(
            sessions = updatedSessions,
            prs = updatedPrs,
            screens = screens + (sessionId to nextScreen),
            details = updatedDetails,
            prompts = prompts - sessionId,
            hasChanges = true,
        )
    }

    fun sendMessage(sessionId: String, text: String): SampleWorkspaceState {
        val clean = text.trim()
        if (clean.isEmpty()) return this
        val nextScreen = (screens[sessionId].orEmpty()) +
            "\n\n" + promptLine(clean) + "\n\n" +
            "\u001b[2mDemo only: your message stayed on this device. Pair a computer to send real prompts.\u001b[0m"
        return copy(screens = screens + (sessionId to nextScreen), hasChanges = true)
    }

    companion object {
        private fun promptLine(text: String) = "\u001b[48;5;236m› $text \u001b[0m"

        fun defaultPreferences() = UiPreferences(
            boardRecaps = true,
            listRow = setOf("recap", "sessionTime", "thinkingTime", "promptRecency", "completionRecency", "context", "git"),
            boardRow = setOf("recap", "promptRecency", "completionRecency", "context", "git"),
            sessionStats = setOf("sessionTime", "thinkingTime", "prompts", "completions", "context"),
            listFlow = true,
            boardFlow = true,
        )

        fun create(now: Long = System.currentTimeMillis() / 1000): SampleWorkspaceState {
            fun makeSession(
                id: String, title: String, topline: String, machine: String, repo: String,
                branch: String, platform: String, state: String, minutes: Long,
                glyph: String, fg: String, bg: String, recap: String,
                workSeconds: Long, thinkingSeconds: Long, tools: Int, compactions: Int = 0,
                uncommitted: Int = 0, additions: Int = 0, deletions: Int = 0,
                contextUsed: Long, contextLimit: Long, active: Boolean = true,
                flow: SessionFlow? = null,
            ): Session {
                val promptAt = now - minutes * 60
                val completionAt = minOf(now, promptAt + 45)
                val needsYou = active && (state == "question" || state == "permission")
                val stats = SessionStats(
                    startedAt = now - workSeconds,
                    endedAt = if (active) 0 else completionAt,
                    workSeconds = workSeconds,
                    thinkingSeconds = thinkingSeconds,
                    prompts = maxOf(3, tools / 5).toLong(),
                    completions = maxOf(2, tools / 5 - if (needsYou) 1 else 0).toLong(),
                    promptAt = promptAt,
                    completionAt = completionAt,
                    tools = tools.toLong(),
                    compactions = compactions.toLong(),
                    context = ContextUsage(contextUsed, contextLimit),
                )
                return Session(
                    id = id,
                    title = title,
                    repo = "acme/$repo",
                    machine = machine,
                    state = state,
                    active = active,
                    glyph = glyph,
                    color = fg,
                    recap = recap,
                    platform = platform,
                    branch = branch,
                    background = bg,
                    stats = stats,
                    cwd = (if (machine == "linux-dev") "/srv/work/" else "~/projects/") + repo,
                    recapAt = completionAt,
                    uncommitted = uncommitted,
                    additions = additions,
                    deletions = deletions,
                    flow = flow?.copy(waiting = needsYou),
                    topline = SessionTopline(
                        text = topline,
                        kind = if (needsYou) state else if (state == "thinking") "working" else "done",
                        needsYou = needsYou,
                        updatedAt = completionAt,
                    ),
                )
            }

            val sessions = listOf(
                makeSession(
                    id = "sample-retry", title = "Webhook delivery retries",
                    topline = "Asking whether failed webhooks retry with backoff",
                    machine = "ClayBook", repo = "billing-api", branch = "webhook-backoff",
                    platform = "claude", state = "question", minutes = 4,
                    glyph = "╱◆╲", fg = "#180e09", bg = "#c8752c",
                    recap = "Retry queue and dead-letter table ready.",
                    workSeconds = 1320, thinkingSeconds = 840, tools = 38,
                    uncommitted = 4, additions = 148, deletions = 32,
                    contextUsed = 186_000, contextLimit = 1_000_000,
                    flow = SessionFlow("balloon", 109, 210.0, 3.0),
                ),
                makeSession(
                    id = "sample-migrate", title = "Invoice lookup index",
                    topline = "Waiting to run database migration on staging",
                    machine = "Mac Studio", repo = "billing-api", branch = "invoice-idx",
                    platform = "codex", state = "permission", minutes = 9,
                    glyph = "⢸⣿⡇", fg = "#0c1320", bg = "#79b8ff",
                    recap = "Composite index migration ready for staging.",
                    workSeconds = 960, thinkingSeconds = 540, tools = 19,
                    uncommitted = 2, additions = 42, deletions = 4,
                    contextUsed = 94_000, contextLimit = 258_000,
                    flow = SessionFlow("starship", 317, 205.0, 4.0),
                ),
                makeSession(
                    id = "sample-mobile", title = "Live updates for mobile",
                    topline = "Streaming socket tests running on Android",
                    machine = "Mac Studio", repo = "mobile-app", branch = "mobile-realtime",
                    platform = "claude", state = "thinking", minutes = 2,
                    glyph = "◆", fg = "#AF87FF", bg = "#2A2440",
                    recap = "Events arrive live over WebSocket with a new-items pill.",
                    workSeconds = 4680, thinkingSeconds = 1860, tools = 74, compactions = 1,
                    uncommitted = 3, additions = 412, deletions = 88,
                    contextUsed = 312_000, contextLimit = 1_000_000,
                    flow = SessionFlow("train", 737, 290.0, 8.0),
                ),
                makeSession(
                    id = "sample-dark", title = "Dark palette for charts",
                    topline = "Resolving rebase conflict in theme tokens",
                    machine = "linux-dev", repo = "web-console", branch = "dark-charts",
                    platform = "antigravity", state = "thinking", minutes = 18,
                    glyph = "¬‿¬", fg = "#AFFFD7", bg = "#243B35",
                    recap = "High context (88%) turns the Flow scene blue.",
                    workSeconds = 7440, thinkingSeconds = 3120, tools = 129, compactions = 2,
                    uncommitted = 5, additions = 640, deletions = 212,
                    contextUsed = 884_000, contextLimit = 1_000_000,
                    flow = SessionFlow("surf", 88, 155.0, 5.5, tint = "blue"),
                ),
                makeSession(
                    id = "sample-sync", title = "Fix flaky sync test",
                    topline = "Merged PR #209 after replacing timer sleep",
                    machine = "ClayBook", repo = "mobile-app", branch = "fix-sync-test",
                    platform = "opencode", state = "complete", minutes = 52,
                    glyph = "ᛝ", fg = "#5FD7FF", bg = "#17333D",
                    recap = "Test now awaits the sync ack instead of sleeping 500ms.",
                    workSeconds = 2040, thinkingSeconds = 660, tools = 28,
                    uncommitted = 0, additions = 24, deletions = 31,
                    contextUsed = 64_000, contextLimit = 200_000,
                    flow = SessionFlow("fire", 412, 45.0, 2.0),
                ),
                makeSession(
                    id = "sample-notes", title = "Draft release notes",
                    topline = "Saved v1.3 release notes draft",
                    machine = "linux-dev", repo = "web-console", branch = "main",
                    platform = "claude", state = "complete", minutes = 300,
                    glyph = "❖", fg = "#FF87D7", bg = "#3D2437",
                    recap = "Drafted notes for the next release in CHANGELOG.md.",
                    workSeconds = 720, thinkingSeconds = 240, tools = 9,
                    uncommitted = 0, additions = 56, deletions = 2,
                    contextUsed = 42_000, contextLimit = 1_000_000, active = false,
                    flow = SessionFlow("earthrise", 512, 95.0, 1.0),
                ),
            )

            val prs = listOf(
                PullRequest("acme/billing-api#418", "Retry failed webhooks on transient 5xx", "acme/billing-api", 418, "OPEN", "✓ CI", "", listOf(sessions[0]), branch = "webhook-backoff", additions = 148, deletions = 32, mergeable = "MERGEABLE", primary = true, updatedAt = sessions[0].stats.promptAt, unresolvedComments = 2),
                PullRequest("acme/billing-api#415", "Add composite org and created_at index", "acme/billing-api", 415, "OPEN", "✓ CI", "", listOf(sessions[1]), branch = "invoice-idx", additions = 42, deletions = 4, mergeable = "MERGEABLE", primary = true, review = "APPROVED", updatedAt = sessions[1].stats.promptAt),
                PullRequest("acme/mobile-app#217", "Stream live feed updates with pill indicator", "acme/mobile-app", 217, "OPEN", "●1 CI", "", listOf(sessions[2]), branch = "mobile-realtime", additions = 412, deletions = 88, mergeable = "MERGEABLE", primary = true, checksPending = 1, updatedAt = sessions[2].stats.promptAt, unresolvedComments = 1),
                PullRequest("acme/web-console#87", "Dark theme contrast pass for analytics charts", "acme/web-console", 87, "OPEN", "✗1 CI", "", listOf(sessions[3]), branch = "dark-charts", additions = 640, deletions = 212, mergeable = "CONFLICTING", primary = true, review = "CHANGES_REQUESTED", checksFailed = 1, updatedAt = sessions[3].stats.promptAt, unresolvedComments = 3),
                PullRequest("acme/mobile-app#209", "Await sync ack instead of fixed sleep", "acme/mobile-app", 209, "MERGED", "✓ CI", "", listOf(sessions[4]), branch = "fix-sync-test", additions = 24, deletions = 31, primary = true, updatedAt = sessions[4].stats.promptAt),
            )

            val screens = mapOf(
                "sample-retry" to (
                    "\u001b[2mSample session · Claude Code · ClayBook\u001b[0m\n\n" +
                    promptLine("Make webhook retries resilient to short gateway outages.") + "\n\n" +
                    "\u001b[32m●\u001b[0m Updated \u001b[1msrc/webhooks/dispatch.ts\u001b[0m — retry queue and dead-letter table ready.\n" +
                    "\u001b[32m  + const MAX_ATTEMPTS = 4;\u001b[0m\n" +
                    "\u001b[32m  + await enqueueRetry(event.id, nextWindow(attempt));\u001b[0m\n\n" +
                    "  \u001b[32m✓\u001b[0m 12 tests passed   \u001b[32m+148\u001b[0m \u001b[31m−32\u001b[0m\n\n" +
                    "\u001b[38;5;208m●\u001b[0m Before I wire the schedule, how should failed deliveries back off?"
                ),
                "sample-migrate" to (
                    "\u001b[2mSample session · Codex · Mac Studio\u001b[0m\n\n" +
                    promptLine("Add the composite index and verify the query plan on staging.") + "\n\n" +
                    "\u001b[36m•\u001b[0m Created \u001b[1mmigrations/0047_invoice_idx.sql\u001b[0m\n" +
                    "\u001b[32m  + CREATE INDEX CONCURRENTLY idx_invoices_org_created\u001b[0m\n" +
                    "\u001b[32m  +   ON invoices (org_id, created_at DESC);\u001b[0m\n\n" +
                    "\u001b[33m!\u001b[0m Ready to run on staging and inspect \u001b[1mEXPLAIN ANALYZE\u001b[0m."
                ),
                "sample-mobile" to (
                    "\u001b[2mSample session · Claude Code · Mac Studio\u001b[0m\n\n" +
                    promptLine("Keep the feed pinned when new items arrive off-screen.") + "\n\n" +
                    "\u001b[32m●\u001b[0m Updated \u001b[1mShared/SocketClient.kt\u001b[0m\n" +
                    "\u001b[31m  − reloadVisible()\u001b[0m\n" +
                    "\u001b[32m  + bufferIncoming(events)\u001b[0m\n\n" +
                    "\u001b[36m✻\u001b[0m Running ReconnectTests (11/14 passed)…"
                ),
                "sample-dark" to (
                    "\u001b[2mSample session · Antigravity · linux-dev\u001b[0m\n\n" +
                    promptLine("Rebase dark-charts onto main and fix the contrast snapshot.") + "\n\n" +
                    "\u001b[36m◆\u001b[0m Context window at \u001b[31m884k / 1M (88%)\u001b[0m — Flow scene turns blue automatically.\n" +
                    "\u001b[31m  − gridStroke: \"#d0d7de\",\u001b[0m\n" +
                    "\u001b[32m  + gridStroke: \"rgba(230,237,243,0.09)\",\u001b[0m\n\n" +
                    "\u001b[36m✻\u001b[0m Regenerating chart visual snapshot…"
                ),
                "sample-sync" to (
                    "\u001b[2mSample session · OpenCode · ClayBook\u001b[0m\n\n" +
                    promptLine("Deflake testDeltaSync in CI.") + "\n\n" +
                    "\u001b[32m●\u001b[0m Replaced fixed 500ms sleep with explicit sync ack.\n\n" +
                    "  \u001b[32m✓\u001b[0m 18 tests passed   \u001b[32m+24\u001b[0m \u001b[31m−31\u001b[0m\n\n" +
                    "\u001b[35mPR #209 · Merged\u001b[0m"
                ),
                "sample-notes" to (
                    "\u001b[2mSample session · Claude Code · linux-dev · Ended\u001b[0m\n\n" +
                    promptLine("Draft the v1.3 release notes.") + "\n\n" +
                    "\u001b[32m●\u001b[0m Saved summary to \u001b[1mCHANGELOG.md\u001b[0m. Ended transcripts remain readable."
                ),
            )

            fun fileJson(path: String, status: String, add: Int, del: Int) =
                JSONObject().put("path", path).put("status", status).put("additions", add).put("deletions", del)

            fun symJson(name: String, kind: String, add: Int, del: Int) =
                JSONObject().put("name", name).put("kind", kind).put("additions", add).put("deletions", del)

            val filesById = mapOf(
                "sample-retry" to listOf(fileJson("src/webhooks/dispatch.ts", "M", 94, 18), fileJson("src/webhooks/dead_letter.ts", "A", 42, 0), fileJson("tests/webhooks.test.ts", "M", 12, 14)),
                "sample-migrate" to listOf(fileJson("migrations/0047_invoice_idx.sql", "A", 18, 0), fileJson("src/queries/invoices.ts", "M", 24, 4)),
                "sample-mobile" to listOf(fileJson("app/LiveFeed.kt", "M", 210, 44), fileJson("app/SocketClient.kt", "M", 162, 38), fileJson("test/ReconnectTest.kt", "A", 40, 6)),
                "sample-dark" to listOf(fileJson("src/charts/palette.ts", "M", 182, 94), fileJson("src/charts/Sparkline.tsx", "M", 96, 31)),
                "sample-sync" to listOf(fileJson("test/SyncTest.kt", "M", 24, 31)),
                "sample-notes" to listOf(fileJson("CHANGELOG.md", "M", 56, 2)),
            )
            val symbolsById = mapOf(
                "sample-retry" to listOf(symJson("dispatchWebhook", "fn", 62, 14), symJson("nextRetryWindow", "fn", 32, 4)),
                "sample-migrate" to listOf(symJson("listOrgInvoices", "fn", 24, 4)),
                "sample-mobile" to listOf(symJson("SocketClient", "class", 162, 38)),
                "sample-dark" to listOf(symJson("resolveSeriesTone", "fn", 44, 18)),
                "sample-sync" to listOf(symJson("testDeltaSync", "fn", 24, 31)),
            )

            val details = sessions.associate { s ->
                val statsJson = JSONObject()
                    .put("work_seconds", s.stats.workSeconds ?: 0L)
                    .put("thinking_seconds", s.stats.thinkingSeconds ?: 0L)
                    .put("prompts", s.stats.prompts ?: 0)
                    .put("completions", s.stats.completions ?: 0)
                    .put("tools", s.stats.tools ?: 0)
                    .put("compressions", s.stats.compactions ?: 0)
                    .put("prompts_changed_at", s.stats.promptAt)
                    .put("completions_changed_at", s.stats.completionAt)
                s.stats.context?.let {
                    statsJson.put("context_used", it.used).put("context_limit", it.limit)
                }
                val map = mutableMapOf(
                    "stats" to statsJson,
                    "recap" to JSONObject().put("latest", JSONObject()
                        .put("headline", s.recap)
                        .put("generated_at", s.recapAt * 1000)
                        .put("bullets", JSONArray().put("Sample data: nothing here came from a computer."))),
                    "git" to JSONObject().put("branch", s.branch).put("is_repo", true)
                        .put("files", JSONArray().apply { filesById[s.id].orEmpty().forEach(::put) }),
                    "commit_history" to JSONObject().put("history", JSONArray().put(
                        JSONObject().put("short_hash", "a1b2c3d").put("subject", s.title).put("timestamp", s.stats.promptAt - 600),
                    )),
                )
                symbolsById[s.id]?.let { syms ->
                    map["changes"] = JSONObject().put("by_language", JSONArray().put(
                        JSONObject().put("changes", JSONArray().apply { syms.forEach(::put) }),
                    ))
                }
                s.flow?.let { flow ->
                    map["flow"] = JSONObject()
                        .put("scene", flow.scene)
                        .put("seed", flow.seed)
                        .put("hue", flow.hue ?: JSONObject.NULL)
                        .put("level", flow.level)
                        .put("waiting", flow.waiting)
                        .put("night", flow.night)
                        .put("tint", flow.tint)
                        .put("boost", flow.boost)
                }
                s.id to map
            }

            val prompts = mapOf(
                "sample-retry" to JSONObject("""{
                    "prompt_type":"question",
                    "current_question":0,
                    "questions":[{
                        "question":"How should failed deliveries back off?",
                        "allows_other":true,
                        "options":[
                            {"label":"Exponential backoff (1m, 5m, 30m)","description":"Recommended for transient 5xx outages"},
                            {"label":"Fixed 2-minute intervals","description":"Simpler alerting, higher retry volume"},
                            {"label":"Retry once, then dead-letter","description":"Surfaces broken customer endpoints faster"}
                        ]
                    }]
                }"""),
                "sample-migrate" to JSONObject("""{
                    "prompt_type":"permission",
                    "tool_name":"Bash",
                    "tool_input":{"command":"psql \"${'$'}STAGING_DB\" -f migrations/0047_invoice_idx.sql"},
                    "options":[
                        {"label":"Allow once","description":"Run this migration on staging","value":"1"},
                        {"label":"Allow for session","description":"Permit staging psql commands","value":"2"},
                        {"label":"Deny","description":"Stay paused and wait for guidance","value":"3"}
                    ]
                }"""),
            )

            val outcomes = mapOf(
                "sample-retry" to listOf(
                    SamplePromptOutcome("Exponential backoff (1m, 5m, 30m)", "Wiring 1m → 5m → 30m retry windows and updating worker tests…", "thinking", "Adding exponential backoff to webhook retries"),
                    SamplePromptOutcome("Fixed 2-minute intervals", "Setting a fixed 120s retry interval and updating worker tests…", "thinking", "Adding fixed 2-minute webhook retry interval"),
                    SamplePromptOutcome("Retry once, then dead-letter", "Adding single retry pass with immediate dead-letter alert…", "thinking", "Adding single retry pass before dead-letter"),
                ),
                "sample-migrate" to listOf(
                    SamplePromptOutcome("Allow once", "CREATE INDEX CONCURRENTLY finished in 312ms — checking EXPLAIN plan…", "thinking", "Running staging migration and EXPLAIN ANALYZE"),
                    SamplePromptOutcome("Allow for session", "CREATE INDEX finished in 312ms — Index Scan cost 0.42..8.44.", "thinking", "Verified staging index query plan"),
                    SamplePromptOutcome("Deny", "Skipped staging run. Ready for your next instruction.", "complete", "Skipped staging migration — awaiting instructions"),
                ),
            )

            return SampleWorkspaceState(sessions, prs, screens, details, prompts, outcomes)
        }
    }
}
