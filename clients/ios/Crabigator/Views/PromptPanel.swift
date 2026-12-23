import SwiftUI

/// Hold the outgoing card through the short gap between an accepted answer
/// and the desktop's next page. Retained and outgoing cards cannot send input.
struct PromptTransition: View {
    var prompt: JSON?
    var revision: Int?
    var textSize: CGFloat
    var disabled: Bool
    var send: (TerminalAction, Int?) -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var retained: JSON?
    private var displayed: JSON? { prompt ?? retained }
    private var updateID: String {
        guard let prompt else { return "" }
        return String(data: (try? JSONSerialization.data(withJSONObject: prompt, options: [.sortedKeys])) ?? Data(), encoding: .utf8) ?? ""
    }
    var body: some View {
        ZStack {
            if let displayed {
                let page = PromptActions.pageID(displayed)
                PromptPanel(prompt: displayed, revision: revision, textSize: textSize,
                            disabled: disabled || prompt.map(PromptActions.pageID) != page, send: send)
                    .id(page)
                    .transition(reduceMotion ? .opacity : .opacity.combined(with: .offset(y: 8)))
            }
        }.clipped()
            .animation(.easeInOut(duration: reduceMotion ? 0.12 : 0.22), value: displayed.map(PromptActions.pageID))
            .task(id: updateID) {
                if prompt == nil {
                    try? await Task.sleep(for: .milliseconds(300))
                    guard !Task.isCancelled else { return }
                }
                retained = prompt
            }
    }
}

struct PromptPanel: View {
    var prompt: JSON
    var revision: Int?
    var textSize: CGFloat
    var disabled: Bool
    var send: (TerminalAction, Int?) -> Void
    @State private var text = ""
    @State private var error: String?
    @State private var focused = false
    private func font(_ points: CGFloat, weight: Font.Weight = .regular, design: Font.Design = .default) -> Font {
        .system(size: textSize * points / 14, weight: weight, design: design)
    }
    var body: some View {
        ScrollViewReader { proxy in panel(proxy) }
    }
    private func panel(_ proxy: ScrollViewProxy) -> some View {
        let isQuestion = prompt.text("prompt_type") == "question"
        let multi = PromptActions.question(prompt)?.bool("multi_select") == true
        let customSelected = PromptActions.isCustomSelected(prompt)
        return ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                if let counter = PromptActions.pageCounter(prompt) {
                    let canBack = PromptActions.canGoBack(prompt)
                    let canNext = PromptActions.canGoForward(prompt)
                    HStack(spacing: 8) {
                        Button { act(navigate: -1) } label: {
                            HStack(spacing: 4) {
                                Image(systemName: "chevron.left")
                                Text("Back")
                            }
                            .font(font(13, weight: .semibold))
                            .padding(.vertical, 4).padding(.horizontal, 8)
                            .background(Crab.panel, in: RoundedRectangle(cornerRadius: 6))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .foregroundStyle(canBack && !disabled ? Crab.orange : Crab.muted.opacity(0.4))
                        .disabled(disabled || !canBack)
                        .accessibilityIdentifier("Prompt back")
                        Spacer()
                        Text(counter).font(font(12, weight: .semibold)).foregroundStyle(Crab.muted)
                            .accessibilityIdentifier("Prompt page counter")
                        Spacer()
                        Button { act(navigate: 1) } label: {
                            HStack(spacing: 4) {
                                Text(PromptActions.forwardLabel(prompt))
                                Image(systemName: "chevron.right")
                            }
                            .font(font(13, weight: .semibold))
                            .padding(.vertical, 4).padding(.horizontal, 8)
                            .background(Crab.panel, in: RoundedRectangle(cornerRadius: 6))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .foregroundStyle(canNext && !disabled ? Crab.orange : Crab.muted.opacity(0.4))
                        .disabled(disabled || !canNext)
                        .accessibilityIdentifier("Prompt next")
                    }
                }
                Text(PromptActions.title(prompt)).font(font(14, weight: .semibold)).foregroundStyle(Crab.orange)
                let details = PromptActions.details(prompt)
                if !details.isEmpty { Text(details).font(font(12, design: .monospaced)).textSelection(.enabled) }
                ForEach(Array(prompt.array("review").enumerated()), id: \.offset) { _, answer in
                    Text(answer.text("question") + "\n" + answer.text("answer")).font(font(13)).foregroundStyle(Crab.muted)
                }
                ForEach(Array(PromptActions.options(prompt).enumerated()), id: \.offset) { i, option in
                    let selected = isQuestion && prompt["review"] == nil && PromptActions.isSelected(prompt, option: i)
                    Button { act(option: i) } label: {
                        HStack(alignment: .top, spacing: 8) {
                            // Pick-any pages tick boxes; pick-one pages highlight chosen answers with a filled check circle.
                            if multi {
                                Image(systemName: selected ? "checkmark.square.fill" : "square")
                                    .foregroundStyle(selected ? Crab.orange : Crab.muted)
                                    .padding(.top, 10)
                            } else if isQuestion {
                                Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                                    .foregroundStyle(selected ? Crab.orange : Crab.muted)
                                    .padding(.top, 10)
                            }
                            VStack(alignment: .leading, spacing: 3) {
                                Text(option.text("label")).font(font(14, weight: selected ? .semibold : .regular))
                                if !option.text("description").isEmpty { Text(option.text("description")).font(font(12)).foregroundStyle(Crab.muted) }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading).padding(10)
                            .background(selected ? Crab.orange.opacity(0.14) : Crab.panel, in: RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).stroke(selected ? Crab.orange.opacity(0.75) : .clear, lineWidth: 1))
                        }.font(font(14)).contentShape(Rectangle())
                    }.buttonStyle(.plain).disabled(disabled).accessibilityIdentifier("Prompt option \(i + 1)")
                        .accessibilityValue(selected ? "Selected" : "")
                    if let preview = option["preview"] as? String {
                        ScrollView(.horizontal) { Text(preview).font(font(11, design: .monospaced)).fixedSize().padding(8) }
                            .background(Crab.panel, in: RoundedRectangle(cornerRadius: 6))
                    }
                }
                if PromptActions.allowsText(prompt) {
                    HStack {
                        MessageField(placeholder: "Your answer", text: $text, focused: $focused, maxLines: 4, fontSize: textSize) { if !disabled && !text.isEmpty { act(text: text) } }
                            .padding(.horizontal, 8).padding(.vertical, 7)
                            .background(customSelected ? Crab.orange.opacity(0.14) : Crab.panel, in: RoundedRectangle(cornerRadius: 6))
                            .overlay(RoundedRectangle(cornerRadius: 6).stroke(customSelected ? Crab.orange.opacity(0.75) : .clear, lineWidth: 1))
                            .contentShape(RoundedRectangle(cornerRadius: 6))
                            .onTapGesture { focused = true }
                        IconButton(icon: "arrow.up", label: "Send answer", enabled: !disabled && !text.isEmpty) { act(text: text) }
                    }.revealWriteIn(whenFocused: focused, in: proxy)
                }
                if multi && prompt["review"] == nil {
                    Button { act(submit: true) } label: {
                        Text("Continue").font(font(14, weight: .semibold)).padding(.horizontal, 16).padding(.vertical, 8)
                            .foregroundStyle(Crab.ink).background(Crab.orange, in: RoundedRectangle(cornerRadius: 8))
                            .contentShape(RoundedRectangle(cornerRadius: 8))
                    }.buttonStyle(.plain).disabled(disabled).opacity(disabled ? 0.45 : 1)
                }
                if let error { Text(error).font(font(12)).foregroundStyle(Crab.red) }
            }.padding(12)
        }.frame(maxHeight: 280).background(Crab.orange.opacity(0.06))
            .accessibilityIdentifier("Prompt panel")
            .onAppear { text = prompt.text("custom_text") }
            .onChange(of: PromptActions.pageID(prompt)) { _, _ in text = prompt.text("custom_text") }
            .onChange(of: prompt.text("custom_text")) { _, next in if !focused && !next.isEmpty { text = next } }
    }
    func act(option: Int? = nil, text: String? = nil, submit: Bool = false, navigate: Int? = nil) {
        do { send(try PromptActions.action(prompt, option: option, text: text, submit: submit, navigate: navigate), revision) } catch { self.error = error.localizedDescription }
    }
}

