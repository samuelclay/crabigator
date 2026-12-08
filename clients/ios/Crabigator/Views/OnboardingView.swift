import SwiftUI
import UIKit

/// Centered pre-pairing onboarding screen (Option C) for Mac, iPad, and iPhone.
struct OnboardingView: View {
    @ObservedObject var model: SessionModel
    @State private var agent: CliAgent = .claude
    @State private var demo = false
    @State private var code = ""
    @State private var extractedHint = false
    @State private var server = ""
    @State private var serverOpen = false
    @State private var copiedKey = ""
    @FocusState private var codeFocused: Bool

    private var headline: String {
        #if targetEnvironment(macCatalyst)
        "Mission control for your CLI agents."
        #else
        "Take your CLI agents with you."
        #endif
    }

    private var subtitle: String {
        #if targetEnvironment(macCatalyst)
        "Keep running agents in your terminal. Watch every machine, track pull requests, and answer prompts here."
        #else
        "Run your coding agent in your computer’s terminal. Follow live screens, track pull requests, and answer prompts here."
        #endif
    }

    private var installStepTitle: String {
        #if targetEnvironment(macCatalyst)
        "Install the CLI on this Mac"
        #else
        "Install the CLI on your computer"
        #endif
    }

    private var canPair: Bool {
        !code.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !model.loading
    }

    private func submit() {
        guard canPair else { return }
        let targetOrigin = server.trimmingCharacters(in: .whitespacesAndNewlines)
        Task { await model.pair(code: code, origin: targetOrigin.isEmpty ? model.origin : targetOrigin) }
    }

