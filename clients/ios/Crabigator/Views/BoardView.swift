import SwiftUI
import UIKit

enum BoardRightRailMode: Equatable {
    case none
    /// Uses iOS 27's dedicated vertical toolbar gutter on the closed iPhone Duo
    /// outer screen (`toolbarVerticalEdge == .trailing`, ~84pt trailing safe area
    /// with the system clock/status ring at the top). The rail sits inside that
    /// gutter below the status ring so sessions keep their full safe-area width.
    case systemTrailing(gutterWidth: CGFloat, topClearance: CGFloat)
    /// Docks a compact 56pt floating rail inside the safe area on landscape phones
    /// that do not have a dedicated system vertical toolbar gutter.
    case inlineTrailing

    var isActive: Bool {
        if case .none = self { return false }
        return true
    }

    var usesSystemGutter: Bool {
        if case .systemTrailing = self { return true }
        return false
    }

    var railWidth: CGFloat {
        switch self {
        case .none: return 0
        case .systemTrailing(let gutterWidth, _): return gutterWidth
        case .inlineTrailing: return BoardRightRail.inlineWidth
        }
    }

    var topClearance: CGFloat {
        switch self {
        case .systemTrailing(_, let clearance): return clearance
        case .none, .inlineTrailing: return 0
        }
    }
}

enum BoardLayout {
    /// Clears the closed iPhone Duo's top-right camera, clock, and status ring
    /// (which extend to ~151pt from the top of the 84pt trailing gutter).
    static let systemTrailingTopClearance: CGFloat = 160

    static func rightRailMode(
        safeSize: CGSize,
        safeTrailing: CGFloat,
        hasSystemVerticalTrailingRail: Bool,
        wide: Bool,
        tabletop: Bool
    ) -> BoardRightRailMode {
        guard !wide, !tabletop, safeSize.width > 0, safeSize.height > 0 else { return .none }
        if hasSystemVerticalTrailingRail && safeTrailing >= 60 {
            return .systemTrailing(gutterWidth: safeTrailing, topClearance: systemTrailingTopClearance)
        }
        if safeSize.width > safeSize.height && safeSize.width >= 430 {
            return .inlineTrailing
        }
        let totalWidth = safeSize.width + safeTrailing
        if !hasSystemVerticalTrailingRail && safeTrailing < 60 && totalWidth >= 430 && (totalWidth / safeSize.height) >= 0.65 {
            return .inlineTrailing
        }
        return .none
    }
}

/// Suppresses the underlying card `Button` tap whenever a horizontal swipe gesture
/// starts on a Topline row, even if the user reverses the drag back to 0 to cancel.
struct ToplineSwipeTapSuppression {
    static let cooldown: TimeInterval = 0.25
    private(set) var swiping = false
    private(set) var suppressUntil: TimeInterval = 0

    mutating func beginSwipe() {
        swiping = true
    }

    mutating func endSwipe(at now: TimeInterval) {
        guard swiping else { return }
        swiping = false
        suppressUntil = max(suppressUntil, now + Self.cooldown)
    }

    /// Returns `true` when the tap should open the session, `false` when it
    /// belongs to an active or just-ended horizontal swipe.
    mutating func allowTap(at now: TimeInterval) -> Bool {
        if swiping { return false }
        if now < suppressUntil {
            suppressUntil = 0
            return false
        }
        return true
    }
}

