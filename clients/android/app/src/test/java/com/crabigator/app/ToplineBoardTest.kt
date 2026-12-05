package com.crabigator.app

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ToplineBoardTest {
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
}