    private func copy(_ text: String, key: String) {
        UIPasteboard.general.string = text
        copiedKey = key
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            if copiedKey == key { copiedKey = "" }
        }
    }

    private func pasteFromClipboard() {
        guard let raw = UIPasteboard.general.string, !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        applyCodeInput(raw)
    }

    private func applyCodeInput(_ raw: String) {
        let formatted = API.formatPairingInput(raw)
        code = formatted.text
        extractedHint = formatted.extractedFromURL
    }

    var body: some View {
        GeometryReader { geometry in
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                compactBrandLockup

                VStack(alignment: .leading, spacing: 5) {
                    Text(headline)
                        .font(.system(size: 21, weight: .bold))
                        .foregroundStyle(Crab.text)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(subtitle)
                        .font(.system(size: 13.5))
                        .foregroundStyle(Crab.soft)
                        .fixedSize(horizontal: false, vertical: true)
                }

                livePreviewStrip

                VStack(alignment: .leading, spacing: 10) {
                    AgentChipPicker(selected: $agent)
                    stepRow(number: 1, title: installStepTitle, command: CliAgent.installCommand, key: "install", note: "Node 18+ · macOS, Linux, Windows")
                    stepRow(number: 2, title: "Start \(agent.name) in a project", command: agent.command, key: "run", note: "Keys and scrollback stay unchanged.")
                    stepRow(number: 3, title: "Get a pairing code", command: CliAgent.pairCommand, key: "pair", note: nil)

                    #if targetEnvironment(macCatalyst)
                    Button {
                        copy(CliAgent.oneStepMacPairCommand, key: "onestep")
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: copiedKey == "onestep" ? "checkmark" : "terminal")
                                .font(.system(size: 11, weight: .semibold))
                            Text(copiedKey == "onestep" ? "Copied one-step Mac command" : "Copy one-step Mac pair command")
                                .font(.system(size: 12, weight: .medium))
                        }
                        .foregroundStyle(copiedKey == "onestep" ? Crab.mint : Crab.cyan)
                        .padding(.leading, 26)
                        .frame(minHeight: 28, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help(CliAgent.oneStepMacPairCommand)
                    .accessibilityIdentifier("Copy one-step Mac pair command")
                    #else
                    ShareLink(item: agent.shareCommandsBlock) {
                        HStack(spacing: 5) {
                            Image(systemName: "square.and.arrow.up")
                                .font(.system(size: 11, weight: .semibold))
                            Text("Share setup commands to computer")
                                .font(.system(size: 12.5, weight: .medium))
                        }
                        .foregroundStyle(Crab.cyan)
                        .padding(.leading, 26)
                        .frame(minHeight: 34, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                    .accessibilityIdentifier("Share setup commands")
                    #endif
                }

                Crab.line.frame(height: 1)

                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 8) {
                        HStack(spacing: 6) {
                            TextField("ABC-DEF-GHI", text: Binding(
                                get: { code },
                                set: { applyCodeInput($0) }
                            ))
                            .font(.system(size: 14, design: .monospaced))
                            .textInputAutocapitalization(.characters)
                            .autocorrectionDisabled()
                            .focused($codeFocused)
                            .onSubmit(submit)
                            .accessibilityLabel("Pairing code")
                            .accessibilityIdentifier("Pairing code")

                            Button("Paste", action: pasteFromClipboard)
                                .font(.system(size: 11.5, weight: .semibold))
                                .foregroundStyle(Crab.cyan)
                                .padding(.horizontal, 8)
                                .padding(.vertical, 5)
                                .background(Crab.cyan.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
                                .buttonStyle(.plain)
                                .accessibilityLabel("Paste pairing code or link")
                        }
                        .padding(.horizontal, 12)
                        .frame(minHeight: 42)
                        .background(Crab.well, in: RoundedRectangle(cornerRadius: 10))
                        .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(Crab.line) }

                        Button(model.loading ? "Connecting…" : "Pair", action: submit)
                            .buttonStyle(.borderedProminent)
                            .controlSize(.large)
                            .tint(Crab.orange)
                            .foregroundStyle(canPair ? Crab.ink : Crab.soft)
                            .keyboardShortcut(.defaultAction)
                            .disabled(!canPair)
                    }

                    if extractedHint {
                        Text("Extracted pairing code from pasted link.")
                            .font(.caption)
                            .foregroundStyle(Crab.mint)
                    } else {
                        Text("You can paste a pairing link, or get a code in Account → Pair another device.")
                            .font(.caption)
                            .foregroundStyle(Crab.dim)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    if serverOpen {
                        TextField("HTTPS server address", text: $server)
                            .font(.system(size: 12.5, design: .monospaced))
                            .keyboardType(.URL)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .padding(.horizontal, 12)
                            .frame(minHeight: 38)
                            .background(Crab.well, in: RoundedRectangle(cornerRadius: 9))
                            .overlay { RoundedRectangle(cornerRadius: 9).strokeBorder(Crab.line) }
                            .onSubmit(submit)
                            .accessibilityLabel("HTTPS server address")
                    }
                }

                Button { demo = true } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "play.rectangle")
                            .font(.system(size: 13, weight: .medium))
                        Text("Explore interactive demo")
                            .font(.system(size: 13.5, weight: .semibold))
                    }
                    .foregroundStyle(Crab.text)
                    .frame(maxWidth: .infinity, minHeight: 42)
                    .background(Crab.panel, in: RoundedRectangle(cornerRadius: 10))
                    .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(Crab.line) }
                    .contentShape(RoundedRectangle(cornerRadius: 10))
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("Try a demo")
                .sheet(isPresented: $demo) {
                    DemoView {
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { codeFocused = true }
                    }
                }

                HStack(spacing: 12) {
                    Link("Privacy policy", destination: URL(string: "https://drinkcrabigator.com/privacy")!)
                        .foregroundStyle(Crab.dim)
                    Text("·").foregroundStyle(Crab.box)
                    Button(serverOpen ? "Hide server" : "Server") { serverOpen.toggle() }
                        .buttonStyle(.plain)
                        .foregroundStyle(Crab.dim)
                    Text("·").foregroundStyle(Crab.box)
                    Link("Website", destination: URL(string: "https://drinkcrabigator.com")!)
                        .foregroundStyle(Crab.dim)
                }
                .font(.caption)
                .frame(maxWidth: .infinity, alignment: .center)
            }
                .padding(22)
                .background(Crab.tile, in: RoundedRectangle(cornerRadius: 18))
                .overlay { RoundedRectangle(cornerRadius: 18).strokeBorder(Crab.line) }
                .frame(maxWidth: 500)
                .padding(.horizontal, 16)
                .padding(.vertical, 16)
                .frame(maxWidth: .infinity, minHeight: geometry.size.height)
            }
        }
        .background(Crab.ink)
    }

    private var compactBrandLockup: some View {
        HStack(spacing: 12) {
            Image("Crabigator")
                .interpolation(.none)
                .resizable()
                .frame(width: 34, height: 34)
            Image("Wordmark")
                .interpolation(.none)
                .resizable()
                .aspectRatio(220.0 / 23.0, contentMode: .fit)
                .frame(height: 17)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Crabigator")
        .accessibilityAddTraits(.isHeader)
    }

    private var livePreviewStrip: some View {
        let mark = agent.previewMark
        let shape = RoundedRectangle(cornerRadius: 12)
        return Button { demo = true } label: {
            HStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 6) {
                        Text(mark.glyph)
                            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                            .frame(width: 30, height: 18)
                            .foregroundStyle(Crab.hex(mark.fg))
                            .background(Crab.hex(mark.bg), in: RoundedRectangle(cornerRadius: 4))
                        Text("Webhook delivery retries")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundStyle(Crab.title)
                            .lineLimit(1)
                        Spacer(minLength: 2)
                        Text("?")
                            .font(.system(size: 11, weight: .bold, design: .monospaced))
                            .frame(width: 15, height: 17)
                            .foregroundStyle(Crab.ink)
                            .background(Crab.deepOrange, in: RoundedRectangle(cornerRadius: 3))
                    }
                    Text("Asking whether failed webhooks retry with backoff")
                        .font(.system(size: 11.5))
                        .foregroundStyle(Crab.recap)
                        .lineLimit(1)
                    HStack(spacing: 4) {
                        Text("ClayBook").foregroundStyle(Crab.yellow)
                        Text("·").foregroundStyle(Crab.dim)
                        Text(agent.name).foregroundStyle(Crab.soft)
                        Text("·").foregroundStyle(Crab.dim)
                        Text("#418").foregroundStyle(Crab.purple)
                        Text("+148").foregroundStyle(Crab.mint)
                        Text("−32").foregroundStyle(Crab.red)
                    }
                    .font(.system(size: 10, design: .monospaced))
                    .lineLimit(1)
                    .minimumScaleFactor(0.75)
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity, alignment: .leading)

                FlowView(flow: agent.previewFlow)
                    .frame(width: 82)
                    .frame(maxHeight: .infinity)
                    .overlay(alignment: .leading) { Crab.line.frame(width: 0.5) }
                    .overlay(alignment: .bottomTrailing) {
                        Text("Sample")
                            .font(.system(size: 8.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(Crab.mint)
                            .padding(.horizontal, 4)
                            .padding(.vertical, 1.5)
                            .background(Crab.well.opacity(0.82), in: RoundedRectangle(cornerRadius: 3))
                            .padding(4)
                    }
            }
            .fixedSize(horizontal: false, vertical: true)
            .background(Crab.well, in: shape)
            .clipShape(shape)
            .overlay { shape.strokeBorder(Crab.orange.opacity(0.35), lineWidth: 1) }
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Sample live session preview for \(agent.name). Tap to open interactive demo.")
        .accessibilityIdentifier("Onboarding preview strip")
    }

    private func stepRow(number: Int, title: String, command: String, key: String, note: String?) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 8) {
                Text("\(number)")
                    .font(.system(size: 10.5, weight: .bold))
                    .foregroundStyle(Crab.orange)
                    .frame(width: 18, height: 18)
                    .background(Crab.orange.opacity(0.18), in: Circle())
                Text(title)
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundStyle(Crab.text)
            }
            HStack(spacing: 8) {
                Text(command)
                    .font(.system(size: 12.5, design: .monospaced))
                    .foregroundStyle(Crab.mint)
                    .lineLimit(1)
                    .minimumScaleFactor(0.78)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button(copiedKey == key ? "Copied" : "Copy") {
                    copy(command, key: key)
                }
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(copiedKey == key ? Crab.mint : Crab.soft)
                .padding(.horizontal, 9)
                .padding(.vertical, 5)
                .background(copiedKey == key ? Crab.mint.opacity(0.12) : Crab.panel, in: RoundedRectangle(cornerRadius: 6))
                .overlay {
                    RoundedRectangle(cornerRadius: 6)
                        .strokeBorder(copiedKey == key ? Crab.mint.opacity(0.45) : Crab.line)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Copy \(command)")
            }
            .padding(.horizontal, 11)
            .padding(.vertical, 7)
            .background(Crab.well, in: RoundedRectangle(cornerRadius: 9))
            .overlay { RoundedRectangle(cornerRadius: 9).strokeBorder(Crab.line.opacity(0.85)) }
            if let note {
                Text(note)
                    .font(.system(size: 11))
                    .foregroundStyle(Crab.dim)
                    .padding(.leading, 26)
            }
        }
    }
}