struct BoardView: View {
    @ObservedObject var model: SessionModel
    @Binding var listMode: Bool
    @Binding var expanded: Bool
    var wide: Bool
    @Binding var searching: Bool
    var headerInset: CGFloat = 0
    var select: (Session, [Session]) -> Void
    @State private var query = ""
    @State private var viewPanel = false
    @State private var visitedList = false
    @State private var visitedBoard = false
    @State private var visitedTopline = false
    @State private var listWidth: CGFloat = 0
    @State private var boardWidth: CGFloat = 0
    @State private var toplineWidth: CGFloat = 0
    @State private var unclippedSize: CGSize = .zero
    @State private var safeTrailingInset: CGFloat = 0
    @FocusState private var searchFocused: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.self) private var environmentValues
    @State private var collapsed: Set<String> = []
    @State private var openSwipeID: String?
    var spacing: BoardSpacing { BoardSpacing(density: model.preferences.density) }
    var spacingAnimation: Animation? { reduceMotion ? nil : .easeInOut(duration: 0.3) }
    var toplineMode: Bool { model.navigation.topline }
    var floatingToolbar: Bool { wide && expanded }
    /// Full-screen board: always on phones, and on tablets while expanded (hidden in the sidebar).
    var fullScreen: Bool { !wide || expanded }
    /// The tablet's Expand and Return button, shown while a session is selected.
    var canExpand: Bool { wide && model.selectionID != nil }
    var toolbarWidth: CGFloat { canExpand ? 284 : 236 }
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
        let initialRailMode: BoardRightRailMode = {
            #if targetEnvironment(macCatalyst)
            return .none
            #else
            return BoardLayout.rightRailMode(
                safeSize: unclippedSize,
                safeTrailing: safeTrailingInset,
                hasSystemVerticalTrailingRail: hasSystemVerticalTrailingRail,
                wide: wide,
                tabletop: false
            )
            #endif
        }()
        ZStack {
            // Measure the unclipped safe-area size and trailing gutter without
            // keyboard insets so opening search does not shift layout modes and
            // so the closed iPhone Duo's 84pt trailing rail can host controls
            // with full hit-testing.
            GeometryReader { safe in
                Color.clear
                    .onAppear {
                        unclippedSize = safe.size
                        safeTrailingInset = safe.safeAreaInsets.trailing
                    }
                    .onChange(of: safe.size) { _, next in unclippedSize = next }
                    .onChange(of: safe.safeAreaInsets.trailing) { _, next in safeTrailingInset = next }
            }
            .ignoresSafeArea(.keyboard)
            .allowsHitTesting(false)

            GeometryReader { geometry in
            let controlWidth = controlRegionWidth(in: geometry)
            let tabletop = hasHorizontalFold(in: geometry)
            let safeSize = unclippedSize.width > 0 ? unclippedSize : geometry.size
            let trailingGutter = safeTrailingInset > 0 ? safeTrailingInset : geometry.safeAreaInsets.trailing
            #if targetEnvironment(macCatalyst)
            let railMode: BoardRightRailMode = .none
            let sharedRow = false
            #else
            let railMode = BoardLayout.rightRailMode(
                safeSize: safeSize,
                safeTrailing: trailingGutter,
                hasSystemVerticalTrailingRail: hasSystemVerticalTrailingRail,
                wide: wide,
                tabletop: tabletop
            )
            let sharedRow = floatingToolbar && !tabletop && controlWidth == geometry.size.width
            #endif
            let rightRail = railMode.isActive
            let idQuery = query.trimmingCharacters(in: .whitespacesAndNewlines)
            let idMatches = idQuery.count == 8 ? model.sessions.filter { $0.shortID.caseInsensitiveCompare(idQuery) == .orderedSame } : []
            let paneWidth = rightRail ? max(0, geometry.size.width - railMode.railWidth) : controlWidth
            let bottomInset: CGFloat = rightRail ? 20 : (tabletop ? 148 : 88)
            HStack(spacing: 0) {
                VStack(spacing: 0) {
                    #if !targetEnvironment(macCatalyst)
                    if !rightRail {
                        Color.clear.frame(height: tabletop || sharedRow ? 0 : 60).animation(reduceMotion ? nil : .easeInOut(duration: 0.36), value: floatingToolbar)
                    }
                    #endif
                    if searching && (!sharedRow || rightRail) {
                        searchField(width: paneWidth)
                            .padding(.top, rightRail ? 6 : 0)
                    }
                    if !rightRail {
                        BoardFilterBar(model: model, list: !toplineMode && listMode, topline: toplineMode, wide: wide, open: $viewPanel, chipsWidth: sharedRow ? max(80, (controlWidth - toolbarWidth) / 2 - 20) : nil)
                            .padding(.top, tabletop ? 8 : 0).frame(height: sharedRow ? 60 : nil).frame(width: controlWidth).frame(maxWidth: .infinity, alignment: .trailing)
                    }
                    if searching && sharedRow && !rightRail { searchField(width: controlWidth) }
                    if !idMatches.isEmpty {
                        ScrollView {
                            LazyVStack(spacing: 8) {
                                ForEach(idMatches) { session in
                                    sessionButton(session, list: true, full: false, order: idMatches, showRepo: true)
                                }
                            }.padding(12).padding(.bottom, bottomInset)
                        }
                        .environment(\.boardTextSize, CGFloat(model.preferences.boardTextSize))
                        .environment(\.boardSpacing, spacing)
                    } else if model.sessions.isEmpty && model.prs.isEmpty {
                        Spacer()
                        switch model.rosterStatus {
                        case .loading: ProgressView().tint(Crab.orange).accessibilityLabel("Loading sessions")
                        case .failed: Button("Retry") { Task { await model.refresh() } }.buttonStyle(.bordered)
                        case .ready:
                            ScrollView {
                                EmptySessionsView(model: model)
                                    .padding(20)
                                    .padding(.bottom, bottomInset)
                                    .frame(maxWidth: .infinity)
                            }
                        }
                        Spacer()
                    } else {
                        GeometryReader { geometry in
                            let showList = !toplineMode && listMode
                            let showBoard = !toplineMode && !listMode
                            let showTopline = toplineMode
                            let width = geometry.size.width
                            ZStack {
                                if showList || visitedList {
                                    boardContent(list: true, width: showList ? width : (listWidth > 0 ? listWidth : width), bottomInset: bottomInset)
                                        .opacity(showList ? 1 : 0)
                                        .allowsHitTesting(showList)
                                        .accessibilityHidden(!showList)
                                }
                                if showBoard || visitedBoard {
                                    boardContent(list: false, width: showBoard ? width : (boardWidth > 0 ? boardWidth : width), bottomInset: bottomInset)
                                        .opacity(showBoard ? 1 : 0)
                                        .allowsHitTesting(showBoard)
                                        .accessibilityHidden(!showBoard)
                                }
                                if showTopline || visitedTopline {
                                    toplineContent(width: showTopline ? width : (toplineWidth > 0 ? toplineWidth : width), bottomInset: bottomInset)
                                        .opacity(showTopline ? 1 : 0)
                                        .allowsHitTesting(showTopline)
                                        .accessibilityHidden(!showTopline)
                                }
                            }
                            .onAppear { recordTabWidth(width, list: showList, board: showBoard, topline: showTopline) }
                            .onChange(of: showList) { _, active in if active { recordTabWidth(width, list: true, board: false, topline: false) } }
                            .onChange(of: showBoard) { _, active in if active { recordTabWidth(width, list: false, board: true, topline: false) } }
                            .onChange(of: showTopline) { _, active in if active { recordTabWidth(width, list: false, board: false, topline: true) } }
                            .onChange(of: width) { _, next in recordTabWidth(next, list: showList, board: showBoard, topline: showTopline) }
                        }
                        .padding(.top, rightRail && !searching ? 4 : 0)
                        .environment(\.boardTextSize, CGFloat(model.preferences.boardTextSize)).environment(\.boardSpacing, spacing)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                if rightRail {
                    BoardRightRail(
                        model: model,
                        list: !toplineMode && listMode,
                        topline: toplineMode,
                        mode: railMode,
                        viewOpen: $viewPanel,
                        searching: $searching
                    )
                    .ignoresSafeArea(.keyboard)
                }
            }
            .background(Crab.ink)
                .onChange(of: searching) { _, showing in
                    if !showing { query = ""; searchFocused = false }
                }
                #if DEBUG
                .task { if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_OPEN"] == "view" { try? await Task.sleep(for: .seconds(1)); viewPanel = true } }
                #endif
                #if !targetEnvironment(macCatalyst)
                .overlay(alignment: tabletop ? .bottom : .top) {
                    if !rightRail {
                        header(mark: controlWidth - headerInset >= 264 || !canExpand)
                            .padding(model.preferences.sidebarRight ? .trailing : .leading, headerInset)
                            .frame(maxWidth: floatingToolbar ? toolbarWidth : .infinity)
                            .contentShape(Rectangle()).simultaneousGesture(TapGesture().onEnded {})
                            .background { if floatingToolbar { Capsule().fill(.ultraThinMaterial).overlay(Capsule().strokeBorder(Color.white.opacity(0.12))).shadow(color: .black.opacity(0.25), radius: 8, y: 3) } }
                            .animation(reduceMotion ? nil : .easeInOut(duration: 0.36), value: floatingToolbar)
                            .frame(width: controlWidth)
                            .frame(maxWidth: .infinity, alignment: .trailing)
                            .frame(height: 60)
                            .background { if tabletop && !floatingToolbar { Crab.ink } }
                            .padding(.bottom, tabletop ? 76 : 0)
                    }
                }
                #endif
                .overlay(alignment: rightRail ? .bottomLeading : .bottom) {
                    VStack(spacing: 8) {
                        if toplineMode, let undo = model.toplineUndo {
                            ToplineUndoToast(undo: undo) {
                                withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) {
                                    model.undoToplineAction()
                                }
                            }
                            .padding(.horizontal, 14)
                            .transition(.move(edge: .bottom).combined(with: .opacity))
                        }
                        if !rightRail {
                            footer
                        }
                    }
                    .frame(width: rightRail ? paneWidth : controlWidth)
                    .frame(maxWidth: .infinity, alignment: rightRail ? .leading : .trailing)
                    .padding(.bottom, 16)
                    .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: model.toplineUndo)
                }
            }
            .ignoresSafeArea(.container, edges: initialRailMode.usesSystemGutter ? .trailing : [])
        }
        .background(Crab.ink)
    }
    private func hasHorizontalFold(in geometry: GeometryProxy) -> Bool {
        if #available(iOS 27.1, *) {
            return geometry.reservedRegions(kind: .division).contains { $0.frame.width > $0.frame.height }
        }
        return false
    }
    private func controlRegionWidth(in geometry: GeometryProxy) -> CGFloat {
        // A resized sidebar can cross the crease by just a few points.
        guard fullScreen else { return geometry.size.width }
        if #available(iOS 27.1, *), let fold = geometry.reservedRegions(kind: .division).first(where: { $0.frame.height > $0.frame.width }),
           fold.frame.minX > 0, fold.frame.maxX < geometry.size.width {
            return geometry.size.width - fold.frame.maxX - fold.margins.trailing
        }
        return geometry.size.width
    }
    private func recordTabWidth(_ width: CGFloat, list: Bool, board: Bool, topline: Bool) {
        if list { visitedList = true; listWidth = width }
        if board { visitedBoard = true; boardWidth = width }
        if topline { visitedTopline = true; toplineWidth = width }
    }
    private func searchField(width: CGFloat) -> some View {
        HStack(spacing: 6) {
            TextField("Search by session ID or text", text: $query)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .textFieldStyle(.roundedBorder)
                .focused($searchFocused)
                .onAppear { searchFocused = true }
                .onKeyPress(.escape) {
                    query = ""; searching = false; searchFocused = false
                    return .handled
                }
                .accessibilityIdentifier("Search sessions")
            if !query.isEmpty {
                Button { query = "" } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(Crab.muted)
                }.buttonStyle(.plain).accessibilityLabel("Clear search").help("Clear search")
            }
        }
        .padding(.horizontal, 12).padding(.bottom, 8).frame(width: width).frame(maxWidth: .infinity, alignment: .trailing)
    }
    func header(mark: Bool) -> some View {
        HStack(spacing: 4) {
            if mark { Image("Crabigator").resizable().scaledToFit().frame(width: 28, height: 28).padding(8).accessibilityLabel("Crabigator") }
            Spacer(minLength: 0)
            BoardToolbarActions(model: model, expanded: $expanded, searching: $searching, canExpand: canExpand)
        }.padding(.horizontal, 8).padding(.vertical, floatingToolbar ? 2 : 6)
    }
    var footer: some View { BrowserModeControl(model: model, wide: wide) }
    func sections(_ list: Bool, includeAge: Bool = true, includeProject: Bool = true, now: Int = Int(Date().timeIntervalSince1970)) -> [RosterSection] {
        var preferences = model.preferences
        if !includeAge { preferences.boardAgeHours = 0 }
        return (list ? model.ordering.list : model.ordering.board).compactMap { section in
            var copy = section
            copy.sessions = section.sessions.filter { session in
                let prs = model.ordering.prsBySession[session.id] ?? []
                let boardPrs = prs.filter { $0.visibleOnBoard(for: session.id) }
                return preferences.includesSession(session, prs: boardPrs, now: now, includeProject: includeProject, matchPrProjects: !list)
                    && (session.matches(query) || (!list && boardPrs.contains { $0.matches(query) }))
            }
            return copy.sessions.isEmpty ? nil : copy
        }
    }
    func boardContent(list: Bool, width: CGFloat, bottomInset: CGFloat) -> some View {
        let byPR = !list && model.preferences.boardGrouping == "prs"
        let now = Int(Date().timeIntervalSince1970)
        let projectOptions = model.filterProjects(list: list, now: now)
        let filtered = sections(list, includeAge: !byPR, includeProject: !byPR, now: now)
        let sections = byPR
            ? groupBoardByPullRequest(filtered, prsBySession: model.ordering.prsBySession, now: now,
                                      groupByProject: model.preferences.grouping == "project",
                                      includesActivity: { model.preferences.includesActivity($0, now: now) },
                                      includesProject: model.preferences.includesProject) : filtered
        var seen = Set<String>()
        let order = sections.flatMap { $0.pullRequests.flatMap(\.sessions) + $0.sessions }.filter { seen.insert($0.id).inserted }
        let fit = max(1, Int(width / 320)), maximum = max(1, Int(width / 280))
        let columns = model.preferences.columns == 0 ? fit : min(maximum, model.preferences.columns)
        let cardWidth = (width - 24 - CGFloat(max(0, columns - 1)) * 8) / CGFloat(columns)
        let flowWidth: CGFloat = fullScreen && model.preferences.shows("flow", in: list ? .listRow : .boardRow)
            ? ((list ? cardWidth : width) * 0.15).rounded() : 0
        let paused = toplineMode || (list != listMode) || model.navigation.conductor || (!wide && model.selectionID != nil)
        let wideRow = !list && (flowWidth > 0 ? width - flowWidth - 10 : width) >= 840
        return ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: spacing.gap(8), pinnedViews: [.sectionHeaders]) {
                    ForEach(model.preferences.groupByComputer ? model.ordering.machines : [""], id: \.self) { machine in
                        let groups = sections.filter { $0.machine == machine }, rows = order.filter { !model.preferences.groupByComputer || $0.machine == machine }
                        if !rows.isEmpty {
                            Section {
                                if !model.preferences.groupByComputer || !collapsed.contains(machine) {
                                    ForEach(groups) { group in
                                        if let age = group.age, groups.first(where: { $0.age == age })?.id == group.id {
                                            Text(age.label).boardFont(12, weight: .medium).foregroundStyle(Crab.color(age.palette)).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 10).padding(.vertical, spacing.gap(6)).background(Crab.color(age.palette).opacity(0.13), in: RoundedRectangle(cornerRadius: 4))
                                        }
                                        let project = BoardProjects.displayLabel(group.project, options: projectOptions)
                                        let heading = project.isEmpty ? nil : Session.sharedProjectLabel(project, sessions: group.sessions + group.pullRequests.flatMap(\.sessions))
                                        if !project.isEmpty { Text(heading ?? project).boardFont(12).foregroundStyle(Crab.yellow).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 8).padding(.top, spacing.gap(4)) }
                                        if list {
                                            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8, alignment: .top), count: columns), spacing: spacing.gap(8)) {
                                                ForEach(group.rows(group.sessions)) { row in sessionButton(row.value, list: true, full: false, flowWidth: flowWidth, flowPaused: paused, order: order, showRepo: heading == nil, projectOptions: projectOptions) }
                                            }
                                        } else {
                                            ForEach(group.rows(group.pullRequests)) { row in
                                                let block = row.value
                                                let repo = BoardProjects.displayLabel(block.pr.repo, options: projectOptions)
                                                let prHeading = heading == nil ? Session.sharedProjectLabel(repo, sessions: block.sessions) : ""
                                                VStack(alignment: .leading, spacing: spacing.gap(4)) {
                                                    Group {
                                                        if let url = URL(string: block.pr.url), url.scheme == "https" {
                                                            Link(destination: url) { PRRow(pr: block.pr, wide: wideRow, repoLabel: prHeading ?? "") }.buttonStyle(.plain)
                                                        } else { PRRow(pr: block.pr, wide: wideRow, repoLabel: prHeading ?? "") }
                                                    }
                                                    .padding(.horizontal, 8)
                                                    // Match the session title's inset past its 38-point identity chip and 10-point gap.
                                                    .padding(.leading, wideRow ? 0 : 48)
                                                    .padding(.trailing, wideRow && flowWidth > 0 ? flowWidth + 10 : 0)
                                                    ForEach(block.sessions) { session in sessionButton(session, list: false, full: wideRow, flowWidth: flowWidth, flowPaused: paused, order: order, prs: [], showRepo: prHeading == nil, projectOptions: projectOptions) }
                                                }
                                            }
                                            ForEach(group.rows(group.sessions)) { row in sessionButton(row.value, list: false, full: wideRow, flowWidth: flowWidth, flowPaused: paused, order: order, showRepo: heading == nil, projectOptions: projectOptions) }
                                        }
                                    }
                                }
                            } header: {
                                if model.preferences.groupByComputer {
                                    Button {
                                        withAnimation(.easeInOut(duration: 0.3)) { if !collapsed.insert(machine).inserted { collapsed.remove(machine) }; proxy.scrollTo(machine, anchor: .top) }
                                    } label: {
                                        HStack(spacing: 8) { Image(systemName: "desktopcomputer"); Text(machine).foregroundStyle(Crab.computer(machine)).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading); Spacer(); Text("\(rows.count) \(rows.count == 1 ? "session" : "sessions")").boardFont(11); Image(systemName: collapsed.contains(machine) ? "chevron.right" : "chevron.down").boardFont(11) }
                                            .boardFont(13, weight: .medium).foregroundStyle(Crab.muted).padding(.vertical, spacing.gap(13)).frame(minHeight: 44).padding(.horizontal, 8).background(Crab.ink)
                                    }.buttonStyle(.plain).id(machine).accessibilityIdentifier("Machine \(machine)")
                                }
                            }
                        }
                    }
                    if !list {
                        let watched = model.ordering.watched.filter { $0.isOpenForBoard && $0.matches(query) && model.preferences.includesProject($0.projectKey) && model.preferences.includesActivity(max($0.updatedAt, $0.closedAt, $0.mentionedAt), now: Int(Date().timeIntervalSince1970)) }
                        if !watched.isEmpty {
                            Section {
                                if !collapsed.contains("\u{0}watched") { ForEach(watched) { pr in
                                    Group {
                                        if let url = URL(string: pr.url), url.scheme == "https" { Link(destination: url) { PRRow(pr: pr, wide: wideRow) }.buttonStyle(.plain) }
                                        else { PRRow(pr: pr, wide: wideRow) }
                                    }
                                    .padding(.trailing, wideRow && flowWidth > 0 ? flowWidth + 10 : 0)
                                } }
                            } header: {
                                Button {
                                    withAnimation { if !collapsed.insert("\u{0}watched").inserted { collapsed.remove("\u{0}watched") }; proxy.scrollTo("watched", anchor: .top) }
                                } label: {
                                    HStack { Text("Tracked PRs"); Spacer(); Text("\(watched.count) pull requests"); Image(systemName: collapsed.contains("\u{0}watched") ? "chevron.right" : "chevron.down") }.boardFont(12).foregroundStyle(Crab.muted).padding(10).background(Crab.ink)
                                }.buttonStyle(.plain).id("watched")
                            }
                        }
                    }
                    if sections.isEmpty && (list || !model.ordering.watched.contains { $0.isOpenForBoard && $0.matches(query) && model.preferences.includesProject($0.projectKey) && model.preferences.includesActivity(max($0.updatedAt, $0.closedAt, $0.mentionedAt), now: Int(Date().timeIntervalSince1970)) }) { Text("No sessions match your filters").foregroundStyle(Crab.muted).padding(24) }
                // Lazy rows must discard cached wide/narrow geometry in both directions.
                }.id(!list && wideRow).transition(.identity)
                    .padding(.horizontal, 12).padding(.bottom, bottomInset)
                    // Hiding only the scroll view left the other mode's rows in a tablet's accessibility tree.
                    .accessibilityHidden(toplineMode || list != listMode)
            }.refreshable { await model.refresh() }
        }.animation(spacingAnimation, value: model.preferences.density)
    }
    func toplineContent(width: CGFloat, bottomInset: CGFloat) -> some View {
        let now = Int(Date().timeIntervalSince1970)
        let projectOptions = model.filterProjects(list: false, now: now)
        let bands = buildToplineBands(
            sessions: model.sessions,
            prsBySession: model.ordering.prsBySession,
            preferences: model.preferences,
            query: query,
            now: now
        )
        let byComputer = model.preferences.groupByComputer
        let byProject = model.preferences.grouping == "project"
        let activeGroups = toplineActiveGroups(bands.activeRecent, byComputer: byComputer, byProject: byProject)
        let order = (bands.needsYou + activeGroups.flatMap { $0.projects.flatMap(\.entries) } + bands.done).map(\.session)
        let shown = model.preferences.shown(.toplineRow)
        let flowWidth: CGFloat = fullScreen && shown.contains("flow")
            ? (width * 0.15).rounded() : 0
        let paused = !toplineMode || model.navigation.conductor || (!wide && model.selectionID != nil)
        let contentWidth = width - 24 - (flowWidth > 0 ? flowWidth + 10 : 0)
        let showPrs = shown.contains("prs")
        let allToplineEntries = bands.needsYou + bands.activeRecent + bands.done
        let anyPrs = showPrs && allToplineEntries.contains { !$0.prs.isEmpty }
        let anyMergeWarning = anyPrs && allToplineEntries.contains { entry in
            entry.prs.prefix(2).contains { !toplineMergeWarning($0).isEmpty }
        }
        let showAnyTimes = shown.contains("status") || shown.contains("promptRecency") || shown.contains("completionRecency")
        let prColumn = anyPrs && contentWidth >= (anyMergeWarning ? 780 : 720)
        let sideTimes = showAnyTimes && contentWidth >= 480
        let layoutKey = "\(fullScreen)-\(prColumn)-\(anyMergeWarning)-\(sideTimes)-\(flowWidth > 0)-\(showPrs)-\(showAnyTimes)"
        return ScrollView {
            LazyVStack(spacing: spacing.gap(7)) {
                if !bands.needsYou.isEmpty {
                    toplineBandHeader(title: "Needs you", count: bands.needsYou.count, accent: Crab.orange)
                    ForEach(bands.needsYou) { entry in
                        toplineButton(entry, showProject: true, showMachine: true, prColumn: prColumn, showMergeColumn: anyMergeWarning, sideTimes: sideTimes, layoutKey: layoutKey, flowWidth: flowWidth, flowPaused: paused, order: order, projectOptions: projectOptions)
                    }
                }
                if !bands.activeRecent.isEmpty {
                    toplineBandHeader(title: "Active & recent", count: bands.activeRecent.count, accent: Crab.cyan)
                    ForEach(activeGroups) { group in
                        if byComputer {
                            Button {
                                withAnimation(.easeInOut(duration: 0.3)) {
                                    let key = "tl:\(group.machine)"
                                    if !collapsed.insert(key).inserted { collapsed.remove(key) }
                                }
                            } label: {
                                HStack(spacing: 8) {
                                    Image(systemName: "desktopcomputer")
                                    Text(group.machine).foregroundStyle(Crab.computer(group.machine)).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                                    Spacer()
                                    Text("\(group.count) \(group.count == 1 ? "session" : "sessions")").boardFont(11)
                                    Image(systemName: collapsed.contains("tl:\(group.machine)") ? "chevron.right" : "chevron.down").boardFont(11)
                                }
                                .boardFont(13, weight: .medium).foregroundStyle(Crab.muted)
                                .padding(.vertical, spacing.gap(8)).padding(.horizontal, 8)
                                .contentShape(Rectangle())
                            }.buttonStyle(.plain)
                        }
                        if !byComputer || !collapsed.contains("tl:\(group.machine)") {
                            ForEach(group.projects) { project in
                                let name = byProject ? BoardProjects.displayLabel(project.project, options: projectOptions) : ""
                                let heading = name.isEmpty ? nil : Session.sharedProjectLabel(name, sessions: project.entries.map(\.session))
                                if !name.isEmpty {
                                    Text(heading ?? name)
                                        .boardFont(12, weight: .medium)
                                        .foregroundStyle(Crab.yellow)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                        .padding(.horizontal, 8).padding(.top, spacing.gap(4))
                                }
                                ForEach(project.entries) { entry in
                                    toplineButton(entry, showProject: heading == nil, showMachine: !byComputer, prColumn: prColumn, showMergeColumn: anyMergeWarning, sideTimes: sideTimes, layoutKey: layoutKey, flowWidth: flowWidth, flowPaused: paused, order: order, projectOptions: projectOptions)
                                }
                            }
                        }
                    }
                }
                if !bands.done.isEmpty {
                    toplineBandHeader(title: "Done", count: bands.done.count, accent: Crab.mint)
                        .padding(.top, 4)
                    ForEach(bands.done) { entry in
                        toplineButton(entry, showProject: true, showMachine: true, prColumn: prColumn, showMergeColumn: anyMergeWarning, sideTimes: sideTimes, layoutKey: layoutKey, flowWidth: flowWidth, flowPaused: paused, order: order, projectOptions: projectOptions)
                    }
                }
                if bands.needsYou.isEmpty && bands.activeRecent.isEmpty && bands.done.isEmpty {
                    Text("No sessions match your filters").foregroundStyle(Crab.muted).padding(24)
                }
            }
            // Lazy rows must discard cached wide/narrow geometry in both directions.
            .id(layoutKey).transition(.identity)
            .padding(.horizontal, 12).padding(.bottom, bottomInset)
            .accessibilityHidden(!toplineMode)
        }.refreshable { await model.refresh() }
            .animation(spacingAnimation, value: model.preferences.density)
    }
    private struct ToplineProjectGroup: Identifiable {
        var id: String
        var project: String
        var entries: [ToplineEntry]
    }
    private struct ToplineMachineGroup: Identifiable {
        var id: String
        var machine: String
        var projects: [ToplineProjectGroup]
        var count: Int { projects.reduce(0) { $0 + $1.entries.count } }
    }
    private func toplineActiveGroups(_ entries: [ToplineEntry], byComputer: Bool, byProject: Bool) -> [ToplineMachineGroup] {
        var machineOrder: [String] = []
        var byMach: [String: [ToplineEntry]] = [:]
        for entry in entries {
            let m = byComputer ? entry.session.machine : ""
            if byMach[m] == nil { machineOrder.append(m) }
            byMach[m, default: []].append(entry)
        }
        return machineOrder.map { machine in
            let list = byMach[machine] ?? []
            if !byProject {
                return ToplineMachineGroup(id: "m:\(machine)", machine: machine, projects: [ToplineProjectGroup(id: "p:\(machine):", project: "", entries: list)])
            }
            var projOrder: [String] = []
            var byProj: [String: [ToplineEntry]] = [:]
            for entry in list {
                let p = entry.session.projectKey
                if byProj[p] == nil { projOrder.append(p) }
                byProj[p, default: []].append(entry)
            }
            return ToplineMachineGroup(
                id: "m:\(machine)",
                machine: machine,
                projects: projOrder.map { p in ToplineProjectGroup(id: "p:\(machine):\(p)", project: p, entries: byProj[p] ?? []) }
            )
        }
    }
    private func toplineBandHeader(title: String, count: Int, accent: Color) -> some View {
        HStack {
            Text(title).boardFont(12, weight: .semibold).foregroundStyle(accent)
            Spacer()
            Text("\(count)").boardFont(11, weight: .medium).foregroundStyle(accent.opacity(0.85)).monospacedDigit()
        }
        .padding(.horizontal, 10).padding(.vertical, spacing.gap(6))
        .background(accent.opacity(0.13), in: RoundedRectangle(cornerRadius: 5))
        .overlay(alignment: .leading) {
            RoundedRectangle(cornerRadius: 2).fill(accent).frame(width: 3)
        }
        .accessibilityAddTraits(.isHeader)
    }
    private func toplineButton(_ entry: ToplineEntry, showProject: Bool, showMachine: Bool, prColumn: Bool, showMergeColumn: Bool, sideTimes: Bool, layoutKey: String, flowWidth: CGFloat, flowPaused: Bool, order: [Session], projectOptions: [ProjectFilterOption]) -> some View {
        let session = entry.session
        let selected = !(wide && expanded) && model.selectionID == session.id
        let shape = RoundedRectangle(cornerRadius: 8)
        let isRecapNeeds = entry.canMarkHandled
        let isLiveNeeds = entry.isInteractiveNeedsYou
        let accentBarColor: Color? = isLiveNeeds
            ? (session.state == "permission" ? Crab.yellow : Crab.deepOrange)
            : (isRecapNeeds ? Crab.recap : nil)
        let cardFill = isRecapNeeds
            ? Crab.recap.opacity(0.08)
            : (isLiveNeeds ? Crab.orange.opacity(0.08) : Crab.panel.opacity(0.65))
        let cardBorder = selected
            ? Crab.orange
            : isRecapNeeds
                ? Crab.recap.opacity(0.36)
                : isLiveNeeds
                    ? Crab.orange.opacity(0.42)
                    : Color.white.opacity(0.07)
        let swipeAction: ToplineSwipeAction? = {
            if entry.canMarkHandled {
                return ToplineSwipeAction(
                    label: "Handled",
                    accessibilityLabel: "Mark as handled",
                    icon: "checkmark.circle.fill",
                    restingBg: Crab.hex("1B4D2E"),
                    commitBg: Crab.hex("277844"),
                    restingFg: Crab.hex("B9FFD0")
                ) {
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                        model.setToplineHandled(session, handled: true)
                    }
                }
            }
            if !entry.needsYou && entry.canMarkDone {
                return ToplineSwipeAction(
                    label: "Done",
                    accessibilityLabel: "Move to Done",
                    icon: "checkmark.circle.fill",
                    restingBg: Crab.hex("1B4D2E"),
                    commitBg: Crab.hex("277844"),
                    restingFg: Crab.hex("B9FFD0")
                ) {
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                        model.setToplineDone(session, done: true)
                    }
                }
            }
            if entry.canRestoreFromDone {
                return ToplineSwipeAction(
                    label: "Active",
                    accessibilityLabel: "Move back to Active",
                    icon: "arrow.uturn.backward.circle.fill",
                    restingBg: Crab.hex("1A3A4A"),
                    commitBg: Crab.hex("24556D"),
                    restingFg: Crab.hex("BFE8FA")
                ) {
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                        model.setToplineDone(session, done: false)
                    }
                }
            }
            return nil
        }()
        return ToplineSwipeRow(
            id: session.id,
            action: toplineMode ? swipeAction : nil,
            openSwipeID: $openSwipeID
        ) { allowTap in
            Button {
                guard allowTap() else { return }
                if openSwipeID == session.id {
                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { openSwipeID = nil }
                    return
                }
                if openSwipeID != nil { openSwipeID = nil }
                select(session, order)
            } label: {
                ToplineRow(
                    entry: entry,
                    preferences: model.preferences,
                    showProject: showProject,
                    showMachine: showMachine,
                    prColumn: prColumn,
                    showMergeColumn: showMergeColumn,
                    sideTimes: sideTimes,
                    flowWidth: flowWidth,
                    flowPaused: flowPaused,
                    projectOptions: projectOptions
                )
                // Rebuild the column layout when switching between full width
                // and the sidebar, without retaining an animated wide layout.
                .animation(spacingAnimation, value: model.preferences.density)
                .id(layoutKey)
                .transaction { $0.animation = nil }
                .frame(maxWidth: .infinity, alignment: .leading)
                .background {
                    ZStack {
                        shape.fill(Crab.ink)
                        shape.fill(cardFill).opacity(selected ? 0 : 1)
                        shape.fill(Crab.orange.opacity(0.14)).opacity(selected ? 1 : 0)
                    }
                }
                .overlay(alignment: .leading) {
                    if let accentBarColor {
                        RoundedRectangle(cornerRadius: 2)
                            .fill(accentBarColor)
                            .frame(width: 3)
                            .padding(.vertical, 3)
                    }
                }
                .clipShape(shape)
                .overlay {
                    shape.strokeBorder(cardBorder, lineWidth: selected ? 2 : 0.75)
                }
                .opacity(!session.active ? 0.58 : (entry.isDone ? 0.72 : 1))
                .animation(reduceMotion ? nil : .easeOut(duration: selected ? 0.12 : 0.35), value: selected)
            }.buttonStyle(.plain)
                .accessibilityIdentifier("Topline \(session.id)")
                .accessibilityValue(selected ? "Selected" : "")
                .accessibilityAddTraits(selected ? .isSelected : [])
                .contextMenu {
                    if entry.canMarkHandled {
                        Button {
                            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                                openSwipeID = nil
                                model.setToplineHandled(session, handled: true)
                            }
                        } label: {
                            Label("Mark as handled", systemImage: "checkmark.circle")
                        }
                    } else if entry.canRestoreNeedsYou {
                        Button {
                            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                                model.setToplineHandled(session, handled: false)
                            }
                        } label: {
                            Label("Move back to Needs you", systemImage: "arrow.uturn.backward")
                        }
                    }
                    if entry.canMarkDone {
                        Button {
                            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                                openSwipeID = nil
                                model.setToplineDone(session, done: true)
                            }
                        } label: {
                            Label("Move to Done", systemImage: "checkmark.circle.fill")
                        }
                    } else if entry.canRestoreFromDone {
                        Button {
                            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.24)) {
                                openSwipeID = nil
                                model.setToplineDone(session, done: false)
                            }
                        } label: {
                            Label("Move back to Active", systemImage: "arrow.uturn.backward")
                        }
                    }
                    Button { select(session, order) } label: {
                        Label("Open session", systemImage: "terminal")
                    }
                }
        }
    }
    func sessionButton(_ session: Session, list: Bool, full: Bool, flowWidth: CGFloat = 0, flowPaused: Bool = false, order: [Session], prs: [PullRequest]? = nil, showRepo: Bool? = nil, projectOptions: [ProjectFilterOption] = []) -> some View {
        let selected = !(wide && expanded) && model.selectionID == session.id
        let shape = RoundedRectangle(cornerRadius: list ? 12 : 6)
        return Button { select(session, order) } label: {
            SessionRow(session: session, prs: prs ?? model.ordering.prsBySession[session.id] ?? [], preferences: model.preferences, list: list, wide: full, flowWidth: flowWidth, flowPaused: flowPaused, showRepo: showRepo, projectOptions: projectOptions)
                // Rebuild the column layout when switching between full width
                // and the sidebar, without retaining an animated wide layout.
                .animation(spacingAnimation, value: model.preferences.density)
                .id(full)
                .transaction { $0.animation = nil }
                .frame(maxWidth: .infinity, alignment: .leading)
                .background {
                    ZStack {
                        shape.fill(list ? Crab.panel : .clear).opacity(selected ? 0 : 1)
                        shape.fill(Crab.orange.opacity(0.13)).opacity(selected ? 1 : 0)
                    }
                }
                .clipShape(shape)
                .overlay { shape.strokeBorder(Crab.orange, lineWidth: 2).opacity(selected ? 1 : 0) }
                .animation(reduceMotion ? nil : .easeOut(duration: selected ? 0.12 : 0.35), value: selected)
        }.buttonStyle(.plain).accessibilityIdentifier("Session \(session.id)").accessibilityValue(selected ? "Selected" : "")
            .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
struct SessionRow: View {
    var session: Session, prs: [PullRequest], preferences: Preferences
    var list: Bool, wide: Bool
    var flowWidth: CGFloat = 0
    var flowPaused = false
    var showRepo: Bool? = nil
    var projectOptions: [ProjectFilterOption] = []
    @Environment(\.boardSpacing) private var spacing
    var body: some View {
        let shown = preferences.shown(list ? .listRow : .boardRow)
        let rowFlow = (flowWidth > 0 && session.active && shown.contains("flow")) ? session.flow : nil
        let reserveFlow = flowWidth > 0 && ((!list && wide) || rowFlow != nil)
        let rawRepo = list ? session.projectKey
            : (prs.first(where: \.isOpenForBoard)?.repo ?? (session.repo.isEmpty ? (prs.first?.repo ?? session.projectKey) : session.repo))
        let repo = (showRepo ?? (preferences.grouping != "project"))
            ? session.projectLabel(BoardProjects.displayLabel(rawRepo, options: projectOptions)) : ""
        let showMachine = !preferences.groupByComputer && !session.machine.isEmpty
        HStack(alignment: .sessionTitleCenter, spacing: 10) {
            IdentityChip(session: session)
            VStack(alignment: .leading, spacing: spacing.gap(6)) {
                HStack(alignment: .sessionTitleCenter, spacing: 12) {
                    SessionHeadline(session: session, text: session.title).sessionTitleAlignment().boardFont(14, weight: .medium).foregroundStyle(session.active ? Crab.title : Crab.muted).lineLimit(wide || spacing.tight ? 1 : 2).frame(maxWidth: .infinity, alignment: .leading)
                    if wide {
                        Text(session.branch).boardFont(12).foregroundStyle(Crab.muted).lineLimit(1).frame(width: 180, alignment: .leading)
                        HStack(alignment: .sessionTitleCenter, spacing: 8) { SessionStatus(session: session, showTaskLabel: true); recency(shown); Spacer(minLength: 0) }.frame(width: 360, alignment: .leading)
                    }
                }
                if !repo.isEmpty || showMachine {
                    HStack(spacing: 4) {
                        if !repo.isEmpty { Text(repo).foregroundStyle(Crab.yellow).lineLimit(1) }
                        if !repo.isEmpty && showMachine { Text("·").foregroundStyle(Crab.dim) }
                        if showMachine { Text(session.machine).foregroundStyle(Crab.computer(session.machine)).lineLimit(1) }
                    }.boardFont(11)
                }
                if shown.contains("recap") && !session.recap.isEmpty {
                    Text(session.recap).boardFont(12).foregroundStyle(Crab.recap).fixedSize(horizontal: false, vertical: true)
                }
                if list { SessionTiming(session: session, shown: shown) }
                else if !wide { HStack(alignment: .sessionTitleCenter) { Text(session.branch).boardFont(11).foregroundStyle(Crab.muted).lineLimit(1); Spacer(); HStack(spacing: 8) { SessionStatus(session: session); recency(shown) } } }
                SessionExtras(session: session, shown: shown, times: !list)
                if !list { ForEach(prs.filter { $0.visibleOnBoard(for: session.id) }) { pr in PRRow(pr: pr, wide: wide) } }
            }
        }
        .padding(.trailing, reserveFlow ? flowWidth + (list ? 0 : 10) : 0)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.horizontal, list ? 12 : 8).padding(.vertical, list ? spacing.gap(12) : spacing.gap(7))
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay(alignment: .trailing) {
            if let rowFlow {
                if list {
                    FlowView(flow: rowFlow, paused: flowPaused)
                        .frame(width: flowWidth).frame(maxHeight: .infinity)
                        .overlay(alignment: .leading) { Rectangle().fill(Color.white.opacity(0.07)).frame(width: 0.5) }
                } else {
                    FlowView(flow: rowFlow, paused: flowPaused)
                        .frame(width: flowWidth).frame(maxHeight: .infinity)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                        .overlay { RoundedRectangle(cornerRadius: 6).strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5) }
                        .padding(.vertical, spacing.gap(3))
                        .padding(.trailing, 8)
                }
            }
        }
        .contentShape(Rectangle())
    }
    func recency(_ shown: Set<String>) -> some View {
        TimelineView(.periodic(from: .now, by: 1)) { t in
            RecencyColumns(session: session, now: Int(t.date.timeIntervalSince1970), showPrompt: shown.contains("promptRecency"), showCompletion: shown.contains("completionRecency"))
        }
    }
}
struct PRRow: View {
    var pr: PullRequest, wide: Bool
    var repoLabel = ""
    @Environment(\.boardSpacing) private var spacing
    var body: some View {
        VStack(alignment: .leading, spacing: spacing.gap(4)) {
            HStack(alignment: .top, spacing: 12) {
                Text(verbatim: "#\(pr.number)  \(pr.title)").boardFont(13).foregroundStyle(pr.primary || pr.watched ? Crab.purple : Crab.muted).lineLimit(wide || spacing.tight ? 1 : 2).frame(maxWidth: .infinity, alignment: .leading)
                if wide {
                    Text(pr.branch).boardFont(12).foregroundStyle(Crab.muted).lineLimit(1).frame(width: 180, alignment: .leading)
                    status.frame(width: 360)
                }
            }
            if !repoLabel.isEmpty { Text(repoLabel).boardFont(11).foregroundStyle(Crab.yellow).lineLimit(1) }
            if !wide { status }
        }.fixedSize(horizontal: false, vertical: true).contentShape(Rectangle())
    }
    var status: some View {
        ViewThatFits(in: .horizontal) {
            statusLine(compact: false).frame(minWidth: 320)
            statusLine(compact: true)
        }.boardFont(11).lineLimit(1).minimumScaleFactor(0.4)
    }
    func statusLine(compact: Bool) -> some View {
        HStack(spacing: compact ? 3 : 6) {
            HStack(spacing: compact ? 3 : 6) {
                badge(compact: compact)
                HStack(spacing: compact ? 3 : 8) {
                    if let n = pr.additions { Text("+\(n)").foregroundStyle(Crab.mint) }
                    if let n = pr.deletions { Text("−\(n)").foregroundStyle(Crab.red) }
                }
                Spacer(minLength: 0)
            }.frame(maxWidth: .infinity, alignment: .leading)
            statusColumns(compact: compact)
        }
    }
    func statusColumns(compact: Bool) -> some View {
        HStack(spacing: compact ? 2 : 6) {
            Text(pr.checks.isEmpty ? "—" : pr.checks)
                .foregroundStyle(pr.checks.isEmpty ? Crab.muted : pr.checksFailed > 0 ? Crab.red : pr.checksPending > 0 ? Crab.yellow : Crab.mint)
                .frame(width: compact ? 42 : 48, alignment: .leading)
                .accessibilityLabel(pr.checks.isEmpty ? "CI status unavailable" : pr.checksFailed > 0 ? "\(pr.checksFailed) checks failed" : pr.checksPending > 0 ? "\(pr.checksPending) checks pending" : "Checks passed")
            HStack(spacing: 2) {
                if pr.unresolvedComments > 0 {
                    Image(systemName: "bubble.left")
                    Text("\(pr.unresolvedComments)")
                }
            }.foregroundStyle(Crab.orange)
                .frame(width: compact ? 24 : 36, alignment: .leading).accessibilityElement(children: .ignore)
                .accessibilityLabel("Unresolved comments: \(pr.unresolvedComments)")
            Text(approval.symbol).foregroundStyle(approval.color).frame(width: compact ? 12 : 20)
                .accessibilityLabel("Approval: " + approval.label)
            Text(mergeStatus).foregroundStyle(mergeStatus == "Conflicts" ? Crab.red : mergeStatus == "Behind" ? Crab.yellow : mergeStatus == "Clean" ? Crab.mint : Crab.muted)
                .frame(width: compact ? 46 : 54, alignment: .leading)
                .accessibilityLabel("Branch status: " + mergeStatus)
        }
    }
    var approval: (symbol: String, label: String, color: Color) {
        guard pr.state == "OPEN" else { return ("—", "Not applicable", Crab.muted) }
        if pr.review == "APPROVED" { return ("✓", "Approved", Crab.mint) }
        if pr.review == "CHANGES_REQUESTED" { return ("✗", "Changes requested", Crab.red) }
        if pr.reviewDismissed { return ("⊘", "Review dismissed", Crab.orange) }
        return ("◌", "Awaiting review", Crab.muted)
    }
    var mergeStatus: String {
        guard pr.state == "OPEN" else { return "—" }
        if pr.mergeable == "CONFLICTING" { return "Conflicts" }
        if pr.mergeState == "BEHIND" { return "Behind" }
        return pr.mergeable == "MERGEABLE" ? "Clean" : "—"
    }
    func badge(compact: Bool) -> some View {
            let color = pr.state == "MERGED" ? Crab.purple : pr.state == "CLOSED" ? Crab.red : pr.draft ? Crab.muted : Crab.mint
            return Text(pr.draft && pr.state == "OPEN" ? "Draft" : pr.state.isEmpty ? "Pending" : pr.state.capitalized).padding(.horizontal, compact ? 3 : 5).padding(.vertical, 2).foregroundStyle(color).background(color.opacity(0.12), in: RoundedRectangle(cornerRadius: 4)).boardFont(11).lineLimit(1)
    }
}

