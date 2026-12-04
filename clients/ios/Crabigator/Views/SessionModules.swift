import SwiftUI

struct ModuleChange {
    var name: String, kind: String
    var additions: Int, deletions: Int
    init(_ json: JSON, nameKey: String, kindKey: String) {
        name = json.text(nameKey); kind = json.text(kindKey)
        additions = json.int("additions"); deletions = json.int("deletions")
    }
}

struct TitleTimelineEntry: Equatable {
    var isTopline: Bool
    var text: String
    var timestamp: Int
}

struct SessionModuleData {
    var recap: String, bullets: [String], recapAt: Int, history: [JSON]
    var branch: String, files: [ModuleChange], changes: [ModuleChange], commits: [JSON]
    var titleTimeline: [TitleTimelineEntry], titleCount: Int, toplineCount: Int
    var stats: JSON
    /// The desktop's flow scene and dials ("flow" event); nil until it sends one.
    var flow: JSON?
    var gitLoaded: Bool
    init(session: Session, details: [String: JSON]) {
        history = (details["recap_history"]?.array("history") ?? []).filter { !recapHeadline($0.text("headline")).isEmpty }
        let incoming = details["recap"]?["latest"] as? JSON ?? [:]
        let latest = !recapHeadline(incoming.text("headline")).isEmpty ? incoming : history.last ?? [:]
        recap = recapHeadline(latest.text("headline", session.recap))
        bullets = latest["bullets"] as? [String] ?? []
        recapAt = latest.isEmpty ? session.recapAt : latest.int("generated_at") / 1000
        let git = details["git"] ?? [:]
        gitLoaded = git["files"] != nil && (git["is_repo"] as? Bool ?? true)
        branch = git.text("branch", session.branch)
        files = git.array("files").map { ModuleChange($0, nameKey: "path", kindKey: "status") }
        changes = (details["changes"]?.array("by_language") ?? []).flatMap { $0.array("changes") }.map { ModuleChange($0, nameKey: "name", kindKey: "kind") }
        commits = details["commit_history"].map { Array($0.array("history").reversed()) } ?? git.array("recent_commits")
        let rawTitles = details["title_history"]?["history"] as? [String] ?? []
        let rawTitleTimes = (details["title_history"]?["timestamps"] as? [Any] ?? []).map { ($0 as? NSNumber)?.intValue ?? 0 }
        let rawToplines = details["topline_history"]?.array("history") ?? []
        var merged: [(entry: TitleTimelineEntry, order: Int)] = []
        var titlesSeen = 0
        for (idx, raw) in rawTitles.enumerated() {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { continue }
            let ts = idx < rawTitleTimes.count ? max(0, rawTitleTimes[idx]) : 0
            merged.append((TitleTimelineEntry(isTopline: false, text: trimmed, timestamp: ts), idx))
            titlesSeen += 1
        }
        var toplinesSeen = 0
        for (idx, raw) in rawToplines.enumerated() {
            let trimmed = raw.text("text").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { continue }
            merged.append((TitleTimelineEntry(isTopline: true, text: trimmed, timestamp: max(0, raw.int("updated_at"))), rawTitles.count + idx))
            toplinesSeen += 1
        }
        merged.sort { a, b in
            if a.entry.timestamp != b.entry.timestamp { return a.entry.timestamp > b.entry.timestamp }
            return a.order > b.order
        }
        titleTimeline = merged.map(\.entry)
        titleCount = titlesSeen
        toplineCount = toplinesSeen
        stats = details["stats"] ?? [:]
        flow = details["flow"].flatMap { $0.text("scene").isEmpty ? nil : $0 }
    }
}

