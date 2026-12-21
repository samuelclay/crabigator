import SwiftUI

/// An offline 3-mode walkthrough (`Topline`, `List`, `PRs` + real `SessionModules` and `FlowView`),
/// available without an account or pairing. Never sends network requests or saves preferences.
struct DemoView: View {
    enum Mode: String, CaseIterable {
        case list, prs, topline
    }

    var onPair: (() -> Void)? = nil
    @Environment(\.dismiss) private var dismiss
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var workspace = SampleWorkspace()
    @State private var mode: Mode = .topline
    @State private var selectedID: String?
    @State private var expanded = true
    @State private var viewOpen = false
    @State private var collapsed: Set<String> = []
    @State private var draft = ""
    @State private var pinned = true
    @State private var modulesHeight: CGFloat = 140
    #if targetEnvironment(macCatalyst)
    @State private var composing = false
    #else
    @FocusState private var composing: Bool
    #endif

    private var selected: Session? {
        guard let selectedID else { return nil }
        return workspace.sessions.first { $0.id == selectedID }
    }
    private var spacing: BoardSpacing { BoardSpacing(density: workspace.preferences.density) }
    private var canSend: Bool { !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    private func sendSample() {
        guard let id = selectedID, canSend else { return }
        workspace.sendMessage(sessionID: id, text: draft)
        draft = ""
        pinned = true
        composing = false
    }

    private func select(_ session: Session) {
        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
            selectedID = session.id
            expanded = false
        }
        draft = ""
        pinned = true
    }

    private func closeDetail() {
        composing = false
        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
            selectedID = nil
            expanded = true
        }
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                HStack(spacing: 8) {
                    Circle().fill(Crab.mint).frame(width: 6, height: 6).accessibilityHidden(true)
                    Text("Sample data · Nothing is sent to a computer or AI service")
                        .font(.caption)
                        .foregroundStyle(Crab.mint)
                        .lineLimit(2)
                    Spacer(minLength: 4)
                    if workspace.hasChanges {
                        Button("Reset") {
                            workspace.reset()
                            draft = ""
                            pinned = true
                        }
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(Crab.cyan)
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("demo-reset")
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 9)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Crab.panel)