struct ToplineRow: View {
    var entry: ToplineEntry
    var preferences: Preferences
    var showProject = true
    var showMachine = true
    var prColumn = false
    var showMergeColumn = false
    var sideTimes = true
    var flowWidth: CGFloat = 0
    var flowPaused = false
    var projectOptions: [ProjectFilterOption] = []
    @Environment(\.boardSpacing) private var spacing
    @Environment(\.boardTextSize) private var textSize
    @Environment(\.displayScale) private var displayScale
    var body: some View {
        let session = entry.session
        let shown = preferences.shown(.toplineRow)
        let showChip = shown.contains("chip")
        let showTitle = shown.contains("title")
        let showRepo = shown.contains("repo")
        let showBranch = shown.contains("branch")
        let showMachineItem = shown.contains("machine")
        let showStatus = shown.contains("status")
        let showPromptAge = shown.contains("promptRecency")
        let showCompletionAge = shown.contains("completionRecency")
        let showPrs = shown.contains("prs")
        let showAnyTimes = showStatus || showPromptAge || showCompletionAge
        let rowFlow = (shown.contains("flow") && flowWidth > 0 && session.active) ? session.flow : nil
        let reserveFlow = shown.contains("flow") && flowWidth > 0 && (sideTimes || rowFlow != nil)
        let rawRepo = session.repo.isEmpty ? session.projectKey : session.repo
        let repo = (showProject && showRepo) ? BoardProjects.displayLabel(rawRepo, options: projectOptions) : ""
        let branch = showBranch ? session.branch.trimmingCharacters(in: .whitespacesAndNewlines) : ""
        let machine = (showMachine && showMachineItem && preferences.boardComputer.isEmpty) ? session.machine : ""
        let rawTitle = session.title.trimmingCharacters(in: .whitespacesAndNewlines)
        let title = !showTitle ? "" : (rawTitle.caseInsensitiveCompare(entry.text) == .orderedSame
            || (!repo.isEmpty && rawTitle.caseInsensitiveCompare(repo) == .orderedSame))
            ? "" : rawTitle
        let scale = max(0.85, textSize / 14)
        let titleFontSize = (sideTimes ? 17 : 15.5) * textSize / 14
        let chipHeight = max(14, (titleFontSize * 1.18).rounded())
        let chipWidth = max(28, (34 * scale).rounded())
        let titleUIFont = UIFont.systemFont(ofSize: titleFontSize, weight: entry.needsYou ? .semibold : .medium)
        let chipBaselineOffset = (titleUIFont.capHeight - chipHeight) / 2
        let chipImage = InlineIdentityChip.image(
            glyph: session.glyph,
            fgHex: session.color,
            bgHex: session.background,
            width: chipWidth,
            height: chipHeight,
            displayScale: displayScale
        )
        let recencyColWidth: CGFloat = (72 * scale).rounded()
        let activeRecencyCols = (showPromptAge ? 1 : 0) + (showCompletionAge ? 1 : 0)
        let timesWidth: CGFloat = (showStatus ? 22 : 0) + CGFloat(activeRecencyCols) * (recencyColWidth + 4) + (showStatus && (entry.isInteractiveNeedsYou || entry.canMarkHandled || entry.canRestoreNeedsYou) ? 74 : 0)
        let prColWidth: CGFloat = ((showMergeColumn ? 330 : 274) * min(1.25, scale)).rounded()
        let prefix: Text = showChip ? Text(chipImage).baselineOffset(chipBaselineOffset) + Text("\u{00A0}") : Text("")
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: spacing.gap(4)) {
                SessionHeadline(session: session, text: entry.text, prefix: prefix)
                    .boardFont(sideTimes ? 17 : 15.5, weight: entry.needsYou ? .semibold : .medium)
                    .foregroundStyle(entry.needsYou ? Crab.hex("F7D2A8") : (session.active ? Crab.text : Crab.muted))
                    .lineLimit(3)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityLabel(entry.text)
                if !title.isEmpty {
                    Text(title)
                        .boardFont(12)
                        .foregroundStyle(Crab.title)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                if let meta = metaLine(repo: session.projectLabel(repo), branch: branch, machine: machine) {
                    meta
                        .boardFont(12)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                if !sideTimes && showAnyTimes {
                    statusAndRecency(columnWidth: recencyColWidth, showStatus: showStatus, showPrompt: showPromptAge, showCompletion: showCompletionAge)
                }
                if !prColumn && showPrs && !entry.prs.isEmpty {
                    ToplinePRColumn(prs: entry.prs, aligned: false, showMergeColumn: false)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if prColumn && showPrs {
                ToplinePRColumn(prs: entry.prs, aligned: true, showMergeColumn: showMergeColumn)
                    .frame(width: prColWidth, alignment: .leading)
            }
            if sideTimes && showAnyTimes {
                statusAndRecency(columnWidth: recencyColWidth, showStatus: showStatus, showPrompt: showPromptAge, showCompletion: showCompletionAge)
                    .frame(minWidth: timesWidth, alignment: .leading)
            }
        }
        .padding(.trailing, reserveFlow ? flowWidth + 10 : 0)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.horizontal, 10).padding(.vertical, spacing.gap(10))
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay(alignment: .trailing) {
            if let rowFlow {
                FlowView(flow: rowFlow, paused: flowPaused)
                    .frame(width: flowWidth).frame(maxHeight: .infinity)
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                    .overlay { RoundedRectangle(cornerRadius: 6).strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5) }
                    .padding(.vertical, spacing.gap(4))
                    .padding(.trailing, 8)
            }
        }
        .contentShape(Rectangle())
    }
    private func metaLine(repo: String, branch: String, machine: String) -> Text? {
        var parts: [Text] = []
        if !repo.isEmpty { parts.append(Text(repo).foregroundColor(Crab.yellow)) }
        if !branch.isEmpty { parts.append(Text("⎇ " + branch).foregroundColor(Crab.branch)) }
        if !machine.isEmpty { parts.append(Text(machine).foregroundColor(Crab.computer(machine))) }
        guard let first = parts.first else { return nil }
        return parts.dropFirst().reduce(first) { acc, next in
            acc + Text(" · ").foregroundColor(Crab.dim) + next
        }
    }
    private func statusAndRecency(columnWidth: CGFloat, showStatus: Bool, showPrompt: Bool, showCompletion: Bool) -> some View {
        TimelineView(.periodic(from: .now, by: 1)) { timeline in
            HStack(spacing: 8) {
                if showStatus {
                    SessionStatus(session: entry.session)
                }
                if showPrompt || showCompletion {
                    RecencyColumns(
                        session: entry.session,
                        now: Int(timeline.date.timeIntervalSince1970),
                        showPrompt: showPrompt,
                        showCompletion: showCompletion,
                        fontSize: 12,
                        columnWidth: columnWidth
                    )
                }
                if showStatus {
                    if entry.isInteractiveNeedsYou {
                        let isPerm = entry.session.state == "permission"
                        let tone = isPerm ? Crab.yellow : Crab.deepOrange
                        Text(isPerm ? "Permission" : "Live prompt")
                            .boardFont(10.5, weight: .semibold)
                            .foregroundStyle(tone)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(tone.opacity(0.15), in: RoundedRectangle(cornerRadius: 4))
                            .lineLimit(1)
                    } else if entry.canMarkHandled {
                        Text("Recap")
                            .boardFont(10.5, weight: .semibold)
                            .foregroundStyle(Crab.hex("82AAFF"))
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(Crab.recap.opacity(0.18), in: RoundedRectangle(cornerRadius: 4))
                            .lineLimit(1)
                    } else if entry.canRestoreNeedsYou {
                        Text("✓ Handled")
                            .boardFont(10.5, weight: .semibold)
                            .foregroundStyle(Crab.mint)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(Crab.mint.opacity(0.12), in: RoundedRectangle(cornerRadius: 4))
                            .lineLimit(1)
                    }
                }
            }
        }
    }
}

