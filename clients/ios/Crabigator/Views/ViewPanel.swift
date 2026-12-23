import SwiftUI

extension SessionModel {
    /// Every computer the board can filter to, including a saved choice that is offline now.
    var filterComputers: [String] { Array(Set(ordering.machines + [preferences.boardComputer])).filter { !$0.isEmpty }.sorted() }
    /// Projects present under the active age, computer and ended filters (plus saved selections).
    /// All known sessions and PRs still seed canonical owner/repo folding for bare names.
    func filterProjects(list: Bool, now: Int = Int(Date().timeIntervalSince1970)) -> [ProjectFilterOption] {
        let allKeys = sessions.map(\.projectKey) + prs.map(\.projectKey)
        var base = preferences
        base.clearProjects()
        var visibleKeys: [String] = []
        for session in sessions {
            let sessionPrs = ordering.prsBySession[session.id] ?? []
            guard base.includesSession(session, prs: sessionPrs, now: now, includeProject: false) else { continue }
            let key = session.projectKey
            if list {
                visibleKeys.append(key)
            } else {
                let boardPrs = sessionPrs.filter { $0.visibleOnBoard(for: session.id) }
                if !key.isEmpty && (key.contains("/") || boardPrs.isEmpty) { visibleKeys.append(key) }
                for pr in boardPrs { visibleKeys.append(pr.projectKey) }
            }
        }
        if !list {
            for pr in prs where pr.isOpenForBoard {
                let matching = pr.sessions.filter { (base.showEnded || $0.active) && (base.boardComputer.isEmpty || base.boardComputer == $0.machine) }
                if pr.watched && pr.sessions.isEmpty {
                    if base.includesActivity(max(pr.updatedAt, pr.closedAt, pr.mentionedAt), now: now) { visibleKeys.append(pr.projectKey) }
                } else if !matching.isEmpty && (pr.primary || pr.watched) {
                    let prompted = matching.map { $0.active && $0.state == "thinking" ? now : $0.promptAt }.max() ?? 0
                    let activity = prompted > 0 ? prompted : max(pr.updatedAt, pr.closedAt, pr.mentionedAt)
                    if base.includesActivity(activity, now: now) { visibleKeys.append(pr.projectKey) }
                }
            }
        }
        return BoardProjects.options(keys: visibleKeys, selected: preferences.boardProjects, allKeys: allKeys)
    }
}

/// The row under the board's header: three filter chips (age, project, computer) and the View
/// button. Narrow, the chips scroll sideways and View stays at the trailing edge.
struct BoardFilterBar: View {
    @ObservedObject var model: SessionModel
    var list: Bool
    var topline = false
    var wide: Bool
    @Binding var open: Bool
    /// Set when the bar shares its row with the floating toolbar: the chips keep to its left.
    var chipsWidth: CGFloat?
    @State private var content: CGFloat = 0
    @State private var room: CGFloat = 0
    #if targetEnvironment(macCatalyst)
    @State private var projectsOpen = false
    private let showScrollIndicators = true
    #else
    private let showScrollIndicators = false
    #endif
    var body: some View {
        let hours = model.preferences.boardAgeHours, computer = model.preferences.boardComputer
        let projects = model.filterProjects(list: list), projectActive = !model.preferences.boardProjects.isEmpty
        let age = Preferences.ageLabel(hours)
        let projectName = BoardProjects.chipLabel(selected: model.preferences.boardProjects, options: projects)
        let computerName = computer.isEmpty ? "All computers" : computer
        HStack(spacing: 6) {
            ScrollView(.horizontal, showsIndicators: showScrollIndicators) {
                HStack(spacing: 6) {
                    Menu {
                        ForEach(Preferences.ageChoices, id: \.self) { choice in
                            menuChoice(Preferences.ageMenuLabel(choice), selected: hours == choice) { model.preferences.boardAgeHours = choice }
                        }
                    } label: { FilterChip(text: age, dot: Crab.color(Preferences.agePalette(hours))) }
                        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
                        .accessibilityLabel(age).accessibilityIdentifier("Time filter")
                    #if targetEnvironment(macCatalyst)
                    // NSMenu ignores menuActionDismissBehavior(.disabled) on Mac Catalyst,
                    // so use a compact popover to allow toggling multiple projects at once.
                    Button { projectsOpen.toggle() } label: {
                        FilterChip(text: projectName, color: projectActive ? Crab.yellow : Crab.text)
                    }
                        .buttonStyle(.plain)
                        .accessibilityLabel(projectName).accessibilityIdentifier("Project filter")
                        .popover(isPresented: $projectsOpen, attachmentAnchor: .rect(.bounds), arrowEdge: .bottom) {
                            ProjectFilterPopover(model: model, projects: projects, projectActive: projectActive) { projectsOpen = false }
                        }
                    #else
                    Menu {
                        let byProject = model.preferences.grouping == "project"
                        menuChoice("Group by project", selected: byProject) {
                            model.preferences.grouping = model.preferences.grouping == "project" ? "all" : "project"
                        }.menuActionDismissBehavior(.enabled)
                        Divider()
                        menuChoice("All projects", selected: !projectActive) {
                            model.preferences.clearProjects()
                        }.menuActionDismissBehavior(.enabled)
                        if !projects.isEmpty {
                            Divider()
                            ForEach(projects) { project in
                                let on = model.preferences.isProjectSelected(project.key)
                                menuChoice(project.label, selected: on) {
                                    model.preferences.toggleProject(project.key)
                                }.menuActionDismissBehavior(.disabled)
                            }
                        }
                    } label: { FilterChip(text: projectName, color: projectActive ? Crab.yellow : Crab.text) }
                        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
                        .accessibilityLabel(projectName).accessibilityIdentifier("Project filter")
                    #endif
                    Menu {
                        let byComputer = model.preferences.groupByComputer
                        menuChoice("Group by computer", selected: byComputer) {
                            model.preferences.groupByComputer.toggle()
                        }
                        Divider()
                        menuChoice("All computers", selected: computer.isEmpty) {
                            model.preferences.boardComputer = ""
                        }
                        if !model.filterComputers.isEmpty {
                            Divider()
                            ForEach(model.filterComputers, id: \.self) { name in
                                menuChoice(name, selected: computer == name) {
                                    model.preferences.boardComputer = name
                                }
                            }
                        }
                    } label: { FilterChip(text: computerName, color: computer.isEmpty ? Crab.text : Crab.computer(computer)) }
                        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
                        .accessibilityLabel(computerName).accessibilityIdentifier("Computer filter")
                }.onGeometryChange(for: CGFloat.self) { $0.size.width } action: { content = $0 }
            }.scrollBounceBehavior(.basedOnSize, axes: .horizontal).frame(maxWidth: chipsWidth ?? .infinity, alignment: .leading)
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { room = $0 }
                // Chips that run past the edge fade out, to show there is more to scroll to.
                .mask { HStack(spacing: 0) { Color.black; LinearGradient(colors: [.black, content > room + 1 ? .clear : .black], startPoint: .leading, endPoint: .trailing).frame(width: 20) } }
            if chipsWidth != nil { Spacer(minLength: 0) }
            ViewButton(open: open, identifier: "Board view") { open = true }
                .popover(isPresented: $open, attachmentAnchor: .rect(.bounds), arrowEdge: .top) { BoardViewPanel(model: model, list: list, topline: topline, wide: wide).panelPresentation() }
        }.padding(.horizontal, 12).padding(.bottom, chipsWidth == nil ? 12 : 0)
    }
    /// Uses `Toggle` so both iOS menus and Mac Catalyst `NSMenu` draw native checked states.
    private func menuChoice(_ title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Toggle(title, isOn: Binding(get: { selected }, set: { _ in action() }))
    }
}