                GeometryReader { geometry in
                    let wide = horizontalSizeClass == .regular && geometry.size.width >= 700
                    let showSidebarSplit = wide && selected != nil && !expanded
                    if wide {
                        HStack(spacing: 0) {
                            boardPane(width: showSidebarSplit ? 330 : geometry.size.width, fullScreen: !showSidebarSplit, wide: true)
                                .frame(width: showSidebarSplit ? 330 : geometry.size.width)
                            if showSidebarSplit, let session = selected {
                                Crab.line.frame(width: 1)
                                detailPane(session, wide: true)
                                    .frame(maxWidth: .infinity)
                            }
                        }
                    } else if let session = selected {
                        detailPane(session, wide: false)
                    } else {
                        boardPane(width: geometry.size.width, fullScreen: true, wide: false)
                    }
                }
            }
            .background(Crab.ink)
            .foregroundStyle(Color(uiColor: TerminalText.rgb(0xE9EEF4)))
            .navigationTitle("Crabigator demo")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("Hide keyboard") { composing = false }
                        .accessibilityIdentifier("demo-hide-keyboard")
                }
                ToolbarItem(placement: .topBarLeading) {
                    if selected != nil && horizontalSizeClass != .regular {
                        Button("Back", action: closeDetail)
                            .keyboardShortcut("[", modifiers: .command)
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    HStack(spacing: 12) {
                        if let onPair {
                            Button("Pair") {
                                dismiss()
                                onPair()
                            }
                            .fontWeight(.semibold)
                            .foregroundStyle(Crab.orange)
                        }
                        Button("Done") { dismiss() }
                            .keyboardShortcut(.cancelAction)
                    }
                }
            }
        }
        #if targetEnvironment(macCatalyst)
        .frame(minWidth: 720, idealWidth: 980, minHeight: 540, idealHeight: 680)
        .presentationSizing(.fitted)
        #endif
        .preferredColorScheme(.dark)
        .tint(Crab.orange)
    }

    private func boardPane(width: CGFloat, fullScreen: Bool, wide: Bool) -> some View {
        let now = Int(Date().timeIntervalSince1970)
        let bands = buildToplineBands(
            sessions: workspace.sessions,
            prsBySession: workspace.ordering.prsBySession,
            preferences: workspace.preferences,
            query: "",
            now: now
        )
        let needsCount = bands.needsYou.count
        return ZStack(alignment: .bottom) {
            VStack(spacing: 0) {
                HStack(spacing: 8) {
                    Text(mode == .topline ? "Needs you pinned first" : mode == .prs ? "Open pull requests" : "Grouped by computer")
                        .font(.system(size: 12))
                        .foregroundStyle(Crab.dim)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    if wide && selected != nil {
                        Button {
                            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) { expanded.toggle() }
                        } label: {
                            Image(systemName: expanded ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundStyle(Crab.soft)
                                .frame(width: 32, height: 32)
                                .background(Crab.panel, in: Capsule())
                                .overlay { Capsule().strokeBorder(Crab.line) }
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(expanded ? "Return to session" : "Expand board")
                    }
                    ViewButton(open: viewOpen, identifier: "Demo view") { viewOpen = true }
                        .popover(isPresented: $viewOpen, attachmentAnchor: .rect(.bounds), arrowEdge: .top) {
                            demoViewPanel.panelPresentation()
                        }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)

                ScrollView {
                    Group {
                        switch mode {
                        case .topline:
                            toplineRows(bands: bands, width: width, fullScreen: fullScreen)
                        case .list:
                            listRows(width: width, fullScreen: fullScreen)
                        case .prs:
                            prBoardRows(width: width, fullScreen: fullScreen)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.bottom, 84)
                }
                .environment(\.boardTextSize, CGFloat(workspace.preferences.boardTextSize))
                .environment(\.boardSpacing, spacing)
            }

            demoModeFooter(needsCount: needsCount, wide: wide)
                .padding(.bottom, 14)
        }
    }

    private func toplineRows(bands: (needsYou: [ToplineEntry], activeRecent: [ToplineEntry], done: [ToplineEntry]), width: CGFloat, fullScreen: Bool) -> some View {
        let shown = workspace.preferences.shown(.toplineRow)
        let flowWidth: CGFloat = fullScreen && shown.contains("flow")
            ? min(130, (width * 0.16).rounded()) : 0
        let contentWidth = width - 24 - (flowWidth > 0 ? flowWidth + 10 : 0)
        let prColumn = shown.contains("prs") && contentWidth >= 700
        let sideTimes = (shown.contains("status") || shown.contains("promptRecency") || shown.contains("completionRecency")) && contentWidth >= 460
        return LazyVStack(spacing: spacing.gap(7)) {
            if !bands.needsYou.isEmpty {
                bandHeader("Needs you", count: bands.needsYou.count, accent: Crab.orange)
                ForEach(bands.needsYou) { entry in
                    toplineCard(entry, prColumn: prColumn, sideTimes: sideTimes, flowWidth: flowWidth)
                }
            } else {
                Text("All caught up — no sample sessions waiting on you.")
                    .font(.caption)
                    .foregroundStyle(Crab.mint)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Crab.mint.opacity(0.08), in: RoundedRectangle(cornerRadius: 8))
            }
            if !bands.activeRecent.isEmpty {
                bandHeader("Active & recent", count: bands.activeRecent.count, accent: Crab.cyan)
                    .padding(.top, 4)
                ForEach(bands.activeRecent) { entry in
                    toplineCard(entry, prColumn: prColumn, sideTimes: sideTimes, flowWidth: flowWidth)
                }
            }
            if !bands.done.isEmpty {
                bandHeader("Done", count: bands.done.count, accent: Crab.mint)
                    .padding(.top, 4)
                ForEach(bands.done) { entry in
                    toplineCard(entry, prColumn: prColumn, sideTimes: sideTimes, flowWidth: flowWidth)
                }
            }
        }
    }

    private func toplineCard(_ entry: ToplineEntry, prColumn: Bool, sideTimes: Bool, flowWidth: CGFloat) -> some View {
        let isSelected = selectedID == entry.session.id && !expanded
        let shape = RoundedRectangle(cornerRadius: 8)
        return Button { select(entry.session) } label: {
            ToplineRow(
                entry: entry,
                preferences: workspace.preferences,
                showProject: true,
                showMachine: true,
                prColumn: prColumn,
                showMergeColumn: prColumn,
                sideTimes: sideTimes,
                flowWidth: flowWidth,
                flowPaused: false,
                projectOptions: []
            )
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(shape.fill(isSelected ? Crab.orange.opacity(0.14) : entry.needsYou ? Crab.orange.opacity(0.06) : Crab.panel.opacity(0.65)))
            .clipShape(shape)
            .overlay {
                shape.strokeBorder(
                    isSelected ? Crab.orange : entry.needsYou ? Crab.orange.opacity(0.34) : Color.white.opacity(0.07),
                    lineWidth: isSelected ? 2 : 0.75
                )
            }
            .opacity(entry.session.active ? 1 : 0.58)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("Demo topline \(entry.session.id)")
    }

    private func listRows(width: CGFloat, fullScreen: Bool) -> some View {
        let visible = workspace.sessions.filter { workspace.preferences.showEnded || $0.active }
        let machines = workspace.ordering.machines.filter { m in visible.contains { $0.machine == m } }
        let columns = max(1, Int(width / 320))
        let cardWidth = (width - 24 - CGFloat(max(0, columns - 1)) * 8) / CGFloat(columns)
        let flowWidth: CGFloat = fullScreen && workspace.preferences.shows("flow", in: .listRow)
            ? min(110, (cardWidth * 0.16).rounded()) : 0
        return LazyVStack(spacing: spacing.gap(8)) {
            ForEach(machines, id: \.self) { machine in
                let rows = visible.filter { $0.machine == machine }
                Button {
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.25)) {
                        if !collapsed.insert(machine).inserted { collapsed.remove(machine) }
                    }
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "desktopcomputer")
                        Text(machine).foregroundStyle(Crab.computer(machine)).lineLimit(1)
                        Spacer()
                        Text("\(rows.count) \(rows.count == 1 ? "session" : "sessions")").boardFont(11)
                        Image(systemName: collapsed.contains(machine) ? "chevron.right" : "chevron.down").boardFont(11)
                    }
                    .boardFont(13, weight: .medium)
                    .foregroundStyle(Crab.muted)
                    .padding(.vertical, 8)
                    .padding(.horizontal, 6)
                }
                .buttonStyle(.plain)
                if !collapsed.contains(machine) {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8, alignment: .top), count: columns), spacing: spacing.gap(8)) {
                        ForEach(rows) { session in
                            let isSelected = selectedID == session.id && !expanded
                            let shape = RoundedRectangle(cornerRadius: 12)
                            Button { select(session) } label: {
                                SessionRow(
                                    session: session,
                                    prs: workspace.prs(for: session.id),
                                    preferences: workspace.preferences,
                                    list: true,
                                    wide: false,
                                    flowWidth: flowWidth,
                                    flowPaused: false
                                )
                                .background(shape.fill(isSelected ? Crab.orange.opacity(0.14) : Crab.panel))
                                .clipShape(shape)
                                .overlay { shape.strokeBorder(Crab.orange, lineWidth: isSelected ? 2 : 0) }
                                .opacity(session.active ? 1 : 0.58)
                            }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("Demo list \(session.id)")
                        }
                    }
                }
            }
        }
    }

    private func prBoardRows(width: CGFloat, fullScreen: Bool) -> some View {
        let visible = workspace.sessions.filter { workspace.preferences.showEnded || $0.active }
        let flowWidth: CGFloat = fullScreen && workspace.preferences.shows("flow", in: .boardRow)
            ? min(130, (width * 0.15).rounded()) : 0
        let wideRow = (flowWidth > 0 ? width - flowWidth - 10 : width) >= 820
        return LazyVStack(spacing: spacing.gap(8)) {
            ForEach(workspace.ordering.machines, id: \.self) { machine in
                let rows = visible.filter { $0.machine == machine }
                if !rows.isEmpty {
                    HStack(spacing: 8) {
                        Image(systemName: "desktopcomputer")
                        Text(machine).foregroundStyle(Crab.computer(machine))
                        Spacer()
                        Text("\(rows.count) \(rows.count == 1 ? "session" : "sessions")").boardFont(11)
                    }
                    .boardFont(13, weight: .medium)
                    .foregroundStyle(Crab.muted)
                    .padding(.vertical, 6)
                    .padding(.horizontal, 6)
                    ForEach(rows) { session in
                        let isSelected = selectedID == session.id && !expanded
                        let shape = RoundedRectangle(cornerRadius: 8)
                        Button { select(session) } label: {
                            SessionRow(
                                session: session,
                                prs: workspace.prs(for: session.id),
                                preferences: workspace.preferences,
                                list: false,
                                wide: wideRow,
                                flowWidth: flowWidth,
                                flowPaused: false,
                                showRepo: true
                            )
                            .background(shape.fill(isSelected ? Crab.orange.opacity(0.14) : Crab.panel.opacity(0.38)))
                            .clipShape(shape)
                            .overlay { shape.strokeBorder(isSelected ? Crab.orange : Color.white.opacity(0.06), lineWidth: isSelected ? 2 : 0.75) }
                            .opacity(session.active ? 1 : 0.58)
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("Demo pr \(session.id)")
                    }
                }
            }
        }
    }

    private func bandHeader(_ title: String, count: Int, accent: Color) -> some View {
        HStack {
            Text(title).boardFont(12, weight: .semibold).foregroundStyle(accent)
            Spacer()
            Text("\(count)").boardFont(11, weight: .medium).foregroundStyle(accent.opacity(0.85)).monospacedDigit()
        }
        .padding(.horizontal, 10)
        .padding(.vertical, spacing.gap(6))
        .background(accent.opacity(0.13), in: RoundedRectangle(cornerRadius: 5))
        .overlay(alignment: .leading) {
            RoundedRectangle(cornerRadius: 2).fill(accent).frame(width: 3)
        }
        .accessibilityAddTraits(.isHeader)
    }

    private func demoModeFooter(needsCount: Int, wide: Bool) -> some View {
        HStack(spacing: 3) {
            modePill(.list, title: "List", icon: "list.bullet", wide: wide)
            modePill(.prs, title: "PRs", icon: "rectangle.split.3x1", wide: wide)
            modePill(.topline, title: "Topline", icon: "sparkles", badge: needsCount, wide: wide)
        }
        .padding(4)
        .background(.ultraThinMaterial, in: Capsule())
        .overlay(Capsule().strokeBorder(Color.white.opacity(0.14)))
        .shadow(color: .black.opacity(0.35), radius: 10, y: 4)
    }

    private func modePill(_ target: Mode, title: String, icon: String, badge: Int = 0, wide: Bool) -> some View {
        let active = mode == target
        return Button {
            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                if active && wide && selected != nil { expanded.toggle() }
                else { mode = target }
            }
        } label: {
            HStack(spacing: 5) {
                Image(systemName: icon).font(.system(size: 12))
                Text(title).font(.system(size: 12, weight: active ? .semibold : .medium)).lineLimit(1)
                if badge > 0 && target == .topline {
                    Text("\(badge)")
                        .font(.system(size: 10, weight: .bold))
                        .monospacedDigit()
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(Crab.orange.opacity(0.24), in: Capsule())
                        .foregroundStyle(Crab.orange)
                }
            }
            .padding(.horizontal, 12)
            .frame(minHeight: 38)
            .background(active ? Crab.orange.opacity(0.18) : .clear, in: Capsule())
            .foregroundStyle(active ? Crab.orange : Crab.muted)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("Demo mode \(title)")
        .accessibilityAddTraits(active ? [.isButton, .isSelected] : .isButton)
    }

    private func detailPane(_ session: Session, wide: Bool) -> some View {
        let details = workspace.details[session.id] ?? [:]
        let modules = SessionModuleData(session: session, details: details)
        let prs = workspace.prs(for: session.id)
        let screen = workspace.screens[session.id] ?? ""
        let prompt = workspace.prompts[session.id]
        #if targetEnvironment(macCatalyst)
        let showPrompt = prompt != nil
        #else
        let showPrompt = prompt != nil && !composing
        #endif
        return VStack(spacing: 0) {
            HStack(spacing: 6) {
                if wide {
                    IconButton(icon: "xmark", label: "Close session", action: closeDetail)
                }
                IdentityChip(session: session)
                VStack(alignment: .leading, spacing: 2) {
                    Text(session.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(Crab.title).lineLimit(1)
                    Text("\(session.machine) · \(session.platform.capitalized) · \(session.active ? "Sample" : "Ended")")
                        .font(.system(size: 11)).foregroundStyle(session.active ? Crab.mint : Crab.muted).lineLimit(1)
                }
                Spacer(minLength: 4)
                Button("A−") { workspace.preferences.fontSize = max(9, workspace.preferences.fontSize - 1) }
                    .buttonStyle(.borderless).font(.caption.weight(.semibold)).accessibilityLabel("Smaller terminal text")
                Button("A+") { workspace.preferences.fontSize = min(24, workspace.preferences.fontSize + 1) }
                    .buttonStyle(.borderless).font(.caption.weight(.semibold)).accessibilityLabel("Larger terminal text")
                IconButton(icon: "arrow.down.to.line", label: pinned ? "Stop following output" : "Follow latest output", selected: pinned) {
                    pinned.toggle()
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            Divider()

            GeometryReader { area in
                let expandedH = min(modulesHeight, max(0, area.size.height - 44) * 0.42)
                let drawerH = workspace.preferences.widgets ? expandedH : 0
                VStack(spacing: 0) {
                    TerminalViewport(history: "", screen: screen, preferences: workspace.preferences, pinned: $pinned)
                        .id(session.id)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(Crab.well)
                    SessionModules(
                        session: session,
                        data: modules,
                        prefs: workspace.preferences,
                        prs: prs,
                        availableWidth: area.size.width,
                        revealed: workspace.preferences.widgets
                    )
                    .id(session.id)
                    .frame(height: expandedH)
                    .frame(height: drawerH, alignment: .bottom)
                    .clipped()
                    .allowsHitTesting(workspace.preferences.widgets)
                    .accessibilityHidden(!workspace.preferences.widgets)
                    .onPreferenceChange(ModuleContentHeight.self) { height in
                        guard height > 0, height != modulesHeight else { return }
                        modulesHeight = height
                    }
                    SessionSummaryBar(
                        session: session,
                        data: modules,
                        prefs: workspace.preferences,
                        expanded: workspace.preferences.widgets,
                        prs: prs
                    ) {
                        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) {
                            workspace.preferences.widgets.toggle()
                        }
                    }
                }
            }

            if showPrompt {
                PromptTransition(prompt: prompt, revision: 1, textSize: CGFloat(workspace.preferences.questionTextSize), disabled: false) { action, _ in
                    workspace.handlePromptAction(action, for: session.id)
                    pinned = true
                }
                .id(session.id)
                .frame(maxHeight: 280)
            }

            HStack(spacing: 8) {
                #if targetEnvironment(macCatalyst)
                MessageField(
                    placeholder: "Try a sample message",
                    accessibilityName: "demo-message",
                    text: $draft,
                    focused: $composing,
                    maxLines: 4,
                    onReturn: sendSample
                )
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background(Crab.panel, in: RoundedRectangle(cornerRadius: 8))
                .overlay(RoundedRectangle(cornerRadius: 8).stroke(Crab.line))
                .contentShape(RoundedRectangle(cornerRadius: 8))
                .onTapGesture { composing = true }
                .onKeyPress(.escape) { composing = false; return .handled }
                #else
                TextField("Try a sample message", text: $draft, axis: .vertical)
                    .lineLimit(1...4)
                    .textFieldStyle(.roundedBorder)
                    .focused($composing)
                    .accessibilityIdentifier("demo-message")
                #endif
                Button("Send", action: sendSample)
                    .buttonStyle(.borderedProminent)
                    .foregroundStyle(Crab.ink)
                    .disabled(!canSend)
            }
            .padding(10)
            .background(Crab.ink)
            .overlay(alignment: .top) { Crab.line.frame(height: 0.5) }
        }
        .background(Crab.ink)
    }

    private var demoViewPanel: some View {
        let rowSet: Preferences.Shown = mode == .list ? .listRow : .boardRow
        return VStack(spacing: 0) {
            PanelHeader(title: "View", scope: "Demo") { viewOpen = false }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    PanelSection(title: "Row items") {
                        FlowLayout(spacing: 8) {
                            ForEach([("recap", "Recap"), ("flow", "Flow scenes"), ("context", "Context"), ("git", "Git")], id: \.0) { key, label in
                                ToggleChip(label: label, on: workspace.preferences.shows(key, in: rowSet)) {
                                    workspace.preferences.toggle(key, in: .listRow)
                                    workspace.preferences.toggle(key, in: .boardRow)
                                    if key == "context" { workspace.preferences.toggle(key, in: .sessionStats) }
                                    workspace.updateOrder()
                                }
                            }
                            ToggleChip(label: "Ended sessions", on: workspace.preferences.showEnded) {
                                workspace.preferences.showEnded.toggle()
                                workspace.updateOrder()
                            }
                        }
                    }
                    PanelSection(title: "Row spacing") {
                        Picker("Spacing", selection: $workspace.preferences.density) {
                            Text("Compact").tag("compact")
                            Text("Comfortable").tag("comfortable")
                            Text("Relaxed").tag("relaxed")
                        }
                        .pickerStyle(.segmented)
                    }
                    QuestionTextSizePicker(size: $workspace.preferences.questionTextSize)
                    PanelNote("Changes here apply only to this offline demo and do not alter your saved preferences.")
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 20)
            }
        }
        .background(Crab.panel)
        .foregroundStyle(Crab.text)
    }
}