/// Refreshed paired-but-empty screen shown after pairing before any CLI sessions exist.
struct EmptySessionsView: View {
    @ObservedObject var model: SessionModel
    @State private var agent: CliAgent = .claude
    @State private var copied = false
    @State private var demo = false
    @State private var showPairAnother = false
    @State private var code = ""
    @State private var extractedHint = false

    private var desktopName: String { model.api.credentials.desktopName }
    private var connectedLabel: String {
        desktopName.isEmpty ? "Connected" : "Connected to \(desktopName)"
    }
    private var canPair: Bool {
        !code.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !model.loading
    }

    private func submit() {
        guard canPair else { return }
        Task { await model.pair(code: code, origin: model.origin) }
    }

    private func copyCommand() {
        UIPasteboard.general.string = agent.command
        copied = true
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            copied = false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 6) {
                Circle().fill(Crab.mint).frame(width: 7, height: 7).accessibilityHidden(true)
                Text(connectedLabel)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(Crab.mint)
                Spacer()
                Text("No sessions")
                    .font(.caption)
                    .foregroundStyle(Crab.dim)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(Crab.mint.opacity(0.09), in: Capsule())
            .overlay { Capsule().strokeBorder(Crab.mint.opacity(0.25)) }

            VStack(alignment: .leading, spacing: 4) {
                Text("Start your first session")
                    .font(.system(size: 18, weight: .bold))
                    .foregroundStyle(Crab.text)
                Text("Run Crabigator inside any project folder. Your terminal, recap, pull requests, and Flow scene will appear here live.")
                    .font(.system(size: 13))
                    .foregroundStyle(Crab.soft)
                    .fixedSize(horizontal: false, vertical: true)
            }

            AgentChipPicker(selected: $agent)

            HStack(spacing: 8) {
                Text(agent.command)
                    .font(.system(size: 13, design: .monospaced))
                    .foregroundStyle(Crab.mint)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button(copied ? "Copied" : "Copy", action: copyCommand)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(copied ? Crab.mint : Crab.soft)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(copied ? Crab.mint.opacity(0.12) : Crab.panel, in: RoundedRectangle(cornerRadius: 7))
                    .overlay { RoundedRectangle(cornerRadius: 7).strokeBorder(copied ? Crab.mint.opacity(0.45) : Crab.line) }
                    .buttonStyle(.plain)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(Crab.well, in: RoundedRectangle(cornerRadius: 10))
            .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(Crab.line) }

            Button { demo = true } label: {
                HStack(spacing: 10) {
                    FlowView(flow: agent.previewFlow)
                        .frame(width: 68, height: 38)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                        .overlay { RoundedRectangle(cornerRadius: 6).strokeBorder(Crab.line) }
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Explore interactive demo")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(Crab.text)
                        Text("Try Topline, PR board, and prompts offline")
                            .font(.caption)
                            .foregroundStyle(Crab.dim)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(Crab.dim)
                }
                .padding(10)
                .background(Crab.panel, in: RoundedRectangle(cornerRadius: 10))
                .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(Crab.line) }
                .contentShape(RoundedRectangle(cornerRadius: 10))
            }
            .buttonStyle(.plain)
            .sheet(isPresented: $demo) { DemoView() }

