import Foundation

struct TerminalAction {
    var route: String
    var body: JSON
}
enum PromptActions {
    static func hasPreview(_ p: JSON) -> Bool { question(p)?.array("options").contains { $0["preview"] is String } == true }
    static func isScreenDriven(_ p: JSON) -> Bool { p.text("prompt_type") == "question" && (p["current_question"] != nil || p["review"] != nil) }
    static func hasReviewTab(_ p: JSON) -> Bool {
        let ui = p.text("ui")
        return p.array("questions").count > 1 && (ui.isEmpty || ui == "claude" || ui.hasPrefix("opencode"))
    }
    static func isSelected(_ p: JSON, option: Int) -> Bool { (p["checked"] as? [Int] ?? []).contains(option + 1) }
    static func isAnswered(_ p: JSON) -> Bool { !(p["checked"] as? [Int] ?? []).isEmpty || !p.text("custom_text").isEmpty }
    static func isCustomSelected(_ p: JSON) -> Bool {
        guard p["review"] == nil, let count = question(p)?.array("options").count else { return false }
        return !p.text("custom_text").isEmpty || (p["checked"] as? [Int] ?? []).contains(count + 1)
    }
    static func canGoBack(_ p: JSON) -> Bool {
        guard isScreenDriven(p) else { return false }
        if p["review"] != nil { return true }
        return p.array("questions").count > 1 && p.int("current_question") > 0
    }
    static func canGoForward(_ p: JSON) -> Bool {
        guard isScreenDriven(p), p["review"] == nil else { return false }
        let total = p.array("questions").count, i = p.int("current_question")
        guard total > 1 else { return false }
        return i + 1 < total || hasReviewTab(p)
    }
    static func pageCounter(_ p: JSON) -> String? {
        guard p.text("prompt_type") == "question" else { return nil }
        if p["review"] != nil { return p.text("ui") == "codex_confirm" ? "Confirm" : "Review" }
        let total = p.array("questions").count
        return total > 1 ? "\(p.int("current_question") + 1) of \(total)" : nil
    }
    static func forwardLabel(_ p: JSON) -> String {
        let total = p.array("questions").count, i = p.int("current_question")
        if p["review"] == nil && i + 1 == total && hasReviewTab(p) { return "Review" }
        return isAnswered(p) ? "Next" : "Skip"
    }
    /// Grok binds options 1-9 to digits and 10-15 to a-f.
    static func grokKey(_ number: Int) -> String {
        if (1...9).contains(number) { return String(number) }
        if (10...15).contains(number) { return String(UnicodeScalar(97 + number - 10)!) }
        return String(number)
    }
    /// Page identity excludes cursor, ticks and typed text so edits don't restart transitions.
    static func pageID(_ p: JSON) -> String {
        let content: JSON = p.text("prompt_type") == "question"
            ? ["type": "question", "questions": p.array("questions"), "page": p.int("current_question"), "review": p["review"] ?? NSNull()]
            : p
        return String(data: (try? JSONSerialization.data(withJSONObject: content, options: [.sortedKeys])) ?? Data(), encoding: .utf8) ?? ""
    }
    /// The question on the page shown. The review page shows none: it has no page number,
    /// and reading that as the first question gave its two choices that question's checkboxes.
    static func question(_ p: JSON) -> JSON? {
        if p["review"] != nil { return nil }
        let qs = p.array("questions"), i = p.int("current_question"); return qs.indices.contains(i) ? qs[i] : nil
    }
    static func details(_ p: JSON) -> String {
        guard let input = p["tool_input"], !(input is NSNull) else { return "" }
        if p.text("tool_name") == "Bash", let j = input as? JSON, Set(j.keys).isSubset(of: ["command", "description"]), !j.text("command").isEmpty { return j.text("command") }
        if let text = input as? String { return text }
        return (try? JSONSerialization.data(withJSONObject: input, options: [.prettyPrinted, .sortedKeys, .fragmentsAllowed])).flatMap { String(data: $0, encoding: .utf8) } ?? ""
    }
    static func title(_ p: JSON) -> String {
        switch p.text("prompt_type") {
        case "question":
            if p["review"] != nil { return p.text("ui") == "codex_confirm" ? "Submit with unanswered questions?" : "Review your answers" }
            return question(p)?.text("question", "A question needs your answer") ?? "A question needs your answer"
        case "permission": return "Allow \(p.text("tool_name", "this action"))?"
        case "text": return p.text("state") == "permission" ? "Permission requested. Open the session to review." : "Your session has a question."
        default: return "Ready to start the plan?"
        }
    }
    static func options(_ p: JSON) -> [JSON] {
        if p.text("prompt_type") != "question" { return p.array("options") }
        if p["review"] != nil {
            if p.text("ui") == "codex_confirm" { return [["label": "Proceed", "value": "1"], ["label": "Go back", "value": "2"]] }
            return [["label": "Submit answers", "value": "1"], ["label": "Cancel", "value": "2"]]
        }
        return question(p)?.array("options") ?? []
    }
    /// Whether two prompts show the same page. The terminal repaints a page as its
    /// cursor moves, which changes the revision but not what a choice means.
    static func samePage(_ a: JSON, _ b: JSON) -> Bool {
        var a = a, b = b
        a.removeValue(forKey: "cursor_row"); b.removeValue(forKey: "cursor_row")
        return NSDictionary(dictionary: a).isEqual(to: b)
    }
    static func allowsText(_ p: JSON) -> Bool {
        if p.text("prompt_type") == "text" { return p.text("state") == "question" }
        return p["review"] == nil && !hasPreview(p) && question(p)?.bool("allows_other", true) == true
    }
    /// `toggling` flips those checkboxes of a multi-select page before submitting it.
    /// `navigate` steps backward (`< 0`) or forward (`> 0`) between question pages.
    static func action(_ p: JSON, option: Int? = nil, text: String? = nil, submit: Bool = false, toggling: [Int] = [], navigate: Int? = nil) throws -> TerminalAction {
        func invalid(_ message: String) -> APIError { APIError(status: 409, message: message) }
        if let navigate {
            guard navigate < 0 ? canGoBack(p) : canGoForward(p) else { throw invalid("Cannot move to another question from here.") }
            var steps: [JSON] = []
            func key(_ value: String) { steps.append(["type": "key", "key": value]) }
            let ui = p.text("ui")
            if p["review"] != nil {
                key(ui == "codex_confirm" ? "escape" : "left")
            } else if ui == "codex_async" {
                key(navigate < 0 ? "shift_right" : "shift_left")
            } else {
                let count = question(p)?.array("options").count ?? 0
                let cursor = p.int("cursor_row", 1)
                if ui == "antigravity_write_in" || ui == "opencode_write_in" || ui == "codex_sync_notes" || ui == "grok_card_editing" {
                    key("escape")
                } else if !ui.hasPrefix("grok_card") && ui != "antigravity" && ui != "opencode" && ui != "codex_sync" && cursor == count + 1 {
                    key("up")
                }
                key(navigate < 0 ? "left" : "right")
            }
            return TerminalAction(route: "key-sequence", body: ["steps": steps])
        }
        if let option, !options(p).indices.contains(option) { throw invalid("This choice is no longer available.") }
        if !toggling.isEmpty, question(p)?.bool("multi_select") != true || p["review"] != nil || !toggling.allSatisfy(options(p).indices.contains) { throw invalid("This choice is no longer available.") }
        if p.text("prompt_type") == "text" {
            guard p.text("state") == "question", let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw invalid("Open this session to review the request.") }
            return TerminalAction(route: "answer", body: ["text": text])
        }
        if p.text("prompt_type") != "question" {
            guard let option else { throw invalid("Choose an option in the app.") }
            return TerminalAction(route: "answer", body: ["text": options(p)[option].text("value")])
        }
        var steps: [JSON] = []
        func key(_ value: String) { steps.append(["type": "key", "key": value]) }
        func type(_ value: String) { steps.append(["type": "text", "text": value]) }
        let ui = p.text("ui")
        if p["review"] != nil {
            guard let option else { throw invalid("Choose Submit or Cancel.") }
            if ui == "opencode" {
                key(option == 0 ? "enter" : "escape")
            } else if ui == "codex_confirm" {
                if option == 0 { type("1"); key("enter") } else { key("escape") }
            } else {
                type(String(option + 1))
            }
            return TerminalAction(route: "key-sequence", body: ["steps": steps])
        }
        guard let q = question(p) else { throw invalid("This question is no longer available.") }
        let count = q.array("options").count, grok = ui.hasPrefix("grok_card"), grokEditing = ui == "grok_card_editing", multi = q.bool("multi_select")
        if ui.hasPrefix("antigravity") {
            let editing = ui == "antigravity_write_in"
            if editing && (option != nil || !toggling.isEmpty) { key("escape") }
            for index in toggling { type(String(index + 1)) }
            if let option {
                type(String(option + 1))
            } else {
                let existing = p.text("custom_text")
                if let text, !text.isEmpty {
                    if !editing || !toggling.isEmpty { type(String(count + 1)) }
                    if !existing.isEmpty { type("\u{5}"); for _ in 0..<min(2000, existing.count) { key("backspace") } }
                    type(text)
                }
                key("enter")
            }
            return TerminalAction(route: "key-sequence", body: ["steps": steps])
        }
        if ui.hasPrefix("opencode") {
            let editing = ui == "opencode_write_in"
            if editing && (option != nil || !toggling.isEmpty) { key("escape") }
            for index in toggling { type(String(index + 1)) }
            if let option {
                type(String(option + 1))
            } else {
                let existing = p.text("custom_text")
                if let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    if !editing || !toggling.isEmpty { type(String(count + 1)) }
                    if !existing.isEmpty { type("\u{5}"); for _ in 0..<min(2000, existing.count) { key("backspace") } }
                    type(text); steps.append(["type": "delay", "ms": 50]); key("enter")
                    if multi { steps.append(["type": "delay", "ms": 50]) }
                } else if editing {
                    key("escape")
                }
                if multi { key(p.array("questions").count > 1 ? "right" : "enter") }
            }
            return TerminalAction(route: "key-sequence", body: ["steps": steps])
        }
        var cursor = p.int("cursor_row", 1)
        func move(_ target: Int) { for _ in 0..<min(100, abs(target - cursor)) { key(target > cursor ? "down" : "up") }; cursor = target }
        func pick(_ option: Int) {
            if hasPreview(p) {
                type(String(option + 1)); key("enter"); return
            }
            if ui == "codex_sync_notes" || grokEditing { key("escape") }
            else if !grok && ui != "codex_sync" && cursor == count + 1 { key("up"); cursor -= 1 }
            if grok && multi { move(option + 1); key("space") }
            else if grok { type(grokKey(option + 1)) }
            else if p["cursor_row"] != nil || multi { type(String(option + 1)) }
            else { move(option + 1); key("enter") }
        }
        if let option { pick(option) }
        else if text != nil || submit {
            // Claude's digits tick a row without moving the cursor; Grok's Space ticks the row under it.
            toggling.forEach(pick)
            if let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                guard q.bool("allows_other", true) else { throw invalid("This question requires one of its choices.") }
                let existing = p.text("custom_text")
                if grok { if !grokEditing { type("z") } }
                // The row's number moves onto an empty text row but sends the text already on it.
                else if !multi && existing.isEmpty { if cursor != count + 1 { type(String(count + 1)) }; cursor = count + 1 }
                else { move(count + 1) }
                // Arrows leave the caret at the start of the text; Ctrl+E jumps to its end to delete it.
                if !grok && !existing.isEmpty { type("\u{5}") }
                for _ in 0..<min(2000, existing.count) { key("backspace") }
                type(text); steps.append(["type": "delay", "ms": 50])
                if grok && multi { key("escape") }
            }
            if grok && multi { key(p.int("current_question") + 1 < p.array("questions").count ? "right" : "enter") }
            else if multi { move(count + 2); key("enter") }
            else { key("enter") }
        }
        return TerminalAction(route: "key-sequence", body: ["steps": steps])
    }
}
func terminalKey(_ key: String, shift: Bool = false, control: Bool = false, alt: Bool = false) -> String {
    let m = 1 + (shift ? 1 : 0) + (alt ? 2 : 0) + (control ? 4 : 0)
    if let cursor = ["↑": "A", "↓": "B", "→": "C", "←": "D", "Home": "H", "End": "F"][key] { return m == 1 ? "\u{1b}[\(cursor)" : "\u{1b}[1;\(m)\(cursor)" }
    if let n = ["Insert": 2, "Delete": 3, "PgUp": 5, "PgDn": 6][key] { return m == 1 ? "\u{1b}[\(n)~" : "\u{1b}[\(n);\(m)~" }
    if key == "⌫" && (control || alt) { return "\u{1b}\u{7f}" }
    if key == "Tab" { return shift ? "\u{1b}[Z" : control ? "\u{1b}[9;\(m)~" : "\t" }
    var value: String
    switch key {
    case "Esc": value = "\u{1b}"
    case "Enter": value = shift || control ? "\u{1b}[13;\(m)u" : "\r"
    case "⌫": value = "\u{7f}"
    case "Space": value = control ? "\0" : " "
    default:
        if control, key.count == 1, let scalar = key.uppercased().unicodeScalars.first, (65...90).contains(scalar.value) { value = String(UnicodeScalar(scalar.value - 64)!) }
        else { value = shift ? key.uppercased() : key.lowercased() }
    }
    return alt && !(key == "Enter" && (shift || control)) ? "\u{1b}" + value : value
}