private struct ToplineSwipeAction {
    let label: String
    let accessibilityLabel: String
    let icon: String
    let restingBg: Color
    let commitBg: Color
    let restingFg: Color
    let perform: () -> Void
}

@MainActor
private final class ToplineSwipeTapBox {
    var suppression = ToplineSwipeTapSuppression()
}

/// Attaches a horizontal-only `UIPanGestureRecognizer` to the enclosing `UIScrollView`
/// so vertical scrolling stays 100% native while horizontal swipes cancel both scrolling
/// and the underlying row `Button` tap (even when the user reverses the swipe to cancel).
private struct ToplineHorizontalSwipeBridge: UIViewRepresentable {
    var enabled: Bool
    var onBegan: () -> Void
    var onChanged: (CGFloat) -> Void
    var onEnded: (_ translationX: CGFloat, _ velocityX: CGFloat, _ cancelled: Bool) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> AnchorView {
        let view = AnchorView()
        view.backgroundColor = .clear
        view.isUserInteractionEnabled = false
        view.onAttach = { [weak coordinator = context.coordinator] anchor in
            coordinator?.attach(to: anchor)
        }
        return view
    }

    func updateUIView(_ view: AnchorView, context: Context) {
        context.coordinator.parent = self
        context.coordinator.attach(to: view)
    }