            Crab.line.frame(height: 1)

            DisclosureGroup("Pair another computer", isExpanded: $showPairAnother) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("Run crabigator pair on the other computer and paste its code or link.")
                        .font(.caption)
                        .foregroundStyle(Crab.dim)
                    HStack(spacing: 8) {
                        HStack(spacing: 6) {
                            TextField("ABC-DEF-GHI", text: Binding(
                                get: { code },
                                set: {
                                    let formatted = API.formatPairingInput($0)
                                    code = formatted.text
                                    extractedHint = formatted.extractedFromURL
                                }
                            ))
                            .font(.system(size: 13, design: .monospaced))
                            .textInputAutocapitalization(.characters)
                            .autocorrectionDisabled()
                            .onSubmit(submit)
                            .accessibilityLabel("Pairing code")
                            Button("Paste") {
                                if let raw = UIPasteboard.general.string {
                                    let formatted = API.formatPairingInput(raw)
                                    code = formatted.text
                                    extractedHint = formatted.extractedFromURL
                                }
                            }
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(Crab.cyan)
                            .buttonStyle(.plain)
                        }
                        .padding(.horizontal, 10)
                        .frame(minHeight: 38)
                        .background(Crab.well, in: RoundedRectangle(cornerRadius: 8))
                        .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(Crab.line) }