struct ModuleSummary {
    var prLabel: String?, fileCount: Int?, additions: Int?, deletions: Int?
    init(data: SessionModuleData, prs: [PullRequest], prefs: Preferences) {
        if prefs.visible("prs"), let pr = prs.first(where: { $0.primary }) ?? prs.first {
            prLabel = "PR #\(pr.number)" + (prs.count > 1 ? " +\(prs.count - 1)" : "")
        }
        if prefs.visible("git") && data.gitLoaded {
            fileCount = data.files.count
            if !data.files.isEmpty {
                additions = data.files.reduce(0) { $0 + $1.additions }
                deletions = data.files.reduce(0) { $0 + $1.deletions }
            }
        }
    }
    var isEmpty: Bool { prLabel == nil && fileCount == nil }
    var label: String {
        [prLabel, fileCount.map { "\($0) changed file\($0 == 1 ? "" : "s")" },
         additions.map { "\($0) additions" }, deletions.map { "\($0) deletions" }].compactMap { $0 }.joined(separator: ", ")
    }
}

struct ModuleContentHeight: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

/// A compact footer. Only the opened sections consume more than a single row.
struct SessionModules: View {
    var session: Session, data: SessionModuleData, prefs: Preferences, prs: [PullRequest]
    var revealed = true
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var expanded: Set<String> = []
    @State private var width: CGFloat = 0
    private let line = Color.white.opacity(0.07)
    /// The session's flow scene sits at the right of the modules, as in the terminal.
    private var flow: JSON? { prefs.visible("flow") ? data.flow : nil }
    private var flowWidth: CGFloat { min(220, width * 0.36) }
    var body: some View {
        VStack(spacing: 0) {
        ScrollView {
            VStack(spacing: 0) {
                if prefs.visible("recap") && !data.recap.isEmpty { recap }
                if prefs.visible("prs") && !prs.isEmpty { pullRequests }
                if prefs.visible("git") && (!data.branch.isEmpty || !data.files.isEmpty) {
                    section("git", title: "Git", summary: data.branch, suffix: data.files.isEmpty ? "Clean" : "\(data.files.count) file\(data.files.count == 1 ? "" : "s")", color: Crab.mint) {
                        if data.files.isEmpty { detailText("Working tree clean") }
                        else { changeRows(data.files) }
                    }
                }
                if prefs.visible("changes") && !data.changes.isEmpty {
                    section("changes", title: "Changes", summary: "\(data.changes.count) symbol\(data.changes.count == 1 ? "" : "s")", color: Crab.orange) { changeRows(data.changes) }
                }
                if prefs.visible("commits") && !data.commits.isEmpty {
                    section("commits", title: "Commits", summary: data.commits.first?.text("subject") ?? "", suffix: "\(data.commits.count)", updatedAt: data.commits.map { $0.int("timestamp") }.max() ?? 0, color: Crab.muted) {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(Array(data.commits.enumerated()), id: \.offset) { _, commit in
                                HStack(alignment: .firstTextBaseline, spacing: 8) {
                                    commitText(commit)
                                        .fixedSize(horizontal: false, vertical: true)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                    ModuleAge(timestamp: commit.int("timestamp"))
                                }.font(.system(size: 11, design: .monospaced))
                            }
                        }.textSelection(.enabled).padding(.horizontal, 12).padding(.bottom, 10)
                    }
                }
                if prefs.visible("titles") && (data.toplineCount > 0 || data.titleCount > 1) {
                    titlesSection
                }
            }.frame(minHeight: flow == nil ? 0 : 44, alignment: .top)
                .padding(.trailing, flow == nil ? 0 : flowWidth)
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
                .fixedSize(horizontal: false, vertical: true)
                .background(GeometryReader { proxy in Color.clear.preference(key: ModuleContentHeight.self, value: proxy.size.height) })
        }.overlay(alignment: .trailing) {
            // Outside the scroll view: the scene fills the drawer as it shows and never scrolls.
            if let flow {
                FlowView(event: flow).frame(width: flowWidth).frame(maxHeight: .infinity)
                    .overlay(alignment: .leading) { Rectangle().fill(line).frame(width: 0.5) }
            }
        }
        }.background(Crab.panel).accessibilityIdentifier("Session modules")
    }
    private var recap: some View {
        section("recap", title: "Recap", summary: data.recap, updatedAt: data.recapAt, color: Crab.cyan) {
            VStack(alignment: .leading, spacing: 8) {
                Text(data.recap).foregroundStyle(.primary).font(.system(size: 13))
                ForEach(Array(data.bullets.enumerated()), id: \.offset) { _, bullet in
                    HStack(alignment: .top, spacing: 8) { Text("·").foregroundStyle(Crab.cyan); Text(bullet).foregroundStyle(.secondary) }.font(.system(size: 12))
                }
                if data.history.count > 1 {
                    ForEach(Array(data.history.dropLast().reversed().enumerated()), id: \.offset) { _, previous in
                        Divider().overlay(line)
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(previous.text("headline")).font(.system(size: 12)).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading)
                            ModuleAge(timestamp: previous.int("generated_at") / 1000)
                        }
                    }
                }
            }.textSelection(.enabled).padding(.horizontal, 12).padding(.bottom, 12)
        }
    }
    private var pullRequests: some View {
        section("prs", title: "Pull requests", summary: ["\(prs.count) PR\(prs.count == 1 ? "" : "s")", prSummary].filter { !$0.isEmpty }.joined(separator: " · "), updatedAt: prs.map(\.updatedAt).max() ?? 0, color: Crab.purple) {
            VStack(spacing: 6) {
                ForEach(prs) { pr in
                    if let url = URL(string: pr.url), url.scheme == "https" {
                        Link(destination: url) { ModulePRRow(pr: pr) }.buttonStyle(.plain)
                            .accessibilityLabel("Open \(pr.repo)#\(pr.number) on GitHub: \(pr.title), \(pr.state.lowercased())")
                    } else { ModulePRRow(pr: pr) }
                }
            }.padding(.horizontal, 10).padding(.bottom, 10)
        }
    }
    private var titlesSection: some View {
        let newest = data.titleTimeline.first
        let suffix: String = {
            switch (data.titleCount, data.toplineCount) {
            case (let t, let tl) where t > 0 && tl > 0: return "\(t)t · \(tl)tl"
            case (let t, 0): return "\(t)"
            case (0, let tl): return "\(tl)"
            default: return ""
            }
        }()
        return section("titles", title: "Titles", summary: newest?.text ?? "", suffix: suffix, updatedAt: newest?.timestamp ?? 0, color: Crab.title) {
            VStack(alignment: .leading, spacing: 7) {
                if data.titleCount > 0 && data.toplineCount > 0 {
                    HStack(spacing: 6) {
                        Text("\(data.titleCount) \(data.titleCount == 1 ? "title" : "titles")").foregroundStyle(Crab.title)
                        Text("·").foregroundStyle(Crab.muted)
                        Text("\(data.toplineCount) \(data.toplineCount == 1 ? "topline" : "toplines")").foregroundStyle(Crab.yellow)
                    }.font(.system(size: 10, weight: .medium))
                }
                ForEach(Array(data.titleTimeline.prefix(40).enumerated()), id: \.offset) { _, item in
                    let color = item.isTopline ? Crab.yellow : Crab.title
                    HStack(alignment: .firstTextBaseline, spacing: 7) {
                        Text(item.isTopline ? "✦" : "·").foregroundStyle(color).frame(width: 10, alignment: .center)
                        Text(item.text).foregroundStyle(color).frame(maxWidth: .infinity, alignment: .leading)
                        ModuleAge(timestamp: item.timestamp)
                    }.font(.system(size: 12))
                }
            }.textSelection(.enabled).padding(.horizontal, 12).padding(.bottom, 10)
        }
    }
    private var prSummary: String {
        let open = prs.filter { $0.state == "OPEN" }.count
        let merged = prs.filter { $0.state == "MERGED" }.count
        return [open > 0 ? "\(open) open" : "", merged > 0 ? "\(merged) merged" : ""].filter { !$0.isEmpty }.joined(separator: " · ")
    }
    private func section<Content: View>(_ key: String, title: String, summary: String, suffix: String = "", updatedAt: Int = 0, color: Color, @ViewBuilder content: () -> Content) -> some View {
        VStack(spacing: 0) {
            TimelineView(.periodic(from: .now, by: 30)) { time in
                let age = updatedAt > 0 ? ageText(updatedAt, now: Int(time.date.timeIntervalSince1970)) : ""
            Button {
                withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.25)) {
                    if expanded.contains(key) { expanded.remove(key) } else { expanded.insert(key) }
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "chevron.right").font(.system(size: 9, weight: .semibold)).frame(width: 10)
                        .rotationEffect(.degrees(expanded.contains(key) ? 90 : 0))
                    Text(title).font(.system(size: 11, weight: .semibold)).fixedSize()
                    Text(summary).font(.system(size: 12)).foregroundStyle(Crab.muted).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                    if !suffix.isEmpty { Text(suffix).font(.system(size: 10)).foregroundStyle(Crab.muted).lineLimit(1).fixedSize() }
                    if !age.isEmpty { Text(age).font(.system(size: 10)).monospacedDigit().foregroundStyle(Crab.muted).fixedSize() }
                }.foregroundStyle(color).padding(.horizontal, 10).frame(minHeight: 44).contentShape(Rectangle())
            }.buttonStyle(.plain).accessibilityLabel(age.isEmpty ? title : "\(title), updated \(age)").accessibilityValue(expanded.contains(key) ? "Expanded" : "Collapsed").accessibilityIdentifier("module-" + key)
            }
            if expanded.contains(key) { content().transition(.opacity) }
            Rectangle().fill(line).frame(height: 0.5)
        }.clipped()
            .opacity(revealed ? 1 : 0)
            .scaleEffect(revealed ? 1 : 0.96, anchor: .bottom)
            .offset(y: revealed ? 0 : 14)
            .animation(reduceMotion ? nil : revealed
                ? .spring(response: 0.36, dampingFraction: 0.76).delay(Double(5 - moduleIndex(key)) * 0.035)
                : .easeIn(duration: 0.14).delay(Double(moduleIndex(key)) * 0.016), value: revealed)
    }
    private func moduleIndex(_ key: String) -> Int {
        ["recap", "prs", "git", "changes", "commits", "titles"].firstIndex(of: key) ?? 0
    }
    private func detailText(_ text: String) -> some View { Text(text).font(.system(size: 12)).foregroundStyle(Crab.muted).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 12).padding(.bottom, 10) }
    private func commitText(_ commit: JSON) -> Text {
        let hash = commit.text("short_hash")
        let subject = commit.text("subject")
        if hash.isEmpty { return Text(subject).foregroundStyle(.secondary) }
        if subject.isEmpty { return Text(hash).foregroundStyle(Crab.orange) }
        return Text("\(Text(hash).foregroundStyle(Crab.orange)) \(Text(subject).foregroundStyle(.secondary))")
    }
    private func changeRows(_ rows: [ModuleChange]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(row.kind).font(.system(size: 10, design: .monospaced)).foregroundStyle(row.kind == "D" ? Crab.red : Crab.orange)
                    Text(row.name).font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading)
                    ModuleDiff(additions: row.additions, deletions: row.deletions)
                }
            }
        }.textSelection(.enabled).padding(.horizontal, 12).padding(.bottom, 10)
    }
}