    static func dismantleUIView(_ view: AnchorView, coordinator: Coordinator) {
        coordinator.detach()
    }

    final class AnchorView: UIView {
        var onAttach: ((AnchorView) -> Void)?
        override func didMoveToSuperview() {
            super.didMoveToSuperview()
            onAttach?(self)
        }
        override func didMoveToWindow() {
            super.didMoveToWindow()
            onAttach?(self)
        }
    }

    @MainActor final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var parent: ToplineHorizontalSwipeBridge
        weak var anchor: AnchorView?
        weak var hostView: UIView?
        lazy var pan: UIPanGestureRecognizer = {
            let recognizer = UIPanGestureRecognizer(target: self, action: #selector(handlePan(_:)))
            recognizer.maximumNumberOfTouches = 1
            recognizer.cancelsTouchesInView = true
            recognizer.delegate = self
            return recognizer
        }()

        init(_ parent: ToplineHorizontalSwipeBridge) {
            self.parent = parent
        }

        func attach(to anchor: AnchorView) {
            self.anchor = anchor
            let target = enclosingScrollView(from: anchor) ?? anchor.superview
            guard target !== hostView else { return }
            detach()
            guard let target else { return }
            target.addGestureRecognizer(pan)
            hostView = target
        }

        func detach() {
            hostView?.removeGestureRecognizer(pan)
            hostView = nil
        }

        private func enclosingScrollView(from view: UIView) -> UIScrollView? {
            var current = view.superview
            while let candidate = current {
                if let scroll = candidate as? UIScrollView { return scroll }
                current = candidate.superview
            }
            return nil
        }

        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            guard parent.enabled, let anchor, anchor.window != nil, !anchor.isHidden,
                  anchor.bounds.width > 0, anchor.bounds.height > 0 else { return false }
            return anchor.bounds.contains(touch.location(in: anchor))
        }

