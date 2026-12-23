package com.crabigator.app

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class TerminalScrollTest {
    @get:Rule val compose = createComposeRule()

    @Test fun jumpBetweenHistoryAndLivePrompts() {
        val pinned = mutableStateOf(true)
        val history = "❯ First prompt\n" + "output\n".repeat(90) + "› Second prompt\n"
        compose.setContent {
            MaterialTheme { TerminalViewport(history, "› Third prompt\nanswer", UiPreferences(), pinned.value) { pinned.value = it } }
        }
        val previous = compose.onNodeWithText("Previous prompt")
        compose.waitUntil(10_000) { compose.onAllNodesWithText("3/3").fetchSemanticsNodes().isNotEmpty() }
        previous.performClick()
        previous.assert(hasText("Second prompt")).performClick()
        previous.assert(hasText("First prompt")).performClick()
        previous.assertDoesNotExist()
        val next = compose.onNodeWithText("Next prompt")
        next.assert(hasText("Second prompt")).performClick()
        next.assert(hasText("Third prompt")).performClick()
        next.assertDoesNotExist()
        assertFalse(pinned.value)
    }

    @Test fun joinedParagraphsKeepTwoCellIndentAfterResizing() {
        val width = mutableStateOf(160)
        val first = "  This paragraph describes the updated reading experience"
        val next = "continuing with details on the following row and additional words to wrap."
        val joined = "$first $next"
        compose.setContent {
            MaterialTheme {
                Box(Modifier.width(width.value.dp)) {
                    TerminalViewport("", "$first\n  $next\n" + "─".repeat(first.length + 2), UiPreferences(), true) {}
                }
            }
        }
        compose.waitUntil(10_000) { compose.onAllNodesWithText(joined).fetchSemanticsNodes().isNotEmpty() }
        for (size in listOf(160, 300, 160)) {
            compose.runOnIdle { width.value = size }
            compose.waitForIdle()
            val layouts = mutableListOf<TextLayoutResult>()
            compose.onNodeWithText(joined).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
            val layout = layouts.single()
            val firstLeft = layout.getBoundingBox(2).left
            assertTrue(layout.lineCount > 1)
            for (line in 1 until layout.lineCount) {
                var offset = layout.getLineStart(line)
                while (offset < joined.length && joined[offset] == ' ') offset++
                assertEquals(firstLeft, layout.getBoundingBox(offset).left, 1f)
            }
        }
    }

    @Test fun rulesStayOnOneRowAsTheViewportResizes() {
        val width = mutableStateOf(160)
        val rule = "─".repeat(120)
        val ordinary = "words that should still wrap ".repeat(4)
        compose.setContent {
            MaterialTheme {
                Box(Modifier.width(width.value.dp)) {
                    TerminalViewport("", "\u001b[33m$rule\u001b[0m\n$ordinary", UiPreferences(), true) {}
                }
            }
        }
        compose.waitUntil(10_000) { compose.onAllNodesWithText(rule).fetchSemanticsNodes().isNotEmpty() }
        for (size in listOf(160, 300, 160)) {
            compose.runOnIdle { width.value = size }
            compose.waitForIdle()
            fun layout(text: String): TextLayoutResult {
                val layouts = mutableListOf<TextLayoutResult>()
                compose.onNodeWithText(text).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
                return layouts.single()
            }
            assertEquals(1, layout(rule).lineCount)
            assertTrue(layout(ordinary.trimEnd()).lineCount > 1)
        }
    }

    @Test fun readingHistorySurvivesNewOutputAndPinReturnsToLiveEnd() {
        val pinned = mutableStateOf(true)
        val screen = mutableStateOf("Live output\nLIVE FOOTER")
        val history = (0 until 1000).joinToString("\n") { "History row $it" }
        compose.setContent {
            MaterialTheme {
                Box(Modifier.fillMaxSize().testTag("terminal")) {
                    TerminalViewport(history, screen.value, UiPreferences(), pinned.value) { pinned.value = it }
                }
            }
        }
        compose.waitUntil(10_000) { compose.onAllNodesWithText("LIVE FOOTER", substring = true).fetchSemanticsNodes().isNotEmpty() }
        val list = compose.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.CollectionInfo))
        // 42 history blocks and one live block. Wait for both background parses.
        compose.waitUntil(10_000) { list.fetchSemanticsNode().config[SemanticsProperties.CollectionInfo].rowCount == 43 }
        compose.onNodeWithText("LIVE FOOTER", substring = true).assertIsDisplayed()
        compose.onNodeWithTag("terminal").performTouchInput { swipeDown(durationMillis = 600) }
        compose.waitForIdle()
        compose.runOnIdle { assertFalse(pinned.value) }
        val reading = compose.onAllNodes(hasText("History row", substring = true)).fetchSemanticsNodes()
            .filter { it.boundsInRoot.height > 0f }.maxByOrNull { it.boundsInRoot.height }
        assertNotNull("History must be visible after scrolling", reading)
        val readingText = reading!!.config[SemanticsProperties.Text].single().text
        val readingTop = reading.positionInRoot.y
        compose.runOnIdle { screen.value = (0 until 80).joinToString("\n") { "New output $it" } + "\nNEW LIVE FOOTER" }
        compose.waitForIdle()
        assertEquals(43, list.fetchSemanticsNode().config[SemanticsProperties.CollectionInfo].rowCount)
        compose.onNodeWithText(readingText).assertIsDisplayed()
        assertEquals("New output must not move the history being read", readingTop,
            compose.onNodeWithText(readingText).fetchSemanticsNode().positionInRoot.y, 1f)
        val axis = SemanticsProperties.VerticalScrollAxisRange
        val beforeFollow = list.fetchSemanticsNode().config[axis].value()
        compose.mainClock.autoAdvance = false
        compose.runOnIdle { pinned.value = true }
        compose.mainClock.advanceTimeBy(64)
        val duringFollow = list.fetchSemanticsNode().config[axis]
        assertTrue("Follow must move through intermediate positions", duringFollow.value() > beforeFollow)
        assertTrue("Follow must animate instead of jumping to the end", duringFollow.value() < duringFollow.maxValue())
        // A new live frame must not cancel the user's animated return.
        compose.runOnIdle { screen.value = screen.value.replace("New output 0", "Updated output 0") }
        compose.mainClock.advanceTimeBy(32)
        compose.mainClock.autoAdvance = true
        compose.waitUntil(10_000) { compose.onAllNodesWithText("NEW LIVE FOOTER", substring = true).fetchSemanticsNodes().isNotEmpty() }
        assertEquals(46, list.fetchSemanticsNode().config[SemanticsProperties.CollectionInfo].rowCount)
        compose.onNodeWithText("NEW LIVE FOOTER", substring = true).assertIsDisplayed()
    }

    @Test fun smallScrollHoldsTheLiveScreenUntilScrollingBackToTheBottom() {
        val pinned = mutableStateOf(true)
        val history = mutableStateOf("History\n".repeat(100))
        val screen = mutableStateOf("Reading here\nWorking")
        compose.setContent {
            MaterialTheme {
                Box(Modifier.fillMaxSize().testTag("terminal")) {
                    TerminalViewport(history.value, screen.value, UiPreferences(), pinned.value) { pinned.value = it }
                }
            }
        }
        val list = compose.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.CollectionInfo))
        compose.waitUntil(10_000) { list.fetchSemanticsNode().config[SemanticsProperties.CollectionInfo].rowCount == 6 }
        val terminal = compose.onNodeWithTag("terminal")
        terminal.performTouchInput { swipe(center, center.copy(y = center.y + height * 0.04f), durationMillis = 600) }
        compose.runOnIdle { assertFalse(pinned.value) }
        val reading = compose.onNodeWithText("Reading here", substring = true)
        val y = reading.fetchSemanticsNode().positionInRoot.y
        compose.runOnIdle {
            history.value = "Trimmed\n".repeat(40)
            screen.value = "Finished"
        }
        compose.waitForIdle()
        reading.assertIsDisplayed()
        assertEquals(y, reading.fetchSemanticsNode().positionInRoot.y, 0.1f)
        terminal.performTouchInput { swipeUp() }
        compose.waitUntil(10_000) { pinned.value && compose.onAllNodesWithText("Finished").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Finished").assertIsDisplayed()
    }
    @Test fun noWrapKeepsTheEndOfALongAnsiRowReachable() {
        val line = "X".repeat(1000) + " LAST CELL"
        compose.setContent {
            MaterialTheme {
                Box(Modifier.fillMaxSize().testTag("terminal")) {
                    TerminalViewport("", "\u001b[33m$line\u001b[0m", UiPreferences(wrap = false), true) {}
                }
            }
        }
        compose.waitUntil(10_000) { compose.onAllNodesWithText(line).fetchSemanticsNodes().isNotEmpty() }
        val text = compose.onNodeWithText(line)
        val layouts = mutableListOf<TextLayoutResult>()
        text.performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
        val layout = layouts.single()
        assertEquals("No-wrap rows must remain on one line", 1, layout.lineCount)
        val viewport = compose.onNodeWithTag("terminal").fetchSemanticsNode().boundsInRoot
        fun lastCellRight() = text.fetchSemanticsNode().positionInRoot.x + layout.getBoundingBox(line.lastIndex).right
        assertTrue("The test row must extend beyond the viewport", lastCellRight() > viewport.right)

        compose.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.HorizontalScrollAxisRange))
            .performSemanticsAction(SemanticsActions.ScrollBy) { it(100_000f, 0f) }
        compose.waitForIdle()
        assertTrue("Horizontal scrolling must reveal the final cell", lastCellRight() <= viewport.right + 1f)
        assertTrue("The final cell must remain inside the viewport", lastCellRight() > viewport.left)
    }
    @Test fun capturedHistoryMeetsTheLiveScreenWithoutAnExtraBlankRow() {
        compose.setContent {
            MaterialTheme {
                TerminalViewport("\u001b[0m\u001b[31mSaved terminal row\u001b[0m\n",
                    "Live terminal row\n", UiPreferences(), true) {}
            }
        }
        compose.waitUntil(10_000) {
            compose.onAllNodesWithText("Saved terminal row").fetchSemanticsNodes().isNotEmpty() &&
                compose.onAllNodesWithText("Live terminal row").fetchSemanticsNodes().isNotEmpty()
        }
        val history = compose.onNodeWithText("Saved terminal row").fetchSemanticsNode().boundsInRoot
        val live = compose.onNodeWithText("Live terminal row").fetchSemanticsNode().boundsInRoot
        assertEquals("History and live rows must be adjacent", history.bottom, live.top, 1f)
    }

}