/// Ages tick even when a completed session sends no more events.
private struct ModuleAge: View {
    var timestamp: Int
    var body: some View {
        if timestamp > 0 {
            TimelineView(.periodic(from: .now, by: 30)) { time in
                Text(ageText(timestamp, now: Int(time.date.timeIntervalSince1970)))
                    .font(.system(size: 10)).monospacedDigit().foregroundStyle(Crab.muted).fixedSize()
            }
        }
    }
}

/// The permanent handle for the drawer. Metrics can still scroll horizontally;
/// a tap anywhere on the bar opens or closes the modules.
struct SessionSummaryBar: View {
    var session: Session, data: SessionModuleData, prefs: Preferences, expanded: Bool
    var prs: [PullRequest]
    var toggle: () -> Void
    private var stats: JSON { data.stats }
    private var modules: ModuleSummary { ModuleSummary(data: data, prs: prs, prefs: prefs) }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { time in
        let now = Int(time.date.timeIntervalSince1970)
        HStack(spacing: 0) {
            IdentityChip(session: session).padding(.leading, 6)
            ViewThatFits(in: .horizontal) {
                if !modules.isEmpty {
                    HStack(spacing: 0) {
                        metricRow(now, agoKeys: ["prompts", "completions"]).fixedSize()
                        Spacer(minLength: 12)
                        modulePreview.padding(.trailing, 8).fixedSize()
                    }
                }
                metricStrip(now)
            }.frame(maxWidth: .infinity, alignment: .leading)
            Image(systemName: "chevron.up")
                .font(.system(size: 12, weight: .semibold)).foregroundStyle(Crab.orange)
                .rotationEffect(.degrees(expanded ? 180 : 0))
                .frame(width: 44, height: 44)
                .background(Crab.orange.opacity(expanded ? 0.08 : 0.03))
                .animation(reduceMotion ? nil : .spring(response: 0.32, dampingFraction: 0.75), value: expanded)
                .accessibilityHidden(true)
        }.frame(height: 44).background(Crab.panel)
            .overlay(alignment: .top) { Color.white.opacity(0.09).frame(height: 0.5) }
            .contentShape(Rectangle()).onTapGesture(perform: toggle)
            .accessibilityElement(children: .combine).accessibilityAddTraits(.isButton)
            .accessibilityLabel(summaryLabel(now))
            .accessibilityValue(expanded ? "Expanded" : "Collapsed")
            .accessibilityHint(expanded ? "Hide session modules" : "Show session modules")
            .accessibilityAction { toggle() }.accessibilityIdentifier("session-summary")
        }
    }
    private func summaryLabel(_ now: Int) -> String {
        let descriptions = metrics(now).map { metric in
            let age = metric.age.isEmpty ? "" : ", " + metric.age
            return metric.label + ": " + metric.value + age
        }
        return "Session summary. " + SessionStatus(session: session).label + ". " + (descriptions + [modules.label]).filter { !$0.isEmpty }.joined(separator: ", ")
    }
    private var modulePreview: some View {
        HStack(spacing: 8) {
            if let pr = modules.prLabel { Text(pr).foregroundStyle(Crab.purple) }
            if let count = modules.fileCount {
                if modules.prLabel != nil { Text("·").foregroundStyle(Crab.muted) }
                Text("\(count) file\(count == 1 ? "" : "s")").foregroundStyle(Crab.muted)
                if modules.additions != nil {
                    Text("·").foregroundStyle(Crab.muted)
                    ModuleDiff(additions: modules.additions, deletions: modules.deletions)
                }
            }
        }.font(.system(size: 11, design: .monospaced)).lineLimit(1)
            .accessibilityElement(children: .combine).accessibilityIdentifier("module-summary-preview")
    }
    private func metrics(_ now: Int) -> [(key: String, symbol: String, value: String, label: String, color: Color, age: String)] {
        [
            ("sessionTime", "◉", durationText(stats["work_seconds"] as? Int ?? session.workSeconds), "Session time", Crab.blue, ""),
            ("thinkingTime", "◐", durationText(stats["thinking_seconds"] as? Int ?? session.thinkingSeconds), "Thinking time", Crab.mint, ""),
            ("prompts", "⟩", stats["prompts"].map { String(describing: $0) } ?? "—", "Prompts", Crab.orange, ageText(stats.int("prompts_changed_at", session.promptAt), now: now)),
            ("completions", "⋖", stats["completions"].map { String(describing: $0) } ?? "—", "Completions", Crab.deepOrange, ageText(stats.int("completions_changed_at", session.completionAt), now: now)),
            ("tools", "⚒", stats["tools"].map { String(describing: $0) } ?? session.tools.map(String.init) ?? "—", "Tools", Crab.orange, ""),
            ("compactions", "⊜", stats["compressions"].map { String(describing: $0) } ?? session.compactions.map(String.init) ?? "—", "Compactions", Crab.purple, ""),
            ("context", "◔", context?.label ?? "—", "Context", contextColor, "")
        ].filter { prefs.shows($0.0, in: .sessionStats) }
    }
    private var context: ContextUsage? { ContextUsage(stats) }
    private var contextColor: Color { Crab.color(context?.palette ?? 75) }
    private func recentAgeKeys(_ now: Int) -> Set<String> {
        let candidates = [
            ("completions", stats.int("completions_changed_at", session.completionAt)),
            ("prompts", stats.int("prompts_changed_at", session.promptAt))
        ].filter { prefs.shows($0.0, in: .sessionStats) && ageText($0.1, now: now).hasSuffix(" ago") }
        guard let newest = candidates.sorted(by: { $0.1 > $1.1 }).first else { return [] }
        return [newest.0]
    }
    private func metricStrip(_ now: Int) -> some View {
        ViewThatFits(in: .horizontal) {
            metricRow(now, agoKeys: ["prompts", "completions"]).fixedSize()
            metricRow(now, agoKeys: recentAgeKeys(now)).fixedSize()
            ScrollView(.horizontal, showsIndicators: false) {
                metricRow(now, agoKeys: [])
            }
        }.frame(maxWidth: .infinity, alignment: .leading).frame(height: 44)
    }
    private func metricRow(_ now: Int, agoKeys: Set<String>) -> some View {
        HStack(spacing: 10) {
            SessionStatus(session: session)
            ForEach(metrics(now), id: \.key) { metric in
                stat(metric.symbol, value: metric.value, label: metric.label, color: metric.color, age: metric.age, compact: !agoKeys.contains(metric.key))
            }
        }.padding(.horizontal, 8).frame(height: 44)
    }
    private func stat(_ symbol: String, value: String, label: String, color: Color, age: String, compact: Bool) -> some View {
        HStack(spacing: 4) {
            Text(symbol).foregroundStyle(color)
            Text(value).foregroundStyle(age.isEmpty ? color : Crab.title)
            if !age.isEmpty { Text(compact && age.hasSuffix(" ago") ? String(age.dropLast(4)) : age).foregroundStyle(color) }
        }.font(.system(size: 11, design: .monospaced)).lineLimit(1).fixedSize().accessibilityElement(children: .ignore).accessibilityLabel(label + ": " + value + (age.isEmpty ? "" : ", " + age))
    }
}

