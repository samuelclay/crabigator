import SwiftUI

/// An offline walkthrough, available to everyone without an account or pairing.
struct DemoView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var selected: Int?
    @State private var board = false
    @State private var answer: String?
    @State private var draft = ""
    @State private var messages = ""
    @State private var pinned = true
    @State private var preferences = Preferences()
    #if targetEnvironment(macCatalyst)
    @State private var composing = false
    #else
    @FocusState private var composing: Bool
    #endif
    private let titles = ["Add dark mode", "Improve search"]
    private var canSend: Bool { !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    private func sendSample() {
        guard canSend else { return }
        messages += "\n\n› \(draft)\n\nDemo only: your message stayed on this device. Pair a computer to send real prompts."
        draft = ""; pinned = true; composing = false
    }
    private var choices: some View {
        ForEach(["System", "Dark", "Light"], id: \.self) { choice in
            Button(choice) { answer = choice; pinned = true }.buttonStyle(.bordered)
        }
    }
    private var screen: String {
        if selected == 1 {
            return "Sample session · Codex\n\n› Make search easier to use.\n\nAdded keyboard navigation and clearer empty states.\n\n  ✓ 18 tests passed\n  + 64 lines  − 12 lines\n\nPR #24 · Improve search · Checks passed\n\nReady for review." + messages
        }
        return "Sample session · Claude Code\n\n› Add a dark theme to the settings page.\n\nUpdated the theme colors and saved the appearance preference.\n\n  ✓ 12 tests passed\n  + 42 lines  − 8 lines\n\n" + (answer.map { "› \($0)\n\nSample answer received. The preview now uses \($0.lowercased())." } ?? "Which theme should be the default?") + messages
    }
    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Text("Sample data · Nothing is sent to a computer or AI service")
                    .font(.caption).foregroundStyle(Crab.mint).padding(12).frame(maxWidth: .infinity).background(Crab.panel)
                if selected == nil {
                    Picker("View", selection: $board) { Text("Sessions").tag(false); Text("PR board").tag(true) }
                        .pickerStyle(.segmented).padding()
                    List {
                        Section("Demo computer · example / website") {
                            ForEach(titles.indices, id: \.self) { index in
                                Button { selected = index; messages = ""; draft = ""; pinned = true } label: {
                                    VStack(alignment: .leading, spacing: 8) {
                                        Text(board ? "PR #\(23 + index) · \(titles[index])" : titles[index]).foregroundStyle(Crab.title)
                                        Text(index == 0 && answer == nil ? "Question · Choose a default theme" : "Complete · Checks passed").font(.caption).foregroundStyle(index == 0 && answer == nil ? Crab.orange : Crab.mint)
                                        Text(index == 0 ? "+42 −8 · Claude Code" : "+64 −12 · Codex").font(.caption.monospaced()).foregroundStyle(Crab.muted)
                                    }.padding(.vertical, 8).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                                }.buttonStyle(.plain).listRowBackground(Crab.panel)
                            }
                        }
                    }.scrollContentBackground(.hidden)
                    Text("Pair your computer to see live sessions, send prompts, and receive notifications.")
                        .font(.footnote).foregroundStyle(Crab.muted).padding()
                } else {
                    HStack {
                        Text(titles[selected!]).font(.headline)
                        Spacer()
                        Button("A−") { preferences.fontSize = max(9, preferences.fontSize - 1) }.buttonStyle(.borderless).accessibilityLabel("Smaller terminal text")
                        Button("A+") { preferences.fontSize = min(24, preferences.fontSize + 1) }.buttonStyle(.borderless).accessibilityLabel("Larger terminal text")
                    }.padding()
                    TerminalViewport(history: "", screen: screen, preferences: preferences, pinned: $pinned)
                    #if targetEnvironment(macCatalyst)
                    let showQuestion = selected == 0 && answer == nil
                    #else
                    let showQuestion = selected == 0 && answer == nil && !composing
                    #endif
                    if showQuestion {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("Which theme should be the default?").font(.headline)
                            ViewThatFits(in: .horizontal) {
                                HStack { choices }.fixedSize(horizontal: true, vertical: false)
                                VStack(alignment: .leading) { choices }
                            }
                        }.padding().frame(maxWidth: .infinity, alignment: .leading).background(Crab.panel)
                    }
                    HStack {
                        #if targetEnvironment(macCatalyst)
                        MessageField(placeholder: "Try a sample message", accessibilityName: "demo-message", text: $draft, focused: $composing, maxLines: 4, onReturn: sendSample)
                            .padding(.horizontal, 10).padding(.vertical, 8)
                            .background(Crab.panel, in: RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).stroke(Crab.line))
                            .contentShape(RoundedRectangle(cornerRadius: 8))
                            .onTapGesture { composing = true }
                            .onKeyPress(.escape) { composing = false; return .handled }
                        #else
                        TextField("Try a sample message", text: $draft, axis: .vertical).lineLimit(1...4).textFieldStyle(.roundedBorder).focused($composing).accessibilityIdentifier("demo-message")
                        #endif
                        Button("Send", action: sendSample).buttonStyle(.borderedProminent).foregroundStyle(Crab.ink).disabled(!canSend)
                    }.padding()
                }
            }.background(Crab.ink).navigationTitle("Crabigator demo").navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItemGroup(placement: .keyboard) { Spacer(); Button("Hide keyboard") { composing = false }.accessibilityIdentifier("demo-hide-keyboard") }
                    ToolbarItem(placement: .topBarLeading) { if selected != nil { Button("Back") { selected = nil }.keyboardShortcut("[", modifiers: .command) } }
                    ToolbarItem(placement: .topBarTrailing) { Button("Done") { dismiss() }.keyboardShortcut(.cancelAction) }
                }
        }
        #if targetEnvironment(macCatalyst)
        .frame(minWidth: 460, idealWidth: 560, minHeight: 480, idealHeight: 620)
        .presentationSizing(.fitted)
        #endif
        .preferredColorScheme(.dark).tint(Crab.orange)
    }
}