        func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
            guard parent.enabled,
                  let pan = gestureRecognizer as? UIPanGestureRecognizer,
                  let host = pan.view,
                  let anchor,
                  anchor.window != nil,
                  !anchor.isHidden else { return false }
            guard anchor.bounds.contains(pan.location(in: anchor)) else { return false }
            let velocity = pan.velocity(in: host)
            return abs(velocity.x) > abs(velocity.y) * 1.25
        }

        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldBeRequiredToFailBy otherGestureRecognizer: UIGestureRecognizer) -> Bool {
            guard let scroll = hostView as? UIScrollView else { return false }
            return otherGestureRecognizer === scroll.panGestureRecognizer
        }

        @objc func handlePan(_ recognizer: UIPanGestureRecognizer) {
            guard let host = recognizer.view else { return }
            let dx = recognizer.translation(in: host).x
            let vx = recognizer.velocity(in: host).x
            switch recognizer.state {
            case .began:
                parent.onBegan()
                parent.onChanged(dx)
            case .changed:
                parent.onChanged(dx)
            case .ended:
                parent.onEnded(dx, vx, false)
            case .cancelled, .failed:
                parent.onEnded(dx, vx, true)
            default:
                break
            }
        }
    }
}

private struct ToplineSwipeRow<Content: View>: View {
    let id: String
    let action: ToplineSwipeAction?
    @Binding var openSwipeID: String?
    @ViewBuilder let content: (_ allowTap: @escaping () -> Bool) -> Content