private struct ModuleDiff: View {
    var additions: Int?, deletions: Int?
    var body: some View {
        HStack(spacing: 5) {
            if let additions { Text("+\(additions)").foregroundStyle(Crab.mint) }
            if let deletions { Text("−\(deletions)").foregroundStyle(Crab.red) }
        }.font(.system(size: 10, design: .monospaced)).fixedSize()
    }
}
private struct ModulePRRow: View {
    var pr: PullRequest
    var stateColor: Color { pr.state == "MERGED" ? Crab.purple : pr.state == "CLOSED" ? Crab.red : pr.draft ? Crab.muted : Crab.mint }
    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 8) {
                Text((pr.primary ? "★ " : "") + (pr.repo.split(separator: "/").last.map(String.init) ?? pr.repo) + " #\(pr.number)").font(.system(size: 12, weight: .semibold)).foregroundStyle(Crab.purple).lineLimit(1)
                Spacer(minLength: 4)
                Text(pr.draft ? "draft" : pr.state.lowercased()).font(.system(size: 10, weight: .medium)).foregroundStyle(stateColor).padding(.horizontal, 5).padding(.vertical, 2).background(stateColor.opacity(0.08), in: RoundedRectangle(cornerRadius: 3)).overlay(RoundedRectangle(cornerRadius: 3).stroke(stateColor.opacity(0.5), lineWidth: 0.5))
            }
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(pr.title).font(.system(size: 12)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
                ModuleAge(timestamp: pr.updatedAt)
            }
            HStack(spacing: 8) {
                if !pr.branch.isEmpty { Text("⑂ " + pr.branch).lineLimit(1).truncationMode(.middle).frame(maxWidth: .infinity, alignment: .leading) }
                ModuleDiff(additions: pr.additions, deletions: pr.deletions)
                if !pr.checks.isEmpty { Text(pr.checks).foregroundStyle(pr.checksFailed > 0 ? Crab.red : pr.checksPending > 0 ? Crab.yellow : Crab.mint).fixedSize() }
            }.font(.system(size: 10)).foregroundStyle(Crab.muted)
        }.padding(.horizontal, 10).padding(.vertical, 9).background(Color.white.opacity(0.025), in: RoundedRectangle(cornerRadius: 5))
            .overlay(alignment: .leading) { RoundedRectangle(cornerRadius: 1).fill(Crab.purple.opacity(0.6)).frame(width: 2) }
            .overlay(RoundedRectangle(cornerRadius: 5).stroke(Color.white.opacity(0.08), lineWidth: 0.5))
    }
}

