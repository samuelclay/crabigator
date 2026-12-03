package com.crabigator.app

import org.json.JSONObject
import org.junit.Assert.assertEquals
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
}