    @State private var dragOffset: CGFloat = 0
    @State private var crossedCommit = false
    @State private var tapBox = ToplineSwipeTapBox()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private let openWidth: CGFloat = 96
    private let fullThreshold: CGFloat = 148

    private var enabled: Bool { action != nil }
    private var baseOffset: CGFloat { openSwipeID == id ? -openWidth : 0 }
    private var totalOffset: CGFloat {
        guard enabled else { return 0 }
        let raw = baseOffset + dragOffset
        if raw > 0 { return raw * 0.15 }
        if raw < -220 { return -220 + (raw + 220) * 0.25 }
        return raw
    }

    var body: some View {
        let offset = totalOffset
        let revealWidth = max(0, -offset)
        let readyToCommit = revealWidth >= fullThreshold
        ZStack(alignment: .trailing) {
            if let action, revealWidth > 1 {
                Button {
                    #if !targetEnvironment(macCatalyst)
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    #endif
                    openSwipeID = nil
                    dragOffset = 0
                    action.perform()
                } label: {
                    VStack(spacing: 3) {
                        Image(systemName: action.icon)
                            .font(.system(size: 16, weight: .semibold))
                        Text(action.label)
                            .font(.system(size: 11.5, weight: .bold))
                    }
                    .foregroundStyle(readyToCommit ? Color.white : action.restingFg)
                    .frame(width: readyToCommit ? revealWidth : max(openWidth, revealWidth))
                    .frame(maxHeight: .infinity)
                    .background(readyToCommit ? action.commitBg : action.restingBg)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .clipShape(RoundedRectangle(cornerRadius: 8))
                .accessibilityLabel(action.accessibilityLabel)
            }
            content {
                tapBox.suppression.allowTap(at: ProcessInfo.processInfo.systemUptime)
            }
                .offset(x: offset)
        }
        .background {
            ToplineHorizontalSwipeBridge(
                enabled: enabled,
                onBegan: {
                    tapBox.suppression.beginSwipe()
                    if openSwipeID != nil && openSwipeID != id {
                        openSwipeID = nil
                    }
                },
                onChanged: { dx in
                    dragOffset = dx
                    let nowCrossed = -(baseOffset + dx) >= fullThreshold
                    if nowCrossed != crossedCommit {
                        crossedCommit = nowCrossed
                        #if !targetEnvironment(macCatalyst)
                        UIImpactFeedbackGenerator(style: nowCrossed ? .medium : .light).impactOccurred()
                        #endif
                    }
                },
                onEnded: { dx, vx, cancelled in
                    crossedCommit = false
                    tapBox.suppression.endSwipe(at: ProcessInfo.processInfo.systemUptime)
                    guard !cancelled, let action else {
                        withAnimation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.86)) {
                            dragOffset = 0
                            if openSwipeID == id { openSwipeID = nil }
                        }
                        return
                    }
                    let current = baseOffset + dx
                    let projected = current + vx * 0.18
                    if current <= -fullThreshold || projected <= -(fullThreshold + 40) {
                        #if !targetEnvironment(macCatalyst)
                        UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                        #endif
                        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) {
                            dragOffset = 0
                            openSwipeID = nil
                        }
                        action.perform()
                    } else if current <= -48 {
                        withAnimation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.82)) {
                            dragOffset = 0
                            openSwipeID = id
                        }
                    } else {
                        withAnimation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.86)) {
                            dragOffset = 0
                            if openSwipeID == id { openSwipeID = nil }
                        }
                    }
                }
            )
        }
        .clipped()
    }
}

