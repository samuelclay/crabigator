package com.crabigator.app

import android.content.ClipboardManager
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class SessionIdTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun exactIdFindsHiddenSessionAndCopiesOnlyEightCharacters() {
        val model = SessionModel(compose.activity.application)
        val saved = model.navigation.value
        val session = Session.parse(JSONObject().put("session_id", "a1b2c3d4-00ab-40cd-89ef-000000000001")
            .put("device_name", "Desktop").put("title", "Write release notes").put("active", false))
        model.preferences.value = UiPreferences(showEnded = false)
        model.state.value = AppState(paired = true, sessions = listOf(session), rosterStatus = RosterStatus.Ready)
        model.navigate { it.copy(conductor = false, topline = false, listMode = true, expanded = true, selectedId = null) }
        try {
            compose.setContent { MaterialTheme(colorScheme = CrabTheme) { Surface(Modifier.fillMaxSize()) { App(model) {} } } }
            compose.onNodeWithContentDescription("Search").performClick()
            val search = compose.onNode(hasSetTextAction())
            search.performTextReplacement("A1B2C3D")
            compose.onNodeWithText(session.title).assertDoesNotExist()
            search.performTextReplacement(" A1B2C3D4 ")
            compose.onNodeWithText(session.title).assertIsDisplayed().performClick()
            compose.onNodeWithText("a1b2c3d4").assertDoesNotExist()
            compose.onNodeWithContentDescription("Session info").assertIsDisplayed().performClick()
            compose.onNodeWithText("a1b2c3d4").assertIsDisplayed().performClick()
            compose.runOnIdle {
                assertEquals(session.id, model.state.value.selected?.id)
                val clipboard = compose.activity.getSystemService(ClipboardManager::class.java)
                assertEquals("a1b2c3d4", clipboard.primaryClip?.getItemAt(0)?.text?.toString())
            }
        } finally {
            model.navigate { saved }
        }
    }
}