#if DEBUG
/// Local, read-only content for checking phone and tablet module layouts.
struct SessionModulesFixture: View {
    @State private var narrow = false
    @StateObject private var model: SessionModel = {
        let model = SessionModel(); model.preferences = Preferences(); return model
    }()
    @StateObject private var stream: SessionStream = {
        let stream = SessionStream()
        stream.selected = Session(["id": "module-layout", "title": "Internationalize Turn Touch", "device_name": "Studio", "state": "complete", "branch": "codex/localization", "active": true, "session_mark": ["glyph": "ᛝ", "fg_hex": "#5FD7FF", "bg_hex": "#17333D"]])
        stream.screenLoaded = true; stream.historyLoaded = true; stream.connected = true
        stream.screen = "Added language selection on all three platforms.\n\n  ✓ iOS build passed\n  ✓ Android tests passed\n  ✓ Mac build passed\n\nThe pull requests are ready for review.\n\n› Ask Codex to do anything"
        let now = Int(Date().timeIntervalSince1970)
        stream.details = [
            "stats": ["work_seconds": 17160, "thinking_seconds": 9120, "prompts": 56, "completions": 26, "prompts_changed_at": now - 180, "completions_changed_at": now - 120, "tools": 24],
            "flow": ["type": "flow", "scene": "train", "seed": 737, "hue": 210.0, "level": 6.0, "waiting": false, "night": false, "tint": "normal", "boost": 0.0],
            "recap": ["latest": ["headline": "Added localization and language selection", "generated_at": (now - 420) * 1000, "bullets": ["Translated the app into 21 languages.", "Added native language selection on each platform."]]],
            "git": ["branch": "codex/localization", "files": [["path": "Settings/LanguagePicker.swift", "status": "M", "additions": 42, "deletions": 8]]],
            "changes": ["by_language": [["changes": [["name": "LanguagePicker", "kind": "struct", "additions": 42, "deletions": 8]]]]],
            "commit_history": ["history": [["short_hash": "abc1234", "subject": "Add language selection", "timestamp": now - 7200]]],
            "prs": ["prs": [
                ["owner": "samuelclay", "repo": "turntouch-ios", "number": 15, "updated_at": (now - 10800) * 1000, "title": "Add 21-language localization and iOS language selection", "url": "https://github.com/samuelclay/turntouch-ios/pull/15", "state": "OPEN", "primary": true, "branch": "codex/localization-21-languages", "additions": 41683, "deletions": 738, "checks_total": 3, "mergeable": "MERGEABLE"],
                ["owner": "samuelclay", "repo": "turntouch-android", "number": 1, "updated_at": (now - 14400) * 1000, "title": "Add 21-language localization and Android language selection", "url": "https://github.com/samuelclay/turntouch-android/pull/1", "state": "MERGED", "primary": true, "branch": "codex/localization-21-languages", "additions": 20920, "deletions": 299]
            ]]
        ]
        return stream
    }()
    var body: some View {
        VStack(spacing: 0) {
            if ProcessInfo.processInfo.environment["CRABIGATOR_TEST_MODULE_SUMMARY"] == "1" {
                Button(narrow ? "Use wide viewport" : "Use narrow viewport") { narrow.toggle() }
            }
            SessionDetail(model: model, stream: stream, wide: false, active: false, close: {})
                .frame(width: narrow ? 360 : nil)
        }
    }
}
#endif