#if DEBUG
/// A local interview for UI tests; never connects or sends terminal input.
struct QuestionTransitionFixture: View {
    @State private var page = 0
    @State private var hidden = false
    @State private var cursor = 1
    @State private var sent = ""
    @State private var chosen: [Int: Int] = [:]
    private var prompt: JSON {
        var p: JSON = ["prompt_type": "question", "current_question": page, "cursor_row": cursor, "questions": [
            ["question": "Choose a layout", "options": [["label": "List", "preview": "┌─────────────┐\n│ Story list  │\n└─────────────┘"], ["label": "Cards", "preview": "[ Story ] [ Story ]"]]],
            ["question": "What happens at the end?", "options": [["label": "Repeat"], ["label": "Stop"]]],
            ["question": "Start automatically?", "options": [["label": "Yes"], ["label": "No"]]]]]
        if let row = chosen[page] { p["checked"] = [row] }
        return p
    }
    var body: some View {
        VStack {
            Text("Interview transition test").font(.headline)
            Text(sent).accessibilityIdentifier("last-question-action")
            Button("Refresh cursor") { cursor = cursor == 1 ? 2 : 1 }
            Spacer()
            PromptTransition(prompt: hidden ? nil : prompt, revision: hidden ? nil : page * 10 + cursor + chosen.count, textSize: 14,
                             disabled: hidden) { action, _ in
                let keys = action.body.array("steps").map { $0.text("text", $0.text("key")) }
                sent = keys.joined(separator: ",")
                hidden = true
                Task {
                    try? await Task.sleep(for: .milliseconds(120))
                    if keys.last == "left" {
                        page = max(0, page - 1); cursor = chosen[page] ?? 1; hidden = false
                    } else if keys.last == "right" {
                        if page < 2 { page += 1; cursor = chosen[page] ?? 1; hidden = false }
                    } else {
                        if let digit = keys.first.flatMap(Int.init) { chosen[page] = digit }
                        if page < 2 { page += 1; cursor = chosen[page] ?? 1; hidden = false }
                    }
                }
            }
            Text("Message composer").frame(maxWidth: .infinity).padding()
        }.background(Crab.ink)
    }
}
#endif
