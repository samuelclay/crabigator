package com.crabigator.app

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ToplineBoardTest {
    @Test
    fun waitingTasksStayActiveUntilTheSessionEnds() {
        val task = Session.parse(JSONObject(mapOf(
            "session_id" to "tasks", "state" to "waiting_on_tasks", "active" to true, "prompts_changed_at" to 10L,
            "topline" to JSONObject(mapOf("text" to "Running tests", "kind" to "working", "needs_you" to true, "done" to true)),
        )))
        assertEquals("Waiting on tasks", task.statusLabel)
        assertTrue(task.isWorking)
        assertFalse(task.attention)
        assertEquals(500L, toplineActivity(task, now = 500L))
        assertEquals(3, toplineRank(task))
        assertFalse(toplineNeedsYou(task))
        assertFalse(toplineIsDone(task))
        val bands = buildToplineBands(listOf(task), emptyList(), UiPreferences(), "", 500L)
        assertFalse(bands.activeRecent.single().canMarkDone)
        val ended = task.copy(active = false)
        assertEquals("Ended", ended.statusLabel)
        assertFalse(ended.isWorking)
    }

    @Test
    fun prioritizesLiveAsksAndExcludesEndedSessions() {
        val now = 2_000_000L
        val ask = Session.parse(JSONObject(mapOf(
            "session_id" to "s-ask",
            "state" to "question",
            "active" to true,
            "title" to "Old ask",
            "repo_owner" to "samuelclay",
            "repo_name" to "NewsBlur",
            "device_name" to "Studio",
            "prompts_changed_at" to (now - 10_000L),
            "topline" to JSONObject(mapOf(
                "text" to "Grandfather old plans or migrate?",
                "kind" to "ask",
                "needs_you" to true,
                "updated_at" to now,
            )),
        )))
        val working = Session.parse(JSONObject(mapOf(
            "session_id" to "s-work",
            "state" to "thinking",
            "active" to true,
            "title" to "Crabigator",
            "repo_owner" to "samuelclay",
            "repo_name" to "crabigator",
            "device_name" to "ClayBook",
            "prompts_changed_at" to (now - 60L),
            "topline" to JSONObject(mapOf(
                "text" to "Building Topline board view",
                "kind" to "working",
                "needs_you" to true,
                "updated_at" to now,
            )),
        )))
        val endedWithNeeds = Session.parse(JSONObject(mapOf(
            "session_id" to "s-dead",
            "state" to "complete",
            "active" to false,
            "title" to "Dead session",
            "repo_owner" to "samuelclay",
            "repo_name" to "NewsBlur",
            "device_name" to "Studio",
            "prompts_changed_at" to (now - 600L),
            "topline" to JSONObject(mapOf(
                "text" to "Old question from dead session",
                "kind" to "ask",
                "needs_you" to true,
                "updated_at" to now,
            )),
        )))
        val done = Session.parse(JSONObject(mapOf(
            "session_id" to "s-done",
            "state" to "complete",
            "active" to true,
            "title" to "Android bug",
            "repo_owner" to "samuelclay",
            "repo_name" to "NewsBlur",
            "device_name" to "Studio",
            "prompts_changed_at" to (now - 900L),
            "topline" to JSONObject(mapOf(
                "text" to "PR #2251 green and clean",
                "kind" to "ready",
                "needs_you" to false,
                "updated_at" to now,
            )),
        )))

        val prefs = UiPreferences(boardAgeHours = 1)
        val bands = buildToplineBands(
            sessions = listOf(done, working, endedWithNeeds, ask),
            prs = emptyList(),
            prefs = prefs,
            query = "",
            now = now,
        )

        assertEquals(listOf("s-ask"), bands.needsYou.map { it.session.id })
        assertEquals("Grandfather old plans or migrate?", bands.needsYou.first().text)
        assertTrue(bands.needsYou.all { it.needsYou })
        assertEquals(listOf("s-work", "s-done"), bands.activeRecent.map { it.session.id })
    }

    @Test
    fun prDiffCountsAndMergeWarningsOmitClean() {
        val clean = PullRequest.parse(JSONObject(mapOf(
            "owner" to "samuelclay",
            "repo" to "crabigator",
            "number" to 42,
            "pr" to JSONObject(mapOf(
                "state" to "OPEN",
                "mergeable" to "MERGEABLE",
                "merge_state_status" to "CLEAN",
                "additions" to 148,
                "deletions" to 32,
            )),
        )))
        assertEquals("", toplineMergeWarning(clean))
        assertEquals(148 to 32, toplineDiffCounts(clean))

        val conflicts = PullRequest.parse(JSONObject(mapOf(
            "owner" to "samuelclay",
            "repo" to "crabigator",
            "number" to 43,
            "pr" to JSONObject(mapOf(
                "state" to "OPEN",
                "mergeable" to "CONFLICTING",
                "additions" to 5,
                "deletions" to 0,
            )),
        )))
        assertEquals("Conflicts", toplineMergeWarning(conflicts))
        assertEquals(5 to 0, toplineDiffCounts(conflicts))

        val behind = PullRequest.parse(JSONObject(mapOf(
            "owner" to "samuelclay",
            "repo" to "crabigator",
            "number" to 44,
            "pr" to JSONObject(mapOf(
                "state" to "OPEN",
                "mergeable" to "MERGEABLE",
                "merge_state_status" to "BEHIND",
                "additions" to 0,
                "deletions" to 0,
            )),
        )))
        assertEquals("Behind", toplineMergeWarning(behind))
        assertNull(toplineDiffCounts(behind))

        val merged = PullRequest.parse(JSONObject(mapOf(
            "owner" to "samuelclay",
            "repo" to "crabigator",
            "number" to 45,
            "pr" to JSONObject(mapOf(
                "state" to "MERGED",
                "mergeable" to "CONFLICTING",
                "additions" to 10,
                "deletions" to 4,
            )),
        )))
        assertEquals("", toplineMergeWarning(merged))
    }

    @Test
    fun handledAppliesOnlyToRecapAsksAndNeverLivePrompts() {
        val now = 2_000_000L
        val liveQ = Session.parse(JSONObject(mapOf(
            "session_id" to "s-live-q", "state" to "question", "active" to true, "title" to "Auth",
            "prompts_changed_at" to (now - 60L),
            "topline" to JSONObject(mapOf("text" to "Allow pushing to main?", "kind" to "ask", "needs_you" to true, "updated_at" to now)),
        )))
        val liveP = Session.parse(JSONObject(mapOf(
            "session_id" to "s-live-p", "state" to "permission", "active" to true, "title" to "Deploy",
            "prompts_changed_at" to (now - 50L),
            "topline" to JSONObject(mapOf("text" to "Run wrangler deploy?", "kind" to "ask", "needs_you" to true, "updated_at" to now)),
        )))
        val recap = Session.parse(JSONObject(mapOf(
            "session_id" to "s-recap", "state" to "complete", "active" to true, "title" to "Variants",
            "prompts_changed_at" to (now - 120L),
            "topline" to JSONObject(mapOf("text" to "Pick one of 6 Needs You variants", "kind" to "ask", "needs_you" to true, "updated_at" to now)),
        )))
        val handled = Session.parse(JSONObject(mapOf(
            "session_id" to "s-handled", "state" to "complete", "active" to true, "title" to "Old",
            "prompts_changed_at" to (now - 180L),
            "topline" to JSONObject(mapOf("text" to "Merge PR #2444 after CI?", "kind" to "done", "needs_you" to false, "handled" to true, "updated_at" to now)),
        )))

        val bands = buildToplineBands(
            sessions = listOf(handled, recap, liveQ, liveP),
            prs = emptyList(),
            prefs = UiPreferences(),
            query = "",
            now = now,
        )
        assertEquals(listOf("s-live-p", "s-live-q", "s-recap"), bands.needsYou.map { it.session.id })
        assertTrue(bands.needsYou[0].isInteractiveNeedsYou)
        assertFalse(bands.needsYou[0].canMarkHandled)
        assertTrue(bands.needsYou[1].isInteractiveNeedsYou)
        assertFalse(bands.needsYou[1].canMarkHandled)
        assertFalse(bands.needsYou[2].isInteractiveNeedsYou)
        assertTrue(bands.needsYou[2].canMarkHandled)

        assertEquals(listOf("s-handled"), bands.activeRecent.map { it.session.id })
        assertTrue(bands.activeRecent[0].canRestoreNeedsYou)

        val untouchedLive = applyToplineHandledToList(listOf(liveQ, recap), "s-live-q", handled = true)
        assertTrue(untouchedLive[0].topline?.needsYou == true)
        assertFalse(untouchedLive[0].topline?.handled == true)

        val markedRecap = applyToplineHandledToList(listOf(liveQ, recap), "s-recap", handled = true)
        assertFalse(markedRecap[1].topline?.needsYou == true)
        assertTrue(markedRecap[1].topline?.handled == true)

        val restoredRecap = applyToplineHandledToList(markedRecap, "s-recap", handled = false)
        assertTrue(restoredRecap[1].topline?.needsYou == true)
        assertFalse(restoredRecap[1].topline?.handled == true)
    }

    @Test
    fun doneBandIsUserOnlyAndAutoExitsOnThinkingOrLivePrompt() {
        val now = 2_000_000L
        val completed = Session.parse(JSONObject(mapOf(
            "session_id" to "s-comp", "state" to "complete", "active" to true, "title" to "Refactor",
            "prompts_changed_at" to (now - 120L),
            "topline" to JSONObject(mapOf("text" to "Finished auth refactor", "kind" to "done", "needs_you" to false, "updated_at" to now)),
        )))
        val userDone = Session.parse(JSONObject(mapOf(
            "session_id" to "s-done", "state" to "complete", "active" to true, "title" to "Shipped",
            "prompts_changed_at" to (now - 200L),
            "topline" to JSONObject(mapOf("text" to "Merged PR #101", "kind" to "done", "needs_you" to false, "done" to true, "updated_at" to now)),
        )))
        val thinkingWithDone = Session.parse(JSONObject(mapOf(
            "session_id" to "s-think", "state" to "thinking", "active" to true, "title" to "New turn",
            "prompts_changed_at" to (now - 5L),
            "topline" to JSONObject(mapOf("text" to "Working on next prompt", "kind" to "done", "needs_you" to false, "done" to true, "updated_at" to now)),
        )))
        val liveWithDone = Session.parse(JSONObject(mapOf(
            "session_id" to "s-live", "state" to "question", "active" to true, "title" to "Live ask",
            "prompts_changed_at" to (now - 5L),
            "topline" to JSONObject(mapOf("text" to "Deploy now?", "kind" to "done", "needs_you" to false, "done" to true, "updated_at" to now)),
        )))

        val bands = buildToplineBands(
            sessions = listOf(completed, userDone, thinkingWithDone, liveWithDone),
            prs = emptyList(),
            prefs = UiPreferences(),
            query = "",
            now = now,
        )
        assertEquals(listOf("s-live"), bands.needsYou.map { it.session.id })
        assertEquals(listOf("s-think", "s-comp"), bands.activeRecent.map { it.session.id })
        assertEquals(listOf("s-done"), bands.done.map { it.session.id })
        assertTrue(bands.activeRecent.last().canMarkDone)
        assertFalse(bands.activeRecent.first().canMarkDone)
        assertTrue(bands.done.first().canRestoreFromDone)

        val base = listOf(completed, thinkingWithDone, liveWithDone)
        val afterBlocked = applyToplineDoneToList(
            applyToplineDoneToList(base, "s-think", done = true, now = now),
            "s-live",
            done = true,
            now = now,
        )
        val afterMark = applyToplineDoneToList(afterBlocked, "s-comp", done = true, now = now)
        assertEquals(true, afterMark[0].topline?.done)

        val rebuilt = buildToplineBands(afterMark, emptyList(), UiPreferences(), "", now)
        assertEquals(listOf("s-comp"), rebuilt.done.map { it.session.id })
        assertEquals(listOf("s-live"), rebuilt.needsYou.map { it.session.id })

        val afterRestore = applyToplineDoneToList(afterMark, "s-comp", done = false, now = now)
        assertEquals(false, afterRestore[0].topline?.done)
    }

    @Test
    fun toplineRowPreferencesDefaultAllOnIncludingBranchAndPersistIndependently() {
        val prefs = UiPreferences()
        assertEquals(UiPreferences.TOPLINE_ROW_ITEMS.toSet(), prefs.toplineRowItems)
        assertTrue("branch" in prefs.toplineRowItems)

        val updated = prefs.toggleToplineRow("branch").toggleToplineRow("prs").toggleToplineRow("flow")
        val reloaded = preferencesFromJson(updated.toJson())
        assertFalse("branch" in reloaded.toplineRowItems)
        assertFalse("prs" in reloaded.toplineRowItems)
        assertFalse("flow" in reloaded.toplineRowItems)
        assertTrue("title" in reloaded.toplineRowItems)
        assertTrue("flow" in reloaded.boardRowItems)
    }
}
