package com.crabigator.app

import org.json.JSONArray
import org.json.JSONObject

/** Share the exact same input translation between the app and notification replies. */
object PromptActions {
    fun hasPreview(prompt: JSONObject) = question(prompt)?.array("options")?.any { it.opt("preview") is String } == true
    fun isScreenDriven(prompt: JSONObject) = prompt.text("prompt_type") == "question" && (prompt.has("current_question") || prompt.has("review"))
    fun hasReviewTab(prompt: JSONObject): Boolean {
        val ui = prompt.text("ui")
        return prompt.array("questions").size > 1 && (ui.isEmpty() || ui == "claude" || ui.startsWith("opencode"))
    }
    fun isSelected(prompt: JSONObject, option: Int): Boolean =
        prompt.optJSONArray("checked")?.let { a -> (0 until a.length()).any { a.optInt(it) == option + 1 } } == true
    fun isAnswered(prompt: JSONObject): Boolean =
        (prompt.optJSONArray("checked")?.length() ?: 0) > 0 || prompt.text("custom_text").isNotEmpty()
    fun isCustomSelected(prompt: JSONObject): Boolean {
        if (prompt.has("review")) return false
        val count = question(prompt)?.array("options")?.size ?: return false
        return prompt.text("custom_text").isNotEmpty() || isSelected(prompt, count)
    }
    fun canGoBack(prompt: JSONObject): Boolean {
        if (!isScreenDriven(prompt)) return false
        if (prompt.has("review")) return true
        return prompt.array("questions").size > 1 && prompt.optInt("current_question", 0) > 0
    }
    fun canGoForward(prompt: JSONObject): Boolean {
        if (!isScreenDriven(prompt) || prompt.has("review")) return false
        val total = prompt.array("questions").size
        val index = prompt.optInt("current_question", 0)
        if (total <= 1) return false
        return index + 1 < total || hasReviewTab(prompt)
    }
    fun pageCounter(prompt: JSONObject): String? {
        if (prompt.text("prompt_type") != "question") return null
        if (prompt.has("review")) return if (prompt.text("ui") == "codex_confirm") "Confirm" else "Review"
        val total = prompt.array("questions").size
        return if (total > 1) "${prompt.optInt("current_question", 0) + 1} of $total" else null
    }
    fun forwardLabel(prompt: JSONObject): String {
        val total = prompt.array("questions").size
        val index = prompt.optInt("current_question", 0)
        if (!prompt.has("review") && index + 1 == total && hasReviewTab(prompt)) return "Review"
        return if (isAnswered(prompt)) "Next" else "Skip"
    }
    fun grokKey(number: Int): String = when (number) {
        in 1..9 -> number.toString()
        in 10..15 -> ('a'.code + number - 10).toChar().toString()
        else -> number.toString()
    }
    fun pageId(prompt: JSONObject): String = if (prompt.text("prompt_type") == "question")
        "${prompt.optJSONArray("questions")}:${prompt.optInt("current_question")}:${prompt.opt("review")}"
        else prompt.toString()
    data class Action(val route: String, val body: JSONObject)
    fun details(prompt: JSONObject): String {
        val input = prompt.opt("tool_input")?.takeUnless { it == JSONObject.NULL } ?: return ""
        if (prompt.text("tool_name") == "Bash" && input is JSONObject
            && input.keys().asSequence().all { it == "command" || it == "description" }) {
            input.text("command").takeIf { it.isNotBlank() }?.let { return it }
        }
        return input.toString()
    }
    /** The question on the page shown. The review page shows none: it has no page number,
     *  and reading that as the first question gave its two choices that question's checkboxes. */
    fun question(prompt: JSONObject) = if (prompt.has("review")) null
        else prompt.optJSONArray("questions")?.optJSONObject(prompt.optInt("current_question", 0))
    fun title(prompt: JSONObject): String = when (prompt.text("prompt_type")) {
        "question" -> if (prompt.has("review")) {
            if (prompt.text("ui") == "codex_confirm") "Submit with unanswered questions?" else "Review your answers"
        } else question(prompt)?.text("question") ?: "A question needs your answer"
        "text" -> if (prompt.text("state") == "permission") "Permission requested. Open the session to review." else "Your session has a question. Reply or open it for context."
        "permission" -> "Allow ${prompt.text("tool_name", "this action")}?"
        else -> "Ready to start the plan?"
    }
    fun options(prompt: JSONObject): List<JSONObject> = if (prompt.text("prompt_type") == "question") {
        if (prompt.has("review")) {
            if (prompt.text("ui") == "codex_confirm") listOf(JSONObject().put("label", "Proceed").put("value", "1"), JSONObject().put("label", "Go back").put("value", "2"))
            else listOf(JSONObject().put("label", "Submit answers").put("value", "1"), JSONObject().put("label", "Cancel").put("value", "2"))
        } else question(prompt)?.array("options").orEmpty()
    } else prompt.array("options")
    fun action(prompt: JSONObject, option: Int? = null, text: String? = null, submit: Boolean = false, navigate: Int? = null): Action {
        val steps = JSONArray()
        fun key(k: String) { steps.put(JSONObject().put("type", "key").put("key", k)) }
        fun type(t: String) { steps.put(JSONObject().put("type", "text").put("text", t)) }
        val ui = prompt.text("ui")
        if (navigate != null) {
            require(if (navigate < 0) canGoBack(prompt) else canGoForward(prompt)) { "Cannot move to another question from here." }
            if (prompt.has("review")) {
                key(if (ui == "codex_confirm") "escape" else "left")
            } else if (ui == "codex_async") {
                key(if (navigate < 0) "shift_right" else "shift_left")
            } else {
                val count = question(prompt)?.array("options")?.size ?: 0
                val cursor = prompt.optInt("cursor_row", 1)
                if (ui == "antigravity_write_in" || ui == "opencode_write_in" || ui == "codex_sync_notes" || ui == "grok_card_editing") {
                    key("escape")
                } else if (!ui.startsWith("grok_card") && ui != "antigravity" && ui != "opencode" && ui != "codex_sync" && cursor == count + 1) {
                    key("up")
                }
                key(if (navigate < 0) "left" else "right")
            }
            return Action("key-sequence", JSONObject().put("steps", steps))
        }
        if (prompt.text("prompt_type") == "text") {
            require(prompt.text("state") == "question" && !text.isNullOrBlank()) { "Open this session to review the request." }
            return Action("answer", JSONObject().put("text", text))
        }
        if (prompt.text("prompt_type") != "question") {
            require(option != null) { "Choose an option in the app." }
            return Action("answer", JSONObject().put("text", options(prompt)[option].text("value")))
        }
        if (option != null) require(option in options(prompt).indices) { "This choice is no longer available." }
        if (prompt.has("review")) {
            val choice = requireNotNull(option)
            when (ui) {
                "opencode" -> key(if (choice == 0) "enter" else "escape")
                "codex_confirm" -> if (choice == 0) { type("1"); key("enter") } else key("escape")
                else -> type((choice + 1).toString())
            }
            return Action("key-sequence", JSONObject().put("steps", steps))
        }
        val q = question(prompt) ?: error("This question is no longer available.")
        val count = q.array("options").size
        var cursor = prompt.optInt("cursor_row", 1)
        val grok = ui.startsWith("grok_card")
        val grokEditing = ui == "grok_card_editing"
        if (ui.startsWith("antigravity")) {
            val editing = ui == "antigravity_write_in"
            if (option != null) {
                if (editing) key("escape")
                type((option + 1).toString())
            } else {
                val existing = prompt.text("custom_text")
                if (!text.isNullOrBlank()) {
                    if (!editing) type((count + 1).toString())
                    if (existing.isNotEmpty()) { type("\u0005"); repeat(existing.length.coerceAtMost(2000)) { key("backspace") } }
                    type(text)
                }
                key("enter")
            }
            return Action("key-sequence", JSONObject().put("steps", steps))
        }
        if (ui.startsWith("opencode")) {
            val editing = ui == "opencode_write_in"
            val multi = q.optBoolean("multi_select")
            if (option != null) {
                if (editing) key("escape")
                type((option + 1).toString())
            } else {
                val existing = prompt.text("custom_text")
                if (!text.isNullOrBlank()) {
                    if (!editing) type((count + 1).toString())
                    if (existing.isNotEmpty()) { type("\u0005"); repeat(existing.length.coerceAtMost(2000)) { key("backspace") } }
                    type(text)
                    steps.put(JSONObject().put("type", "delay").put("ms", 50))
                    key("enter")
                    if (multi) steps.put(JSONObject().put("type", "delay").put("ms", 50))
                } else if (editing) {
                    key("escape")
                }
                if (multi) key(if (prompt.array("questions").size > 1) "right" else "enter")
            }
            return Action("key-sequence", JSONObject().put("steps", steps))
        }
        fun move(target: Int) { repeat(kotlin.math.abs(target - cursor).coerceAtMost(100)) { key(if (target > cursor) "down" else "up") }; cursor = target }
        if (option != null) {
            if (hasPreview(prompt)) {
                type((option + 1).toString()); key("enter")
                return Action("key-sequence", JSONObject().put("steps", steps))
            }
            if (ui == "codex_sync_notes" || grokEditing) key("escape")
            else if (!grok && ui != "codex_sync" && cursor == count + 1) { key("up"); cursor-- }
            when {
                grok && q.optBoolean("multi_select") -> { move(option + 1); key("space") }
                grok -> type(grokKey(option + 1))
                prompt.has("cursor_row") || q.optBoolean("multi_select") -> type((option + 1).toString())
                else -> { move(option + 1); key("enter") }
            }
        } else if (text != null || submit) {
            if (!text.isNullOrBlank()) {
                require(q.optBoolean("allows_other", true)) { "This question requires one of its choices." }
                val existing = prompt.text("custom_text")
                if (grok) { if (!grokEditing) type("z") }
                // The row's number moves onto an empty text row but sends the text already on it.
                else if (!q.optBoolean("multi_select") && existing.isEmpty()) {
                    if (cursor != count + 1) type((count + 1).toString())
                    cursor = count + 1
                } else move(count + 1)
                // Arrows leave the caret at the start of the text; Ctrl+E jumps to its end to delete it.
                if (!grok && existing.isNotEmpty()) type("\u0005")
                repeat(existing.length.coerceAtMost(2000)) { key("backspace") }
                type(text)
                steps.put(JSONObject().put("type", "delay").put("ms", 50))
                if (grok && q.optBoolean("multi_select")) key("escape")
            }
            // Grok accepts single-choice text with Enter. Escape/right is the
            // multi-select page navigation and can leave typed text unsubmitted.
            if (grok && q.optBoolean("multi_select")) key(if (prompt.optInt("current_question") + 1 < prompt.array("questions").size) "right" else "enter")
            else if (q.optBoolean("multi_select")) { move(count + 2); key("enter") }
            else key("enter")
        }
        return Action("key-sequence", JSONObject().put("steps", steps))
    }
}
