package com.crabigator.app

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PromptActionsTest {
    @Test fun previewChoiceConfirmsOnlyThatPage() {
        val p = JSONObject("""{"prompt_type":"question","current_question":0,"cursor_row":1,"questions":[{"question":"Layout?","options":[{"label":"List","preview":"List drawing"},{"label":"Cards","preview":"Cards drawing"}]},{"question":"Next?","options":[{"label":"Yes"},{"label":"No"}]}]}""")
        val steps = PromptActions.action(p, option = 1).body.getJSONArray("steps")
        assertEquals(2, steps.length())
        assertEquals("2", steps.getJSONObject(0).getString("text"))
        assertEquals("enter", steps.getJSONObject(1).getString("key"))
        val first = PromptActions.pageId(p)
        p.put("cursor_row", 2).put("custom_text", "draft").put("checked", org.json.JSONArray("[2]"))
        assertEquals(first, PromptActions.pageId(p))
        p.put("current_question", 1)
        assertNotEquals(first, PromptActions.pageId(p))
        assertEquals(1, PromptActions.action(p, option = 1).body.getJSONArray("steps").length())
    }
    private fun prompt(extra: String = "") = JSONObject("""{"prompt_type":"question","cursor_row":3,"questions":[{"question":"Which one?","options":[{"label":"One","value":"1"},{"label":"Two","value":"2"}],"allows_other":true}]$extra}""")
    @Test fun terminalStatusSymbolsKeepTheirCharactersAndAnsiColor() {
        val text = "  ⏵⏵ auto mode on · 1 shell · ⏺"
        val parsed = TerminalText.parse("\u001b[33m$text\u001b[0m")
        assertEquals(text, parsed.text)
        assertEquals(TerminalText.palette(3), parsed.spanStyles.first().item.color)
        val fontSpans = parsed.spanStyles.filter { it.item.fontFamily != null }
        assertEquals(listOf("⏵", "⏵", "·", "·", "⏺"), fontSpans.map { parsed.text.substring(it.start, it.end) })
        val wrapped = TerminalText.trimLineEnds(parsed)
        assertEquals(fontSpans, wrapped.spanStyles.filter { it.item.fontFamily != null })
    }
    @Test fun screenIntensityMatchesCodexWorkingAndBuildOutput() {
        val parsed = TerminalText.parse("\u001b[2mBUILD SUCCESSFUL\u001b[0m normal\n\u001b[2mWorking (\u001b[1mesc\u001b[2m to interrupt)\u001b[22m normal")
        fun style(word: String) = parsed.spanStyles.first { parsed.text.indexOf(word) in it.start until it.end }.item
        assertEquals(.5f, style("BUILD").color.alpha, .01f)
        assertEquals(.5f, style("Working").color.alpha, .01f)
        assertEquals(1f, style("esc").color.alpha, .01f)
        assertEquals(androidx.compose.ui.text.font.FontWeight.Bold, style("esc").fontWeight)
        assertEquals(.5f, style("to interrupt").color.alpha, .01f)
        assertEquals(androidx.compose.ui.text.font.FontWeight.Normal, style("to interrupt").fontWeight)
        assertEquals(1f, parsed.spanStyles.last().item.color.alpha, .01f)
    }
    @Test fun wrappingRemovesDesktopPaddingAndPreservesTextStyles() {
        val parsed = TerminalText.parse("\u001b[31m  red text    \n\u001b[0mnext  ")
        val wrapped = TerminalText.trimLineEnds(parsed)
        assertEquals("  red text\nnext", wrapped.text)
        assertEquals(parsed.spanStyles.first().item.color, wrapped.spanStyles.first().item.color)
        assertEquals("  red text    \nnext  ", parsed.text)
    }
    @Test fun choosingFromTextRowLeavesItWithoutSendingAnExtraEnter() {
        val steps = PromptActions.action(prompt(), option = 1).body.getJSONArray("steps")
        assertEquals(2, steps.length())
        assertEquals("up", steps.getJSONObject(0).getString("key"))
        assertEquals("2", steps.getJSONObject(1).getString("text"))
    }
    @Test fun customReplyReplacesExistingTextAndSubmits() {
        val steps = PromptActions.action(prompt(",\"custom_text\":\"abc\""), text = "new").body.getJSONArray("steps")
        assertEquals(7, steps.length())
        assertEquals("\u0005", steps.getJSONObject(0).getString("text"))
        assertEquals("backspace", steps.getJSONObject(3).getString("key"))
        assertEquals("new", steps.getJSONObject(4).getString("text"))
        assertEquals(50, steps.getJSONObject(5).getInt("ms"))
        assertEquals("enter", steps.getJSONObject(6).getString("key"))
    }
    @Test fun customReplyWalksOntoATextRowThatHoldsText() {
        // Pressing 3 would send "abc" at once, so walk down and delete it from its end.
        val p = prompt(",\"custom_text\":\"abc\"").put("cursor_row", 1)
        val steps = PromptActions.action(p, text = "new").body.getJSONArray("steps")
        val names = (0 until steps.length()).map { steps.getJSONObject(it).let { s -> s.optString("key", s.optString("text", s.getString("type"))) } }
        assertEquals(listOf("down", "down", "\u0005", "backspace", "backspace", "backspace", "new", "delay", "enter"), names)
    }
    @Test fun customReplyUsesTheTextRowShortcut() {
        val p = prompt().apply { remove("cursor_row") }
        val steps = PromptActions.action(p, text = "phone reply").body.getJSONArray("steps")
        assertEquals("3", steps.getJSONObject(0).getString("text"))
        assertEquals("phone reply", steps.getJSONObject(1).getString("text"))
        assertEquals("enter", steps.getJSONObject(3).getString("key"))
    }
    @Test fun permissionsUseActualValueNotTheirLabel() {
        val p = JSONObject("""{"prompt_type":"permission","options":[{"label":"Deny","value":"n"}]}""")
        val a = PromptActions.action(p, option = 0)
        assertEquals("answer", a.route); assertEquals("n", a.body.getString("text"))
    }
    @Test fun formattedScreenKeepsColorsAndColumnSpacing() {
        val text = TerminalText.parse("\u001b[38;5;196mRed\u001b[0m\u001b[3Cnext\r\n\u001b]8;;https://example.com\u0007link\u001b]8;;\u0007")
        assertEquals("Red   next\nlink", text.text)
        assertEquals(TerminalText.palette(196), text.spanStyles.first().item.color)
    }
    @Test fun grokTextAnswerSubmitsBeforeAdvancingPages() {
        val p = prompt().put("ui", "grok_card").put("current_question", 0)
        p.getJSONArray("questions").put(p.getJSONArray("questions").getJSONObject(0))
        val steps = PromptActions.action(p, text = "typed answer").body.getJSONArray("steps")
        assertEquals("enter", steps.getJSONObject(steps.length() - 1).getString("key"))
        assertFalse(steps.toString().contains("escape"))
        assertFalse(steps.toString().contains("right"))
    }
    @Test fun legacyMultiSelectTogglesWithoutSubmitting() {
        val p = prompt().apply { remove("cursor_row") }
        p.getJSONArray("questions").getJSONObject(0).put("multi_select", true)
        val steps = PromptActions.action(p, option = 1).body.getJSONArray("steps")
        assertEquals(1, steps.length())
        assertEquals("2", steps.getJSONObject(0).getString("text"))
    }
    @Test fun pairingUsesTheNewOriginWithoutAnExistingCredential() {
        val request = pairingRequest("https://self-host.example/", "abc def ghi", "mobile-id", "Phone", "https://drinkcrabigator.com", "old-secret")
        assertEquals("https://self-host.example/api/pairing/claim", request.url.toString())
        assertNull(request.header("Authorization"))
        val body = okio.Buffer().also { request.body!!.writeTo(it) }.readUtf8()
        assertEquals("ABC-DEF-GHI", JSONObject(body).getString("pairing_token"))

        val sameHost = pairingRequest("https://drinkcrabigator.com/", "abc def ghi", "mobile-id", "Phone", "https://drinkcrabigator.com", "same-secret")
        assertEquals("Bearer same-secret", sameHost.header("Authorization"))
    }
    @Test fun pairingExtractsCodesAndTokensFromPastedUrls() {
        assertEquals("K7M-Q2P-9WX", normalizePairingCode("https://drinkcrabigator.com/dashboard?setup=k7mq2p9wx"))
        assertEquals("ABC-DEF-GHI", normalizePairingCode("crabigator://pair?code=abc-def-ghi"))
        assertEquals("rawToken12345", normalizePairingCode("crabigator://pair?t=rawToken12345&d=desk-1"))
        val pasted = formatPairingInput("https://drinkcrabigator.com/dashboard?setup=k7m-q2p-9wx")
        assertEquals("K7M-Q2P-9WX", pasted.text)
        assertTrue(pasted.extractedFromUrl)
        val typed = formatPairingInput("ab12")
        assertEquals("AB1-2", typed.text)
        assertFalse(typed.extractedFromUrl)
    }
    @Test fun sampleWorkspaceAnswersPromptAndWakesFlowOffline() {
        val prefs = SampleWorkspaceState.defaultPreferences()
        val initial = SampleWorkspaceState.create(now = 1_800_000_000L)
        assertEquals(2, initial.needsYouCount(prefs, 1_800_000_000L))
        assertEquals(true, initial.sessions.first { it.id == "sample-retry" }.flow?.waiting)
        val answered = initial.answer("sample-retry", 0, now = 1_800_000_010L)
        assertEquals(1, answered.needsYouCount(prefs, 1_800_000_010L))
        assertNull(answered.prompts["sample-retry"])
        val retry = answered.sessions.first { it.id == "sample-retry" }
        assertEquals("thinking", retry.state)
        assertEquals(false, retry.flow?.waiting)
        assertTrue(answered.screens["sample-retry"].orEmpty().contains("Exponential backoff"))
        assertTrue(answered.hasChanges)
        val messaged = answered.sendMessage("sample-retry", "Show the tests")
        assertTrue(messaged.screens["sample-retry"].orEmpty().contains("your message stayed on this device"))
    }
    @Test fun pairingRejectsInsecureOrEmbeddedCredentialOrigins() {
        for (origin in listOf("http://example.com", "https://user:password@example.com", "https://example.com/other", "https://example.com?token=secret")) {
            assertThrows(IllegalArgumentException::class.java) { pairingRequest(origin, "ABC-DEF-GHI", "id", "Phone") }
        }
    }
    @Test fun navigationAndSelectionMatchAllFiveAssistants() {
        fun keys(p: JSONObject, navigate: Int? = null, option: Int? = null): List<String> {
            val steps = PromptActions.action(p, option = option, navigate = navigate).body.getJSONArray("steps")
            return (0 until steps.length()).map { steps.getJSONObject(it).let { s -> s.optString("key", s.optString("text")) } }
        }
        val base = """{"prompt_type":"question","current_question":0,"cursor_row":1,"questions":[{"question":"Crust?","options":[{"label":"Thin"},{"label":"Thick"}]},{"question":"Toppings?","options":[{"label":"Cheese"},{"label":"Olives"}]},{"question":"Size?","options":[{"label":"Small"},{"label":"Large"}]}]}"""
        val claude = JSONObject(base)
        assertFalse(PromptActions.canGoBack(claude))
        assertTrue(PromptActions.canGoForward(claude))
        assertEquals("1 of 3", PromptActions.pageCounter(claude))
        assertEquals("Skip", PromptActions.forwardLabel(claude))
        assertEquals(listOf("right"), keys(claude, navigate = 1))

        claude.put("cursor_row", 3).put("checked", org.json.JSONArray("[2]"))
        assertTrue(PromptActions.isSelected(claude, 1))
        assertEquals("Next", PromptActions.forwardLabel(claude))
        assertEquals(listOf("up", "right"), keys(claude, navigate = 1))

        val grokLast = JSONObject(base).put("current_question", 2).put("ui", "grok_card")
        assertFalse(PromptActions.canGoForward(grokLast))
        assertEquals(listOf("2"), keys(grokLast, option = 1))

        val codexConfirm = JSONObject(base).put("review", org.json.JSONArray()).put("ui", "codex_confirm")
        assertEquals(listOf("escape"), keys(codexConfirm, navigate = -1))
        assertEquals(listOf("1", "enter"), keys(codexConfirm, option = 0))

        val codexAsync = JSONObject(base).put("current_question", 1).put("ui", "codex_async")
        assertEquals(listOf("shift_right"), keys(codexAsync, navigate = -1))
        assertEquals(listOf("shift_left"), keys(codexAsync, navigate = 1))

        val ocReview = JSONObject(base).put("review", org.json.JSONArray()).put("ui", "opencode")
        assertEquals(listOf("enter"), keys(ocReview, option = 0))
        assertEquals(listOf("escape"), keys(ocReview, option = 1))
        assertEquals(listOf("left"), keys(ocReview, navigate = -1))

        val agyWrite = JSONObject(base).put("current_question", 1).put("ui", "antigravity_write_in")
        assertEquals(listOf("escape", "left"), keys(agyWrite, navigate = -1))
    }
}