                        Button(model.loading ? "Connecting…" : "Pair", action: submit)
                            .buttonStyle(.borderedProminent)
                            .tint(Crab.orange)
                            .foregroundStyle(canPair ? Crab.ink : Crab.soft)
                            .disabled(!canPair)
                    }
                    if extractedHint {
                        Text("Extracted pairing code from pasted link.")
                            .font(.caption)
                            .foregroundStyle(Crab.mint)
                    }
                }
                .padding(.top, 8)
            }
            .font(.system(size: 13, weight: .medium))
            .foregroundStyle(Crab.cyan)
            .tint(Crab.cyan)
        }
        .padding(20)
        .background(Crab.tile, in: RoundedRectangle(cornerRadius: 16))
        .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(Crab.line) }
        .frame(maxWidth: 460)
    }
}

private struct AgentChipPicker: View {
    @Binding var selected: CliAgent
    var body: some View {
        FlowLayout(spacing: 6) {
            ForEach(CliAgent.allCases) { item in
                let active = selected == item
                Button { selected = item } label: {
                    Text(item.name)
                        .font(.system(size: 12, weight: active ? .semibold : .medium))
                        .foregroundStyle(active ? Crab.orange : Crab.soft)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(active ? Crab.orange.opacity(0.15) : Crab.panel, in: RoundedRectangle(cornerRadius: 8))
                        .overlay {
                            RoundedRectangle(cornerRadius: 8)
                                .strokeBorder(active ? Crab.orange.opacity(0.65) : Crab.line)
                        }
                        .contentShape(RoundedRectangle(cornerRadius: 8))
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("Agent \(item.name)")
                .accessibilityAddTraits(active ? [.isButton, .isSelected] : .isButton)
            }
        }
    }
}
