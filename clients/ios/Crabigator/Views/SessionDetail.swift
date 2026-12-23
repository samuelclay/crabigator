import SwiftUI

enum SessionDetailLayout {
    /// Trailing clearance around the closed iPhone Duo's top-right front camera
    /// even when the status bar is hidden.
    static let closedDuoCameraGutter: CGFloat = 84

    /// On the closed iPhone Duo outer screen, expand the session view across the
    /// 84pt trailing system gutter so the terminal, drawers, prompts, and composer
    /// get the full 466pt width while top-right header controls still clear the camera.
    static func fullWidthTrailingGutter(
        safeTrailing: CGFloat,
        hasSystemVerticalTrailingRail: Bool,
        wide: Bool,
        tabletop: Bool
    ) -> CGFloat {
        guard !wide, !tabletop, hasSystemVerticalTrailingRail else { return 0 }
        return max(safeTrailing, closedDuoCameraGutter)
    }

    static func hidesStatusBar(
        hasSystemVerticalTrailingRail: Bool,
        wide: Bool,
        showingSession: Bool,
        conductor: Bool
    ) -> Bool {
        !wide && hasSystemVerticalTrailingRail && showingSession && !conductor
    }
}

struct SessionDetail: View {
    @ObservedObject var model: SessionModel
    @ObservedObject var stream: SessionStream
    var wide: Bool, active: Bool
    var close: () -> Void
    var headerInset: CGFloat = 0
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.self) private var environmentValues
    @State private var pinned = true
    @State private var style = false
    @State private var drag: CGFloat = 0
    @State private var loadingSlowly = false
    @State private var safeTrailingInset: CGFloat = 0
    var prs: [PullRequest] {
        if let live = stream.details["prs"] { return live.array("prs").filter { !$0.bool("dismissed") }.map(PullRequest.init) }
        return model.prs.filter { $0.sessions.contains { $0.id == stream.selected?.id } }
    }
    @State private var modulesHeight: CGFloat = 140
    var showsWidgets: Bool { model.preferences.widgets }
    private var hasSystemVerticalTrailingRail: Bool {
        #if targetEnvironment(macCatalyst)
        return false
        #else
        if #available(iOS 27.1, *) {
            return environmentValues.toolbarVerticalEdge == .trailing
        }
        return false
        #endif
    }
    var body: some View {
        let expandTrailing: Bool = {
            #if targetEnvironment(macCatalyst)
            return false
            #else
            return SessionDetailLayout.fullWidthTrailingGutter(
                safeTrailing: safeTrailingInset,
                hasSystemVerticalTrailingRail: hasSystemVerticalTrailingRail,
                wide: wide,
                tabletop: false
            ) > 0
            #endif
        }()
        ZStack {
            GeometryReader { safe in
                Color.clear
                    .onAppear { safeTrailingInset = safe.safeAreaInsets.trailing }
                    .onChange(of: safe.safeAreaInsets.trailing) { _, next in safeTrailingInset = next }
            }
            .ignoresSafeArea(.keyboard)
            .allowsHitTesting(false)

            GeometryReader { geometry in
                if let session = stream.selected {
                    let modules = SessionModuleData(session: session, details: stream.details)
                    let tabletop = hasHorizontalFold(in: geometry)
                    #if targetEnvironment(macCatalyst)
                    let trailingGutter: CGFloat = 0
                    #else
                    let trailingGutter = SessionDetailLayout.fullWidthTrailingGutter(
                        safeTrailing: safeTrailingInset > 0 ? safeTrailingInset : geometry.safeAreaInsets.trailing,
                        hasSystemVerticalTrailingRail: hasSystemVerticalTrailingRail,
                        wide: wide,
                        tabletop: tabletop
                    )
                    #endif
                    VStack(spacing: 0) {
                        if !tabletop {
                            header(session)
                                .padding(model.preferences.sidebarRight ? .leading : .trailing, headerInset)
                                .padding(.trailing, trailingGutter)
                        }
                        Divider()
                        if let error = stream.error {
                            HStack { Text(error).font(.caption).foregroundStyle(Crab.red); Spacer(); IconButton(icon: "xmark", label: "Dismiss session error") { stream.error = nil } }
                                .padding(.leading, 12)
                                .padding(.trailing, trailingGutter)
                        }
                        GeometryReader { area in
                            VStack(spacing: 0) {
                                ZStack {
                                    if stream.history.isEmpty && stream.screen.isEmpty {
                                        if stream.screenLoaded && stream.historyLoaded {
                                            Text("No terminal output").font(.system(size: 13)).foregroundStyle(Crab.muted)
                                        } else if !session.active {
                                            Text("Terminal unavailable for this ended session").font(.system(size: 13)).foregroundStyle(Crab.muted)
                                        } else if stream.desktopStatusKnown && !stream.connected {
                                            Text("Desktop disconnected. Terminal output will resume when it reconnects.")
                                                .font(.system(size: 13)).foregroundStyle(Crab.muted)
                                                .multilineTextAlignment(.center).padding()
                                                .accessibilityIdentifier("session-disconnected")
                                        } else {
                                            VStack(spacing: 12) {
                                                ProgressView().tint(Crab.orange).accessibilityIdentifier("session-loading")
                                                if loadingSlowly {
                                                    Text("Waiting for terminal output…").font(.system(size: 13)).foregroundStyle(Crab.muted)
                                                    Button("Reconnect") { stream.stop(); stream.start() }.buttonStyle(.bordered)
                                                }
                                            }
                                        }
                                    } else {
                                        #if targetEnvironment(macCatalyst)
                                        let swipeHandler: ((CGFloat, CGFloat, Bool) -> Void)? = nil
                                        #else
                                        let swipeHandler: ((CGFloat, CGFloat, Bool) -> Void)? = wide ? { distance, velocity, ended in
                                            drag = distance
                                            if ended {
                                                let dismiss = velocity > 600 || (distance > geometry.size.width / 3 && velocity > -600)
                                                withAnimation(.easeOut(duration: 0.28)) { drag = dismiss ? geometry.size.width : 0 }
                                                if dismiss { DispatchQueue.main.asyncAfter(deadline: .now() + 0.28) { if model.selectionID == session.id { close() } } }
                                            }
                                        } : nil
                                        #endif
                                        TerminalViewport(
                                            history: stream.history,
                                            screen: stream.screen,
                                            preferences: model.preferences,
                                            pinned: $pinned,
                                            ignoreTrailingSafeArea: trailingGutter > 0 || headerInset > 0,
                                            topTrailingInset: 0,
                                            swipe: swipeHandler
                                        ).id(session.id)
                                    }
                                }.frame(height: terminalHeight(area.size.height)).frame(maxWidth: .infinity).background(Color(uiColor: TerminalText.rgb(0x0B0F14)))
                                if model.preferences.terminalHeight > 0 { Spacer(minLength: 0) }
                                SessionModules(session: session, data: modules, prefs: model.preferences, prs: prs,
                                               availableWidth: area.size.width, revealed: showsWidgets)
                                    .id(session.id).frame(height: expandedDrawerHeight(area.size.height))
                                    .frame(height: drawerHeight(area.size.height), alignment: .bottom)
                                    .clipped().allowsHitTesting(showsWidgets).accessibilityHidden(!showsWidgets)
                                    .onPreferenceChange(ModuleContentHeight.self) { height in
                                        guard height != modulesHeight else { return }
                                        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.25)) { modulesHeight = height }
                                    }
                                SessionSummaryBar(session: session, data: modules, prefs: model.preferences, expanded: showsWidgets, prs: prs) {
                                    withAnimation(reduceMotion ? nil : showsWidgets
                                        ? .easeInOut(duration: 0.24)
                                        : .spring(response: 0.44, dampingFraction: 0.86)) { model.preferences.widgets.toggle() }
                                }

                            }
                        }
                        if tabletop { header(session) }
                        PromptTransition(prompt: stream.prompt, revision: stream.revision, textSize: CGFloat(model.preferences.questionTextSize), disabled: stream.sending || !stream.connected || stream.revision == nil) { action, revision in stream.send(action, guarded: true, expectedRevision: revision) }.id(session.id)
                        SessionComposer(stream: stream, model: model, sessionID: session.id, active: active).id(session.id)
                    }.background(Crab.ink).offset(x: drag).clipped()
                        .task(id: session.id) { pinned = true; drag = 0; loadingSlowly = false; try? await Task.sleep(for: .seconds(8)); if !Task.isCancelled { loadingSlowly = true } }
                }
            }
            .ignoresSafeArea(.container, edges: expandTrailing ? .trailing : [])
        }
        .background(Crab.ink)
        .statusBarHidden(expandTrailing)
    }
    private func hasHorizontalFold(in geometry: GeometryProxy) -> Bool {
        if #available(iOS 27.1, *) {
            return geometry.reservedRegions(kind: .division).contains { $0.frame.width > $0.frame.height }
        }
        return false
    }
    private func header(_ session: Session) -> some View {
        HStack(spacing: 2) {
            IconButton(icon: wide ? "xmark" : "chevron.left", label: wide ? "Close session" : "Back to list", action: close)
                .keyboardShortcut("[", modifiers: .command)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 4) {
                    SessionHeadline(session: session, text: session.title).font(.system(size: 15, weight: .medium)).foregroundStyle(Crab.title).lineLimit(2).accessibilityIdentifier("Selected session \(session.id)")
                    SessionInfoButton(id: session.shortID).id(session.id)
                }
                HStack(spacing: 4) {
                    let project = BoardProjects.displayLabel(session.projectKey)
                    if !project.isEmpty {
                        Text(session.projectLabel(project)).foregroundStyle(Crab.yellow).truncationMode(.middle)
                        Text("·").foregroundStyle(Crab.dim)
                    }
                    if stream.connected || !session.active || stream.desktopStatusKnown {
                        Text(session.machine).truncationMode(.middle)
                        Text("·")
                    }
                    Text(stream.connected ? "Live" : !session.active ? "Ended" : stream.desktopStatusKnown ? "Disconnected" : "Connecting…")
                        .layoutPriority(1)
                }.font(.system(size: 11)).foregroundStyle(stream.connected ? Crab.mint : Crab.muted).lineLimit(1)
            }.frame(maxWidth: .infinity, alignment: .leading)
            IconButton(icon: "arrow.down.to.line", label: pinned ? "Stop following output" : "Follow latest output", selected: pinned) { pinned.toggle() }
            IconButton(icon: "slider.horizontal.3", label: "Session settings", selected: style) { style = true }
                .accessibilityIdentifier("Session view")
                .popover(isPresented: $style, attachmentAnchor: .rect(.bounds), arrowEdge: .top) {
                    SessionViewPanel(model: model, sessionID: session.id).panelPresentation()
                }
        }.padding(.leading, 4).padding(.trailing, 8).padding(.vertical, 8)
            #if DEBUG
            .task { if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_OPEN"] == "session-view" { try? await Task.sleep(for: .seconds(1)); style = true } }
            #endif
    }
    func expandedDrawerHeight(_ available: CGFloat) -> CGFloat {
        min(modulesHeight, max(0, available - 44) * 0.45)
    }
    func drawerHeight(_ available: CGFloat) -> CGFloat {
        showsWidgets ? expandedDrawerHeight(available) : 0
    }
    func terminalHeight(_ available: CGFloat) -> CGFloat {
        let maxHeight = max(0, available - 44 - drawerHeight(available))
        return model.preferences.terminalHeight == 0 ? maxHeight : min(CGFloat(model.preferences.terminalHeight), maxHeight)
    }
}

private struct SessionInfoButton: View {
    let id: String
    @State private var showingInfo = false

    var body: some View {
        Button {
            showingInfo.toggle()
        } label: {
            Image(systemName: "info.circle")
                .font(.system(size: 14))
                .foregroundStyle(Crab.muted)
                .frame(width: 24, height: 24)
                .contentShape(Rectangle().inset(by: -4))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Session info")
        .help("Session info")
        .popover(isPresented: $showingInfo) {
            Button {
                UIPasteboard.general.string = id
                showingInfo = false
            } label: {
                HStack(spacing: 8) {
                    Text("Session ID").foregroundStyle(Crab.muted)
                    Text(verbatim: id).monospaced()
                    Image(systemName: "doc.on.doc")
                }
                .font(.callout)
                .foregroundStyle(Crab.cyan)
                .padding(12)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Copy session ID \(id)")
            .help("Copy session ID")
            .presentationCompactAdaptation(.popover)
        }
    }
}
