package com.crabigator.app

import android.graphics.Bitmap
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import java.io.File

class DemoTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun threeModeSampleChoiceAndMessageStayInDemo() {
        var closed = false
        if (android.os.Build.VERSION.SDK_INT >= 27) compose.activity.setTurnScreenOn(true)
        compose.activity.runOnUiThread {
            compose.activity.enableEdgeToEdge(statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT), navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT))
            compose.activity.window.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            compose.activity.window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        compose.setContent { MaterialTheme(colorScheme = CrabTheme) { Surface { DemoView { closed = true } } } }
        capture("demo-topline")
        compose.onNodeWithText("List").performClick()
        capture("demo-list")
        compose.onNodeWithText("PRs").performClick()
        capture("demo-pr-board")
        compose.onAllNodesWithText("Webhook delivery retries", substring = true).onFirst().performClick()
        capture("demo-question")
        compose.onNodeWithText("Try a sample message").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithText("Exponential backoff", substring = true, useUnmergedTree = true).fetchSemanticsNodes().isEmpty() }
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        compose.waitUntil(5000) { compose.onAllNodesWithText("Exponential backoff", substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Exponential backoff", substring = true, useUnmergedTree = true).performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithText("Fixed 2-minute intervals", substring = true, useUnmergedTree = true).fetchSemanticsNodes().isEmpty() }
        compose.onNodeWithText("Try a sample message").performTextInput("Show the tests")
        compose.onNodeWithText("Send").performClick()
        compose.waitUntil(5000) {
            compose.onAllNodesWithText("your message stayed on this device", substring = true).fetchSemanticsNodes().isNotEmpty()
        }
        capture("demo-reply")
        compose.onNodeWithText("Reset").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithText("Exponential backoff", substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Done").performClick()
        assertTrue(closed)
    }

    private fun capture(name: String) {
        compose.waitForIdle()
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val screenshot = instrumentation.uiAutomation.takeScreenshot()
        val screenshots = File(instrumentation.targetContext.filesDir, "demo-screenshots").apply { mkdirs() }
        File(screenshots, "$name.png").outputStream().use {
            screenshot.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }
}