/// Floating vertical glass pills docked at the trailing edge for wide, short compact screens
/// (closed iPhone Duo ~466×678pt and landscape iPhones). On closed iPhone Duo portrait, sits
/// directly inside iOS 27's 84pt trailing vertical-toolbar gutter underneath the top-right
/// clock/status ring so session rows keep their full 382pt width and full height.
struct BoardRightRail: View {
    @ObservedObject var model: SessionModel
    var list: Bool
    var topline: Bool
    var mode: BoardRightRailMode
    @Binding var viewOpen: Bool
    @Binding var searching: Bool
    @State private var addChoice: AddButton.Choice?
    @State private var accountOpen = false

    static let inlineWidth: CGFloat = 56
    private var pillWidth: CGFloat { mode.usesSystemGutter ? 49 : 46 }
    private var leadingPadding: CGFloat { mode.usesSystemGutter ? 11 : 4 }
    private var trailingPadding: CGFloat {
        switch mode {
        case .systemTrailing(let gutterWidth, _):
            return max(10, gutterWidth - pillWidth - leadingPadding)
        case .inlineTrailing, .none:
            return 6
        }
    }

    private var selectedMode: Int {
        if model.navigation.conductor { return 3 }
        if model.navigation.topline { return 2 }
        return model.navigation.listMode ? 0 : 1
    }

