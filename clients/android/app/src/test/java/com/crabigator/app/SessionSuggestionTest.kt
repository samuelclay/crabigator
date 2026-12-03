package com.crabigator.app

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class SessionSuggestionTest {
    private val readySession = Session(
        id = "s-1", title = "Test", repo = "owner/repo", machine = "Mac", state = "complete",
        active = true, glyph = "◈", color = "#FFAA77", recap = "", platform = "claude",
        branch = "main", background = "#352B25", stats = SessionStats(), cwd = "/tmp",
    )

    @Test fun statsAndStateEventsSyncSuggestion() {
        var state = AppState(selected = readySession, connected = true)
        state = applySessionEvent(state, JSONObject("""{"type":"stats","suggestion":"Run it"}"""))
        assertEquals("Run it", state.suggestion)

        // Absent suggestion clears the previous one
        state = applySessionEvent(state, JSONObject("""{"type":"stats","prompts":1}"""))
        assertNull(state.suggestion)

        // Leaving ready/complete clears the suggestion
        state = applySessionEvent(state, JSONObject("""{"type":"stats","suggestion":"delete it"}"""))
        assertEquals("delete it", state.suggestion)
        state = applySessionEvent(state, JSONObject("""{"type":"state","state":"thinking"}"""))
        assertNull(state.suggestion)

        // Disconnect clears the suggestion
        state = applySessionEvent(state, JSONObject("""{"type":"stats","suggestion":"push it"}"""))
        assertEquals("push it", state.suggestion)
        state = applySessionEvent(state, JSONObject("""{"type":"desktop_status","connected":false}"""))
        assertNull(state.suggestion)
    }
}