private struct ToplineUndoToast: View {
    let undo: SessionModel.ToplineUndo
    let onUndo: () -> Void
    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "checkmark.circle.fill")
                .foregroundStyle(Crab.mint)
                .font(.system(size: 14))
            Text(undo.message)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Crab.text)
                .lineLimit(1)
            Spacer(minLength: 4)
            Button("Undo", action: onUndo)
                .font(.system(size: 12.5, weight: .bold))
                .foregroundStyle(Crab.hex("F7D2A8"))
                .padding(.horizontal, 10).padding(.vertical, 5)
                .background(Crab.orange.opacity(0.22), in: RoundedRectangle(cornerRadius: 7))
                .buttonStyle(.plain)
        }
        .padding(.horizontal, 12).padding(.vertical, 9)
        .background(Crab.hex("232B35"), in: RoundedRectangle(cornerRadius: 12))
        .overlay {
            RoundedRectangle(cornerRadius: 12)
                .strokeBorder(Crab.mint.opacity(0.32), lineWidth: 1)
        }
        .shadow(color: .black.opacity(0.45), radius: 12, y: 4)
        .frame(maxWidth: 420)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("Topline undo toast")
    }
}

private enum InlineIdentityChip {
    private static let cache = NSCache<NSString, UIImage>()

    static func image(
        glyph: String,
        fgHex: String,
        bgHex: String,
        width: CGFloat,
        height: CGFloat,
        displayScale: CGFloat
    ) -> Image {
        let scale = max(1, displayScale)
        let trailingGap: CGFloat = 2
        let key = "\(glyph)|\(fgHex)|\(bgHex)|\(Int(width))x\(Int(height))|\(Int(scale * 10))" as NSString
        let uiImage: UIImage
        if let cached = cache.object(forKey: key) {
            uiImage = cached
        } else {
            let format = UIGraphicsImageRendererFormat()
            format.scale = scale
            format.opaque = false
            let rendered = UIGraphicsImageRenderer(
                size: CGSize(width: width + trailingGap, height: height),
                format: format
            ).image { _ in
                let pill = CGRect(x: 0, y: 0, width: width, height: height)
                UIColor(Crab.hex(bgHex)).setFill()
                UIBezierPath(roundedRect: pill, cornerRadius: 4.5).fill()
                let fgColor = UIColor(Crab.hex(fgHex))
                let maxTextWidth = max(1, width - 5)
                var fontSize = min(height * 0.64, 13 * max(0.85, height / 20))
                var font = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .regular)
                var measured = (glyph as NSString).size(withAttributes: [.font: font])
                if measured.width > maxTextWidth {
                    fontSize = max(7, fontSize * (maxTextWidth / measured.width))
                    font = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .regular)
                    measured = (glyph as NSString).size(withAttributes: [.font: font])
                }
                let origin = CGPoint(
                    x: (width - measured.width) / 2,
                    y: (height - measured.height) / 2
                )
                (glyph as NSString).draw(at: origin, withAttributes: [.font: font, .foregroundColor: fgColor])
            }
            cache.setObject(rendered, forKey: key)
            uiImage = rendered
        }
        if let cg = uiImage.cgImage {
            return Image(decorative: cg, scale: scale)
        }
        return Image(uiImage: uiImage)
    }
}

private struct ToplinePRColumn: View {
    var prs: [PullRequest]
    var aligned: Bool
    var showMergeColumn: Bool
    var body: some View {
        let shown = Array(prs.prefix(2))
        let overflow = max(0, prs.count - shown.count)
        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(shown.enumerated()), id: \.element.id) { index, pr in
                ToplinePRLine(pr: pr, aligned: aligned, showMergeColumn: showMergeColumn, overflow: index == shown.count - 1 ? overflow : 0)
            }
        }
    }
}

private struct ToplinePRLine: View {
    var pr: PullRequest
    var aligned: Bool
    var showMergeColumn: Bool
    var overflow: Int
    var body: some View {
        let diff = toplineDiffCounts(pr)
        let warning = toplineMergeWarning(pr)
        HStack(spacing: 5) {
            Text(verbatim: "#\(pr.number)")
                .foregroundStyle(pr.primary || pr.watched ? Crab.purple : Crab.muted)
                .monospacedDigit()
                .lineLimit(1)
                .frame(width: aligned ? 46 : nil, alignment: .leading)
            stateBadge
            if aligned || diff != nil {
                Group {
                    if let diff {
                        Text("+\(diff.additions)").foregroundColor(Crab.mint)
                            + Text(" ")
                            + Text("−\(diff.deletions)").foregroundColor(Crab.red)
                    } else {
                        Text("")
                    }
                }
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.65)
                .frame(width: aligned ? 72 : nil, alignment: .leading)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(diff.map { "\($0.additions) additions, \($0.deletions) deletions" } ?? "")
            }
            Text(pr.checks.isEmpty ? "—" : pr.checks)
                .foregroundStyle(pr.checks.isEmpty ? Crab.muted : pr.checksFailed > 0 ? Crab.red : pr.checksPending > 0 ? Crab.yellow : Crab.mint)
                .lineLimit(1)
                .frame(width: aligned ? 48 : nil, alignment: .leading)
            if aligned || pr.unresolvedComments > 0 {
                HStack(spacing: 2) {
                    if pr.unresolvedComments > 0 {
                        Image(systemName: "bubble.left")
                        Text("\(pr.unresolvedComments)")
                    }
                }
                .foregroundStyle(Crab.orange)
                .frame(width: aligned ? 28 : nil, alignment: .leading)
            }
            if aligned || pr.state == "OPEN" {
                Text(approval.symbol)
                    .foregroundStyle(approval.color)
                    .frame(width: aligned ? 14 : nil, alignment: .center)
            }
            if (aligned && showMergeColumn) || (!aligned && !warning.isEmpty) {
                Text(warning)
                    .foregroundStyle(warning == "Conflicts" ? Crab.red : Crab.yellow)
                    .lineLimit(1)
                    .frame(width: aligned ? 52 : nil, alignment: .leading)
                    .accessibilityLabel(warning.isEmpty ? "" : "Branch status: \(warning)")
            }
            if overflow > 0 {
                Text("+\(overflow)").foregroundStyle(Crab.dim).lineLimit(1)
            }
        }
        .boardFont(11)
        .lineLimit(1)
        .minimumScaleFactor(0.75)
    }
    private var stateBadge: some View {
        let color = pr.state == "MERGED" ? Crab.purple : pr.state == "CLOSED" ? Crab.red : pr.draft ? Crab.muted : Crab.mint
        let label = pr.draft && pr.state == "OPEN" ? "Draft" : pr.state.isEmpty ? "Pending" : pr.state.capitalized
        return Text(label)
            .padding(.horizontal, 5).padding(.vertical, 2)
            .foregroundStyle(color)
            .background(color.opacity(0.12), in: RoundedRectangle(cornerRadius: 4))
            .lineLimit(1)
    }
    private var approval: (symbol: String, color: Color) {
        guard pr.state == "OPEN" else { return ("—", Crab.muted) }
        if pr.review == "APPROVED" { return ("✓", Crab.mint) }
        if pr.review == "CHANGES_REQUESTED" { return ("✗", Crab.red) }
        if pr.reviewDismissed { return ("⊘", Crab.orange) }
        return ("◌", Crab.muted)
    }
}

struct BoardToolbarActions: View {
    @ObservedObject var model: SessionModel
    @Binding var expanded: Bool
    @Binding var searching: Bool
    var canExpand: Bool
    @State private var account = false
    var body: some View {
        HStack(spacing: 4) {
            if canExpand {
                IconButton(icon: expanded ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right", label: expanded ? "Return to session" : "Expand List / PR board") { withAnimation(.easeInOut(duration: 0.36)) { expanded.toggle() } }
            }
            AddButton(model: model)
            IconButton(icon: "magnifyingglass", label: "Search", selected: searching) {
                withAnimation { searching.toggle() }
            }.keyboardShortcut("f", modifiers: .command)
            IconButton(icon: "person", label: "Account", selected: account) { account = true }
                .popover(isPresented: $account, attachmentAnchor: .rect(.bounds), arrowEdge: .top) { AccountScreen(model: model).panelPresentation(tall: true) }
        }
        #if targetEnvironment(macCatalyst)
        .background {
            Button("") { Task { await model.refresh() } }
                .keyboardShortcut("r", modifiers: .command)
                .opacity(0).allowsHitTesting(false).accessibilityHidden(true)
        }
        #endif
        #if DEBUG
        .task { if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_OPEN"] == "account" { try? await Task.sleep(for: .seconds(1)); account = true } }
        #endif
    }
}