    var body: some View {
        let hours = model.preferences.boardAgeHours
        let computer = model.preferences.boardComputer
        let projects = model.filterProjects(list: list)
        let projectActive = !model.preferences.boardProjects.isEmpty
        let age = Preferences.ageLabel(hours)
        let projectName = BoardProjects.chipLabel(selected: model.preferences.boardProjects, options: projects)
        let computerName = computer.isEmpty ? "All computers" : computer
        let needsCount = buildToplineBands(
            sessions: model.sessions,
            prsBySession: model.ordering.prsBySession,
            preferences: model.preferences,
            query: "",
            now: Int(Date().timeIntervalSince1970)
        ).needsYou.count

        let topPill = VStack(spacing: 2) {
            Menu {
                Button("New session") { addChoice = .session }
                Button("Watch a pull request") { addChoice = .watch }
            } label: {
                railIcon("plus", active: addChoice != nil)
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
            .accessibilityLabel("New session or watch a pull request")
            .accessibilityIdentifier("Add")
            .popover(item: $addChoice, attachmentAnchor: .rect(.bounds), arrowEdge: .trailing) { choice in
                NavigationStack {
                    BoardActionForm(model: model, watch: choice == .watch)
                        .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Done") { addChoice = nil } } }
                }.nativePopover()
            }

            Button {
                withAnimation { searching.toggle() }
            } label: {
                railIcon("magnifyingglass", active: searching)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Search")
            .accessibilityIdentifier("Search")

            railDivider

            Menu {
                ForEach(Preferences.ageChoices, id: \.self) { choice in
                    menuChoice(Preferences.ageMenuLabel(choice), selected: hours == choice) {
                        model.preferences.boardAgeHours = choice
                    }
                }
            } label: {
                VStack(spacing: 3) {
                    Circle()
                        .fill(Crab.color(Preferences.agePalette(hours)))
                        .frame(width: 7, height: 7)
                    Text(age)
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                        .foregroundStyle(Crab.text)
                        .lineLimit(1)
                        .minimumScaleFactor(0.75)
                }
                .frame(width: 38, height: 38)
                .contentShape(Circle())
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
            .accessibilityLabel(age)
            .accessibilityIdentifier("Time filter")

            Menu {
                let byProject = model.preferences.grouping == "project"
                menuChoice("Group by project", selected: byProject) {
                    model.preferences.grouping = model.preferences.grouping == "project" ? "all" : "project"
                }.menuActionDismissBehavior(.enabled)
                Divider()
                menuChoice("All projects", selected: !projectActive) {
                    model.preferences.clearProjects()
                }.menuActionDismissBehavior(.enabled)
                if !projects.isEmpty {
                    Divider()
                    ForEach(projects) { project in
                        let on = model.preferences.isProjectSelected(project.key)
                        menuChoice(project.label, selected: on) {
                            model.preferences.toggleProject(project.key)
                        }.menuActionDismissBehavior(.disabled)
                    }
                }
            } label: {
                railFilterIcon(
                    "folder",
                    label: projectActive ? shortTag(projectName) : "Proj",
                    tint: projectActive ? Crab.yellow : Crab.muted,
                    dot: projectActive ? Crab.yellow : nil
                )
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
            .accessibilityLabel(projectName)
            .accessibilityIdentifier("Project filter")

            Menu {
                let byComputer = model.preferences.groupByComputer
                menuChoice("Group by computer", selected: byComputer) {
                    model.preferences.groupByComputer.toggle()
                }
                Divider()
                menuChoice("All computers", selected: computer.isEmpty) {
                    model.preferences.boardComputer = ""
                }
                if !model.filterComputers.isEmpty {
                    Divider()
                    ForEach(model.filterComputers, id: \.self) { name in
                        menuChoice(name, selected: computer == name) {
                            model.preferences.boardComputer = name
                        }
                    }
                }
            } label: {
                railFilterIcon(
                    "desktopcomputer",
                    label: computer.isEmpty ? "Mac" : shortTag(computer),
                    tint: computer.isEmpty ? Crab.muted : Crab.computer(computer),
                    dot: computer.isEmpty ? nil : Crab.computer(computer)
                )
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
            .accessibilityLabel(computerName)
            .accessibilityIdentifier("Computer filter")

            Button { viewOpen = true } label: {
                railFilterIcon(
                    "slider.horizontal.3",
                    label: "View",
                    tint: viewOpen ? Crab.orange : Crab.muted,
                    dot: nil
                )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("View")
            .accessibilityIdentifier("Board view")
            .popover(isPresented: $viewOpen, attachmentAnchor: .rect(.bounds), arrowEdge: .trailing) {
                BoardViewPanel(model: model, list: list, topline: topline, wide: false).panelPresentation()
            }

            railDivider

            Button { accountOpen = true } label: {
                railIcon("person", active: accountOpen)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Account")
            .accessibilityIdentifier("Account")
            .popover(isPresented: $accountOpen, attachmentAnchor: .rect(.bounds), arrowEdge: .trailing) {
                AccountScreen(model: model).panelPresentation(tall: true)
            }
        }
        .padding(.vertical, 5)
        .frame(width: pillWidth)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: pillWidth / 2, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: pillWidth / 2, style: .continuous)
                .strokeBorder(Color.white.opacity(0.13))
        }
        .shadow(color: .black.opacity(0.32), radius: 10, y: 4)

        VStack(spacing: 8) {
            // Top floating glass pill hugs its content on closed Duo portrait and
            // falls back to scrolling only on very short landscape phone screens.
            ViewThatFits(in: .vertical) {
                topPill
                ScrollView(.vertical, showsIndicators: false) {
                    topPill
                }
            }

            Spacer(minLength: 0)

            // Bottom thumb-zone floating glass pill: board mode switcher.
            VStack(spacing: 2) {
                modeButton("List", icon: "list.bullet", mode: 0)
                modeButton("PRs", icon: "rectangle.split.3x1", mode: 1)
                modeButton("Topline", icon: "sparkles", mode: 2, badge: needsCount)
                modeButton("Conductor", icon: "point.3.connected.trianglepath.dotted", mode: 3)
            }
            .padding(.vertical, 5)
            .frame(width: pillWidth)
            .background(.ultraThinMaterial, in: Capsule())
            .overlay { Capsule().strokeBorder(Color.white.opacity(0.13)) }
            .shadow(color: .black.opacity(0.34), radius: 10, y: 4)
            .layoutPriority(1)
        }
        .padding(.top, mode.usesSystemGutter ? mode.topClearance : 4)
        .padding(.bottom, 8)
        .padding(.leading, leadingPadding)
        .padding(.trailing, trailingPadding)
        .frame(width: mode.railWidth)
        .frame(maxHeight: .infinity)
        #if DEBUG
        .task { if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_OPEN"] == "account" { try? await Task.sleep(for: .seconds(1)); accountOpen = true } }
        #endif
    }

    private var railDivider: some View {
        Capsule()
            .fill(Color.white.opacity(0.10))
            .frame(width: 22, height: 1)
            .padding(.vertical, 2)
    }

    private func railIcon(_ systemName: String, active: Bool) -> some View {
        Image(systemName: systemName)
            .font(.system(size: 15, weight: .medium))
            .foregroundStyle(active ? Crab.orange : Crab.muted)
            .frame(width: 38, height: 32)
            .background(active ? Crab.orange.opacity(0.18) : .clear, in: Circle())
            .contentShape(Circle())
    }

    private func railFilterIcon(_ systemName: String, label: String, tint: Color, dot: Color?) -> some View {
        VStack(spacing: 2) {
            Image(systemName: systemName)
                .font(.system(size: 13.5, weight: .medium))
                .foregroundStyle(tint)
            Text(label)
                .font(.system(size: 8.5, weight: .semibold))
                .foregroundStyle(dot == nil ? Crab.muted : tint)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
        }
        .frame(width: 38, height: 36)
        .background(dot == nil ? .clear : tint.opacity(0.12), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(alignment: .topTrailing) {
            if let dot {
                Circle()
                    .fill(dot)
                    .frame(width: 6, height: 6)
                    .padding(4)
            }
        }
        .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private func modeButton(_ label: String, icon: String, mode: Int, badge: Int = 0) -> some View {
        let active = selectedMode == mode
        return Button {
            let enteringTopline = mode == 2 && selectedMode != 2
            withAnimation(.easeInOut(duration: 0.36)) {
                if mode == 3 {
                    model.navigation.conductor = true
                } else {
                    model.navigation.conductor = false
                    model.navigation.topline = mode == 2
                    if mode == 0 || mode == 1 { model.navigation.listMode = mode == 0 }
                }
            }
            if enteringTopline { Task { await model.refresh() } }
        } label: {
            Image(systemName: icon)
                .font(.system(size: 15, weight: active ? .semibold : .medium))
                .foregroundStyle(active ? Crab.orange : Crab.muted)
                .frame(width: 38, height: 36)
                .background(active ? Crab.orange.opacity(0.20) : .clear, in: Circle())
                .overlay(alignment: .topTrailing) {
                    if badge > 0 && mode == 2 {
                        Text("\(badge)")
                            .font(.system(size: 9.5, weight: .bold))
                            .monospacedDigit()
                            .padding(.horizontal, 4)
                            .frame(minWidth: 15, minHeight: 15)
                            .background(Crab.deepOrange, in: Capsule())
                            .foregroundStyle(Crab.ink)
                            .offset(x: 2, y: -1)
                    }
                }
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityIdentifier(label)
        .accessibilityValue(active ? "Selected" : "")
    }

    private func shortTag(_ value: String) -> String {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.count <= 6 { return trimmed }
        return String(trimmed.prefix(5)) + "…"
    }

    private func menuChoice(_ title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Toggle(title, isOn: Binding(get: { selected }, set: { _ in action() }))
    }
}

#if targetEnvironment(macCatalyst)
private struct ProjectFilterPopover: View {
    @ObservedObject var model: SessionModel
    var projects: [ProjectFilterOption]
    var projectActive: Bool
    var close: () -> Void
    var body: some View {
        let byProject = model.preferences.grouping == "project"
        ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                item("Group by project", checked: byProject) {
                    model.preferences.grouping = byProject ? "all" : "project"
                    close()
                }
                Divider().overlay(Crab.line).padding(.vertical, 4)
                item("All projects", checked: !projectActive) {
                    model.preferences.clearProjects()
                    close()
                }
                if !projects.isEmpty {
                    Divider().overlay(Crab.line).padding(.vertical, 4)
                    ForEach(projects) { project in
                        let on = model.preferences.isProjectSelected(project.key)
                        item(project.label, checked: on) {
                            model.preferences.toggleProject(project.key)
                        }
                    }
                }
            }.padding(6)
        }
        .frame(minWidth: 210, maxWidth: 280, maxHeight: 380)
        .fixedSize(horizontal: false, vertical: projects.count <= 10)
        .background(Crab.panel)
        .presentationCompactAdaptation(.popover)
        .preferredColorScheme(.dark)
    }
    private func item(_ title: String, checked: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: "checkmark")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Crab.text)
                    .frame(width: 14)
                    .opacity(checked ? 1 : 0)
                Text(title).font(.system(size: 13)).foregroundStyle(Crab.text).lineLimit(1)
                Spacer(minLength: 8)
            }
            .padding(.horizontal, 8).padding(.vertical, 5)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(checked ? Crab.orange.opacity(0.14) : .clear, in: RoundedRectangle(cornerRadius: 6))
            .contentShape(RoundedRectangle(cornerRadius: 6))
        }.buttonStyle(.plain).accessibilityAddTraits(checked ? [.isButton, .isSelected] : .isButton)
    }
}
#endif

/// View for the List or the PR board: which sessions, how they are grouped, what a row
/// shows, and its size. Every choice is drawn, and a sample row follows each change.
struct BoardViewPanel: View {
    @ObservedObject var model: SessionModel
    var list: Bool
    var topline = false
    var wide: Bool
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var sample = SampleRow()
    @State private var sampleWidth: CGFloat = 0
    private var set: Preferences.Shown { topline ? .toplineRow : (list ? .listRow : .boardRow) }
    private var change: Animation? { reduceMotion ? nil : .easeInOut(duration: 0.2) }
    static let labels = [
        "recap": "Recap", "sessionTime": "Session time", "thinkingTime": "Thinking time",
        "promptRecency": "Last prompt", "completionRecency": "Last completion",
        "prompts": "Prompts", "completions": "Completions", "tools": "Tools",
        "compactions": "Compactions", "context": "Context", "git": "Git status",
        "changes": "Changes", "flow": "Flow scene",
        "chip": "Identity chip", "title": "Session title", "repo": "Repository",
        "branch": "Branch", "machine": "Computer", "status": "Status", "prs": "Pull requests",
    ]
    var body: some View {
        VStack(spacing: 0) {
        PanelHeader(scope: topline ? "Topline" : (list ? "List" : "PR board")) { dismiss() }
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                PanelSection(title: "Which sessions") {
                    TimeRuler(hours: $model.preferences.boardAgeHours)
                    Text("Projects").font(.system(size: 13)).foregroundStyle(Crab.soft)
                    FlowLayout(spacing: 8) {
                        ToggleChip(label: "All projects", on: model.preferences.boardProjects.isEmpty, identifier: "Project All projects") { model.preferences.clearProjects() }
                        ForEach(model.filterProjects(list: list)) { project in
                            ToggleChip(label: project.label, on: model.preferences.isProjectSelected(project.key), identifier: "Project " + project.label) { model.preferences.toggleProject(project.key) }
                        }
                    }
                    Segments(name: "Computer", options: [("", "All computers")] + model.filterComputers.map { ($0, $0) }, selection: $model.preferences.boardComputer, size: 13, color: { $0.isEmpty ? nil : Crab.computer($0) }, scrolls: true)
                    HStack {
                        Text("Ended sessions").font(.system(size: 15)).foregroundStyle(Crab.text)
                        Spacer()
                        Toggle("Ended sessions", isOn: $model.preferences.showEnded).labelsHidden().toggleStyle(.switch).tint(Crab.cyan)
                    }.frame(minHeight: panelTouch)
                    PanelNote("Time, projects and computer match the chips above. Change them in either place.")
                }
                PanelSection(title: "Group by") {
                    HStack(alignment: .top, spacing: 6) { ForEach(GroupBy.allCases, id: \.self) { group($0) } }.fixedSize(horizontal: false, vertical: true)
                    if list && model.preferences.listGroupBy.byProject {
                        HStack(spacing: 12) {
                            Text("Sort projects").font(.system(size: 13)).foregroundStyle(Crab.soft).fixedSize()
                            Segments(name: "Sort projects", options: [("recent", "Most recent first"), ("alpha", "A to Z")], selection: $model.preferences.order, size: 13)
                        }
                    } else if topline {
                        PanelNote("Needs you stays pinned at the top; grouping applies to Active & recent.")
                    } else if !list {
                        PanelNote("The PR board always groups by time band.")
                    }
                }
                if !list && !topline {
                    PanelSection(title: "Each block starts with") {
                        HStack(alignment: .top, spacing: 10) {
                            PickerTile(label: "The session", selected: model.preferences.boardGrouping == "sessions") { model.preferences.boardGrouping = "sessions" } art: { Thumbnail(thumb: .leadSession, radius: 6) }
                            PickerTile(label: "The pull request", selected: model.preferences.boardGrouping == "prs") { model.preferences.boardGrouping = "prs" } art: { Thumbnail(thumb: .leadPullRequest, radius: 6) }
                        }.fixedSize(horizontal: false, vertical: true)
                    }
                }
                PanelSection(title: topline ? "A Topline row shows" : (list ? "A List row shows" : "A PR board row shows")) {
                    sampleRow
                    FlowLayout(spacing: 8) {
                        ForEach(set.items, id: \.self) { key in
                            ToggleChip(label: Self.labels[key] ?? key, on: model.preferences.shows(key, in: set)) { withAnimation(change) { model.preferences.toggle(key, in: set) } }
                        }
                    }
                    PanelNote(topline ? "List and PR board keep their own sets." : (list ? "The PR board keeps its own set." : "The List keeps its own set."))
                }
                PanelSection(title: "Size and spacing") {
                    HStack(spacing: 8) {
                        TextSizeStepper(name: "Board text size", value: $model.preferences.boardTextSize, range: 10...24)
                        Segments(name: "Row spacing", options: [("compact", "Tight"), ("comfortable", "Normal"), ("relaxed", "Relaxed")], selection: $model.preferences.density)
                    }
                    if list {
                        Text("Columns").font(.system(size: 13)).foregroundStyle(Crab.soft)
                        HStack(spacing: 6) {
                            ForEach(0...4, id: \.self) { count in
                                PickerTile(label: count == 0 ? "Auto" : "\(count)", selected: model.preferences.columns == count, compact: true, identifier: "Columns " + (count == 0 ? "Auto" : "\(count)")) { model.preferences.columns = count } art: { ColumnsArt(count: count).frame(height: 34).padding(.horizontal, 1).padding(.top, 3) }
                            }
                        }
                    }
                    if wide {
                        Text("Session list side").font(.system(size: 13)).foregroundStyle(Crab.soft)
                        HStack(alignment: .top, spacing: 10) {
                            PickerTile(label: "Left", selected: !model.preferences.sidebarRight) { model.preferences.sidebarRight = false } art: { Thumbnail(thumb: .side(right: false), radius: 6) }
                            PickerTile(label: "Right", selected: model.preferences.sidebarRight) { model.preferences.sidebarRight = true } art: { Thumbnail(thumb: .side(right: true), radius: 6) }
                        }
                    }
                }
            }.padding(.horizontal, 16).padding(.top, 4).padding(.bottom, 24)
        }.accessibilityIdentifier("View panel")
        }.background(Crab.panel).foregroundStyle(Crab.text).tint(Crab.cyan)
    }
    private func group(_ choice: GroupBy) -> some View {
        PickerTile(label: choice.label, selected: (list ? model.preferences.listGroupBy : model.preferences.boardGroupBy) == choice, compact: true) {
            if list { model.preferences.listGroupBy = choice } else { model.preferences.boardGroupBy = choice }
        } art: { Thumbnail(thumb: choice.thumb) }
    }
    /// The real row view, on a sample session, with the size, spacing and items chosen here.
    private var sampleRow: some View {
        let spacing = BoardSpacing(density: model.preferences.density), card = RoundedRectangle(cornerRadius: topline ? 8 : 12)
        let flowWidth: CGFloat = model.preferences.shows("flow", in: set) ? max(44, ((sampleWidth > 0 ? sampleWidth : 340) * 0.15).rounded()) : 0
        let sampleSession = sample.session(on: model.ordering.machines.first)
        return Group {
            if topline {
                let entry = ToplineEntry(
                    session: sampleSession,
                    prs: [sample.pullRequest],
                    needsYou: false,
                    rank: 4,
                    activityAt: Int(Date().timeIntervalSince1970) - 1440,
                    text: toplineDisplayText(sampleSession)
                )
                ToplineRow(
                    entry: entry,
                    preferences: model.preferences,
                    showProject: true,
                    showMachine: true,
                    prColumn: false,
                    showMergeColumn: false,
                    sideTimes: false,
                    flowWidth: flowWidth,
                    flowPaused: false,
                    projectOptions: []
                )
                .background(Crab.panel.opacity(0.65), in: card)
                .clipShape(card)
                .overlay { card.strokeBorder(Color.white.opacity(0.07), lineWidth: 0.75) }
                .padding(6)
                .background(Crab.ink, in: RoundedRectangle(cornerRadius: 12))
            } else {
                SessionRow(session: sampleSession, prs: list ? [] : [sample.pullRequest], preferences: model.preferences, list: list, wide: false, flowWidth: flowWidth)
                    .background(list ? Crab.panel : .clear, in: card).clipShape(card).padding(list ? 10 : 6).background(Crab.ink, in: card)
            }
        }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { sampleWidth = $0 }
            .environment(\.boardTextSize, CGFloat(model.preferences.boardTextSize)).environment(\.boardSpacing, spacing)
            .accessibilityElement(children: .combine).accessibilityIdentifier("Sample row")
    }
}

/// A session and its pull request that exist only in the View panel's sample row.
struct SampleRow {
    private let now = Int(Date().timeIntervalSince1970)
    func session(on machine: String?) -> Session {
        Session(["session_id": "sample-row", "title": "Live updates for mobile", "repo_owner": "example", "repo_name": "mobile", "device_name": machine ?? "Demo computer", "state": "complete", "active": true, "branch": "mobile-realtime",
                 "session_mark": ["glyph": "◆", "fg_hex": "#AF87FF", "bg_hex": "#2A2440"], "recap": ["headline": "Stories now arrive live, with a pill for the new ones.", "generated_at": (now - 1440) * 1000],
                 "topline": ["text": "Live updates ready for review on mobile", "kind": "ready", "needs_you": false, "updated_at": now - 1440],
                 "started_at": now - 8040, "prompts_changed_at": now - 1500, "completions_changed_at": now - 1440, "uncommitted": 3, "additions": 212, "deletions": 48,
                 "stats": ["work_seconds": 8040, "thinking_seconds": 2280, "tools": 212, "compressions": 3, "context_used": 186_000, "context_limit": 1_000_000],
                 "flow": ["scene": "train", "seed": 737, "hue": 290.0, "level": 6.0, "waiting": false, "night": false, "tint": "normal", "boost": 0.0]])
    }
    var pullRequest: PullRequest {
        PullRequest(["owner": "example", "repo": "mobile", "number": 2217, "pr": ["title": "Live updates and a new stories pill", "state": "OPEN", "primary": true, "branch": "mobile-realtime", "additions": 9036, "deletions": 117, "checks_total": 4, "checks_pending": 1, "mergeable": "MERGEABLE"]])
    }
}

/// A list column drawn as two rows of cells. Auto shows three dashed columns.
struct ColumnsArt: View {
    var count: Int
    var body: some View {
        Canvas { context, size in
            let columns = count == 0 ? 3 : count, gap: CGFloat = 2
            let width = (size.width - gap * CGFloat(columns - 1)) / CGFloat(columns), height = (size.height - gap) / 2
            for column in 0..<columns { for line in 0..<2 {
                let cell = Path(roundedRect: CGRect(x: CGFloat(column) * (width + gap), y: CGFloat(line) * (height + gap), width: width, height: height).insetBy(dx: 0.5, dy: 0.5), cornerRadius: 2)
                if count > 0 { context.fill(cell, with: .color(Crab.hex("4A5563"))) }
                context.stroke(cell, with: .color(Crab.box), style: StrokeStyle(lineWidth: 1, dash: count == 0 ? [3, 2] : []))
            } }
        }.accessibilityHidden(true)
    }
}

/// The server keeps this choice for the paired device even when the app is closed.
private struct CompletionPicker: View {
    enum Mode: String { case all, phone, off }
    let model: SessionModel
    let sessionID: String
    @State private var mode: Mode?
    @State private var pending: Mode?
    @State private var failed = false
    private var device: String { UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "phone" }
    var body: some View {
        PanelSection(title: "Notify on completion") {
            Segments(name: "Notify on completion", options: [(.all, "Every turn"), (.phone, "This \(device)"), (.off, "Never")],
                     selection: Binding<Mode?>(get: { failed ? mode : pending ?? mode }, set: { next in
                         guard let next, next != mode else { return }
                         pending = next
                         Task { await sync(next) }
                     }), size: 13)
                .disabled(mode == nil || (pending != nil && !failed))
            if failed {
                Button(pending == nil ? "Couldn’t load. Tap to retry." : "Couldn’t save. Tap to retry.") { Task { await sync(pending) } }
                    .font(.system(size: 13)).foregroundStyle(Crab.cyan).frame(minHeight: 44)
            } else if pending != nil || mode == nil {
                HStack { ProgressView().controlSize(.small); PanelNote(pending == nil ? "Loading…" : "Saving…") }
            } else {
                switch mode {
                case .all: PanelNote("Get an alert after each turn in this session, from any device.")
                case .phone: PanelNote("Only for prompts you send from this \(device) in this session.")
                case .off: PanelNote("Completion alerts are off for this session.")
                case nil: EmptyView()
                }
            }
        }.task { await sync() }
    }
    private func sync(_ next: Mode? = nil) async {
        failed = false
        do {
            let response = try await model.boardRequest("/api/mobile/sessions/\(sessionID)/completion", next.map { ["mode": $0.rawValue] })
            guard let saved = Mode(rawValue: response.text("mode")) else { throw URLError(.badServerResponse) }
            mode = saved
            pending = nil
        } catch {
            failed = true
        }
    }
}

/// Session notifications, terminal text and layout, the details drawer and the stats strip.
struct SessionViewPanel: View {
    @ObservedObject var model: SessionModel
    var sessionID: String
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private var change: Animation? { reduceMotion ? nil : .easeInOut(duration: 0.2) }
    static let widgets: [(key: String, label: String, tone: Color)] = [("recap", "Recap", Crab.hex("5f87ff")), ("prs", "Pull requests", Crab.hex("af87ff")), ("commits", "Commits", Crab.hex("ff8700")), ("git", "Git status", Crab.hex("5fff5f")), ("changes", "Changes", Crab.hex("ff87d7")), ("titles", "Titles", Crab.hex("58a6ff")), ("flow", "Flow scene", Crab.hex("d7af5f"))]
    static let stats: [(key: String, text: String, color: Color)] = [("sessionTime", "◉ 2h 14m", Crab.blue), ("thinkingTime", "◐ 38m", Crab.mint), ("prompts", "⟩ 14", Crab.orange), ("completions", "⋖ 13", Crab.deepOrange), ("tools", "⚒ 212", Crab.orange), ("compactions", "⊜ 3", Crab.purple), ("context", "◔ 186k / 1M · 19%", Crab.title)]
    var body: some View {
        let size = CGFloat(model.preferences.fontSize)
        NavigationStack {
            VStack(spacing: 0) {
            PanelHeader(title: "Session settings") { dismiss() }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    #if !targetEnvironment(macCatalyst)
                    CompletionPicker(model: model, sessionID: sessionID).id(sessionID)
                    #endif
                    PanelSection(title: "Terminal text") {
                        (Text("● ").foregroundColor(Crab.mint) + Text("Read SettingsMenu.swift\nMapped every setting on the screen."))
                            .font(.system(size: size, design: .monospaced)).lineSpacing(max(0, size * (CGFloat(model.preferences.lineSpacing) / 100 - 1.2))).foregroundStyle(Crab.soft)
                            .lineLimit(model.preferences.wrap ? 4 : 2).fixedSize(horizontal: !model.preferences.wrap, vertical: true)
                            .padding(.horizontal, 12).padding(.vertical, 10).frame(maxWidth: .infinity, alignment: .leading).background(Crab.well).clipShape(RoundedRectangle(cornerRadius: 10))
                            .accessibilityElement(children: .ignore).accessibilityLabel("Sample terminal text").accessibilityIdentifier("Sample terminal text")
                        HStack(spacing: 8) {
                            TextSizeStepper(name: "Terminal text size", value: $model.preferences.fontSize, range: 9...24)
                            Segments(name: "Line spacing", options: [(120, "Tight"), (145, "Normal"), (170, "Relaxed")], selection: $model.preferences.lineSpacing)
                        }
                        QuestionTextSizePicker(size: $model.preferences.questionTextSize)
                    }
                    PanelSection(title: "Long lines") {
                        HStack(alignment: .top, spacing: 10) {
                            PickerTile(label: "Wrap", caption: "Continue on the next line", selected: model.preferences.wrap) { model.preferences.wrap = true } art: { Thumbnail(thumb: .wrap, radius: 6) }
                            PickerTile(label: "Scroll sideways", caption: "Keep each line whole", selected: !model.preferences.wrap) { model.preferences.wrap = false } art: { Thumbnail(thumb: .scroll, radius: 6) }
                        }.fixedSize(horizontal: false, vertical: true)
                    }
                    PanelSection(title: "Terminal height") {
                        Segments(name: "Terminal height", options: [(0, "Fill"), (250, "Short"), (350, "Medium"), (500, "Tall"), (700, "Tallest")], selection: $model.preferences.terminalHeight.animation(change))
                        HStack(alignment: .top, spacing: 14) {
                            MiniScreen(terminal: model.preferences.terminalHeight, drawer: model.preferences.widgets ? Self.widgets.filter { model.preferences.visible($0.key) }.map(\.tone) : [])
                            VStack(alignment: .leading, spacing: 8) {
                                Text("Details drawer under the terminal").font(.system(size: 13)).foregroundStyle(Crab.soft).fixedSize(horizontal: false, vertical: true)
                                Segments(name: "Details drawer", options: [(true, "Open"), (false, "Tucked away")], selection: $model.preferences.widgets.animation(change), size: 13)
                                PanelNote("The small screen redraws as you choose a height and what the drawer holds.")
                            }
                        }
                    }
                    PanelSection(title: "In the drawer") {
                        FlowLayout(spacing: 8) {
                            ForEach(Self.widgets, id: \.key) { widget in
                                ToggleChip(label: widget.label, on: model.preferences.visible(widget.key), tone: widget.tone) { withAnimation(change) { model.preferences.toggle(widget.key) } }
                            }
                        }
                    }
                    PanelSection(title: "The stats strip shows") {
                        #if targetEnvironment(macCatalyst)
                        let showStripIndicators = true
                        #else
                        let showStripIndicators = false
                        #endif
                        ScrollView(.horizontal, showsIndicators: showStripIndicators) {
                            HStack(spacing: 10) {
                                Text("✓").foregroundStyle(Crab.purple)
                                ForEach(Self.stats.filter { model.preferences.shows($0.key, in: .sessionStats) }, id: \.key) { Text($0.text).foregroundStyle($0.color) }
                            }.font(.system(size: 11, design: .monospaced)).lineLimit(1).fixedSize().padding(.horizontal, 12).frame(minHeight: 34)
                        }.scrollBounceBehavior(.basedOnSize, axes: .horizontal).background(Crab.ink, in: RoundedRectangle(cornerRadius: 10)).accessibilityElement(children: .ignore).accessibilityLabel("Sample stats strip").accessibilityIdentifier("Sample stats strip")
                        FlowLayout(spacing: 8) {
                            ForEach(Preferences.Shown.sessionStats.items, id: \.self) { key in
                                ToggleChip(label: BoardViewPanel.labels[key] ?? key, on: model.preferences.shows(key, in: .sessionStats)) { withAnimation(change) { model.preferences.toggle(key, in: .sessionStats) } }
                            }
                        }
                    }
                    NavigationLink { VoiceTranscripts(model: model, sessionID: sessionID) } label: {
                        HStack { Text("Voice transcripts for this session").font(.system(size: 15)).foregroundStyle(Crab.text); Spacer(); Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Crab.dim) }
                            .frame(minHeight: 48).padding(.top, 6).contentShape(Rectangle()).overlay(alignment: .top) { Crab.line.frame(height: 1) }
                    }.buttonStyle(.plain)
                }.padding(.horizontal, 16).padding(.top, 4).padding(.bottom, 24)
            }.accessibilityIdentifier("View panel")
            }.background(Crab.panel).foregroundStyle(Crab.text)
                .navigationTitle("Session settings").navigationBarTitleDisplayMode(.inline).toolbar(.hidden, for: .navigationBar)
        }.tint(Crab.cyan)
    }
}

/// The session screen in miniature: header, terminal, the drawer's widgets, the stats
/// strip and the message box. It follows the height and drawer choices beside it.
struct MiniScreen: View {
    /// The saved terminal height in points; 0 fills the space.
    var terminal: Int
    /// One colour per widget the open drawer holds.
    var drawer: [Color]
    private let lines: [(CGFloat, String)] = [(0.82, "6B7684"), (0.58, "5fff5f"), (0.9, "6B7684"), (0.44, "6B7684"), (0.72, "d7af5f"), (0.86, "6B7684"), (0.36, "6B7684"), (0.66, "5fff5f"), (0.8, "6B7684"), (0.52, "6B7684"), (0.74, "6B7684"), (0.4, "d7af5f"), (0.88, "6B7684"), (0.6, "6B7684")]
    private let widths: [CGFloat] = [0.6, 0.76, 0.52, 0.48, 0.66, 0.56, 0.4]
    var body: some View {
        // The drawing is 150 points tall for a screen of about 700.
        let room: CGFloat = 108, drawerHeight = drawer.isEmpty ? 0 : CGFloat(drawer.count) * 7 + 6
        let height = terminal == 0 ? room - drawerHeight : min(CGFloat(terminal) * 0.12, room - drawerHeight)
        VStack(spacing: 0) {
            Crab.ink.frame(height: 14)
            VStack(alignment: .leading, spacing: 4) {
                ForEach(lines.indices, id: \.self) { index in Crab.hex(lines[index].1).frame(width: 90 * lines[index].0, height: 2) }
            }.padding(.horizontal, 7).padding(.top, 6).frame(width: 104, height: height, alignment: .topLeading).clipped()
            Crab.ink.frame(maxHeight: .infinity)
            if !drawer.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(drawer.indices, id: \.self) { index in Capsule().fill(drawer[index]).frame(width: 90 * widths[index % widths.count], height: 3) }
                }.padding(.horizontal, 7).padding(.vertical, 5).frame(maxWidth: .infinity, alignment: .leading).background(Crab.tile).overlay(alignment: .top) { Crab.line.frame(height: 1) }
            }
            Crab.panel.frame(height: 12).overlay(alignment: .top) { Crab.line.frame(height: 1) }
            Crab.ink.frame(height: 16).overlay(alignment: .top) { Crab.line.frame(height: 1) }
        }.frame(width: 104, height: 150).background(Crab.well).clipShape(RoundedRectangle(cornerRadius: 12)).overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Crab.track) }
            .accessibilityElement(children: .ignore).accessibilityLabel("Drawing of the session screen").accessibilityIdentifier("Session screen drawing")
    }
}
