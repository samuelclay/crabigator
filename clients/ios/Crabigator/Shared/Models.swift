import Foundation

typealias JSON = [String: Any]
extension Dictionary where Key == String, Value == Any {
    func text(_ key: String, _ fallback: String = "") -> String { self[key] as? String ?? fallback }
    func int(_ key: String, _ fallback: Int = 0) -> Int { (self[key] as? NSNumber)?.intValue ?? fallback }
    func bool(_ key: String, _ fallback: Bool = false) -> Bool { self[key] as? Bool ?? fallback }
    func object(_ key: String) -> JSON { self[key] as? JSON ?? [:] }
    func array(_ key: String) -> [JSON] { self[key] as? [JSON] ?? [] }
}

/// A session's flow scene and dials, from a "flow" event or `/api/prs/board`.
struct SessionFlow: Equatable {
    var scene: String
    var seed: UInt32
    var hue: Double?
    var level: Double
    var waiting: Bool
    var night: Bool
    var tint: String
    var boost: Double
    init?(_ j: JSON) {
        let name = j.text("scene")
        guard !name.isEmpty else { return nil }
        scene = name
        seed = UInt32(truncatingIfNeeded: j.int("seed"))
        hue = ((j["hue"] as? NSNumber)?.doubleValue).flatMap { $0.isFinite ? $0 : nil }
        level = (j["level"] as? NSNumber)?.doubleValue ?? 1
        waiting = j.bool("waiting")
        night = j.bool("night")
        tint = j.text("tint", "normal")
        boost = (j["boost"] as? NSNumber)?.doubleValue ?? 0
    }
}

struct Session: Identifiable, Equatable {
    var id, title, repo, machine, state, glyph, color, background, recap, platform, branch, cwd: String
    var deviceID, projectFolder: String
    var computerKey: String { deviceID.isEmpty ? machine : deviceID }
    var active: Bool
    var startedAt, endedAt, lastSeenAt, promptAt, completionAt, recapAt: Int
    var workSeconds, thinkingSeconds, tools, compactions: Int?
    /// Files not committed in the session's worktree, and the lines they add and remove.
    var uncommitted, additions, deletions: Int
    var context: ContextUsage?
    var flow: SessionFlow?
    var attention: Bool { active && ["question", "permission"].contains(state) }
    var activityAt: Int { max(promptAt, completionAt, startedAt) }
    var projectKey: String {
        let clean = repo.trimmingCharacters(in: .whitespacesAndNewlines)
        if !clean.isEmpty { return clean }
        return cwd.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(String.init) ?? ""
    }
    init(_ j: JSON) {
        id = j.text("session_id", j.text("id"))
        title = j.text("title"); if title.isEmpty { title = j.text("dir_name", "Session") }
        repo = [j.text("repo_owner"), j.text("repo_name")].filter { !$0.isEmpty }.joined(separator: "/")
        machine = j.text("device_name"); if machine.isEmpty { machine = "Unknown machine" }
        state = j.text("state", "ready"); active = j.bool("active", true)
        let mark = j.object("session_mark")
        glyph = mark.text("glyph", "◈"); color = mark.text("fg_hex", "#FFAA77"); background = mark.text("bg_hex", "#352B25")
        recap = recapHeadline(j.object("recap").text("headline")); recapAt = j.object("recap").int("generated_at") / 1000; platform = j.text("platform"); branch = j.text("branch"); cwd = j.text("cwd")
        deviceID = j.text("device_id")
        projectFolder = j.text("project_folder", cwd)
        startedAt = j.int("started_at"); endedAt = j.int("ended_at"); lastSeenAt = j.int("last_seen_at")
        promptAt = j.int("prompts_changed_at"); completionAt = j.int("completions_changed_at")
        let stats = j.object("stats")
        workSeconds = (stats["work_seconds"] as? Int).map { max(0, $0) }
        thinkingSeconds = (stats["thinking_seconds"] as? Int).map { max(0, $0) }
        tools = stats["tools"] as? Int; compactions = stats["compressions"] as? Int
        uncommitted = max(0, j.int("uncommitted")); additions = max(0, j.int("additions")); deletions = max(0, j.int("deletions"))
        context = ContextUsage(stats)
        flow = (j["flow"] as? JSON).flatMap(SessionFlow.init)
    }
    func boardActivity(_ now: Int, prs: [PullRequest]) -> Int {
        // Waiting for input keeps its attention badge, but ages from the last prompt.
        if active && state == "thinking" { return now }
        return promptAt > 0 ? promptAt : (prs.map { max($0.updatedAt, $0.closedAt, $0.mentionedAt) }.max() ?? 0)
    }
    func duration(_ now: Int) -> Int? {
        if !active, let workSeconds { return workSeconds }
        let end = active ? now : (endedAt > 0 ? endedAt : lastSeenAt)
        return startedAt > 0 && end > 0 ? max(0, end - startedAt) : workSeconds
    }
    func matches(_ query: String) -> Bool { "\(title) \(repo) \(branch) \(machine)".localizedCaseInsensitiveContains(query) || query.isEmpty }
}

struct PullRequest: Identifiable, Equatable {
    var id, title, repo, state, checks, url, branch, mergeable, mergeState, review: String
    var number, checksFailed, checksPending, mentionedAt, updatedAt, closedAt: Int
    var additions, deletions: Int?
    var sessions: [Session]
    var draft, primary, watched, reviewDismissed: Bool
    var unresolvedComments: Int
    var primaryBySession: [String: Bool]
    init(_ j: JSON) {
        let p = j["pr"] as? JSON ?? j
        repo = "\(j.text("owner"))/\(j.text("repo"))"; number = j.int("number"); id = "\(repo)#\(number)"
        title = p.text("title", "Pull request"); state = p.text("state", "OPEN"); url = p.text("url"); branch = p.text("branch")
        checksFailed = p.int("checks_failed"); checksPending = p.int("checks_pending")
        checks = checksFailed > 0 ? "✗\(checksFailed) CI" : checksPending > 0 ? "●\(checksPending) CI" : p.int("checks_total") > 0 ? "✓ CI" : ""
        mergeable = p.text("mergeable"); mergeState = p.text("merge_state_status"); review = p.text("review_decision")
        additions = p["additions"] as? Int; deletions = p["deletions"] as? Int
        unresolvedComments = max(0, p.int("unresolved_comments")); reviewDismissed = p.bool("review_dismissed")
        draft = p.bool("is_draft"); primary = p.bool("primary"); watched = p.bool("watched")
        mentionedAt = p.int("last_mentioned_at") / 1000; updatedAt = p.int("updated_at") / 1000; if updatedAt == 0 && watched { updatedAt = j.int("updated_at") }; closedAt = p.int("closed_at") / 1000
        primaryBySession = Dictionary((j.array("sessions") + j.array("touching")).compactMap { row in
            (row["pr_primary"] as? Bool).map { (row.text("session_id"), $0) }
        }, uniquingKeysWith: { first, _ in first })
        var seen = Set<String>()
        sessions = (j.array("sessions") + j.array("touching")).map(Session.init).filter { seen.insert($0.id).inserted }
    }
    var projectKey: String {
        repo.trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "/")))
    }
    /// Merged and closed pull requests live in each session's Pull requests drawer, not on the PR board.
    var isOpenForBoard: Bool {
        let upper = state.uppercased()
        return upper != "MERGED" && upper != "CLOSED"
    }
    func visibleOnBoard(for sessionID: String) -> Bool { isOpenForBoard }
    var attentionRank: Int {
        if state.isEmpty { return 2 }; if state == "MERGED" { return 6 }; if state != "OPEN" { return 7 }
        if mergeable == "CONFLICTING" || checksFailed > 0 { return 0 }; if review == "CHANGES_REQUESTED" { return 1 }
        if draft { return 2 }; if checksPending > 0 { return 3 }; return review != "APPROVED" ? 4 : 5
    }
    func matches(_ query: String) -> Bool { query.isEmpty || "\(title) \(repo) \(number)".localizedCaseInsensitiveContains(query) }
}

/// How full the assistant's context window is, from a stats event: "186k / 1M · 19%".
struct ContextUsage: Equatable {
    let used, limit: Int
    init?(_ stats: JSON) {
        guard let used = stats["context_used"] as? Int, let limit = stats["context_limit"] as? Int, limit > 0 else { return nil }
        self.used = used; self.limit = limit
    }
    var percent: Int { Int((Double(used) * 100 / Double(limit)).rounded()) }
    /// Calm, then a warning as the window fills, as in the CLI.
    var palette: Int { percent >= 85 ? 203 : percent >= 70 ? 220 : 75 }
    var label: String { "\(Self.tokens(used)) / \(Self.tokens(limit)) · \(percent)%" }
    /// A token count in a few characters, as the CLI shows it: 512, 9.5k, 186k, 1M, 1.5M.
    static func tokens(_ count: Int) -> String {
        func oneDecimal(_ value: Double, _ unit: String) -> String {
            let text = String(format: "%.1f", value)
            return (text.hasSuffix(".0") ? String(text.dropLast(2)) : text) + unit
        }
        if count < 1000 { return "\(count)" }
        if count < 9950 { return oneDecimal(Double(count) / 1000, "k") }
        let thousands = (Double(count) / 1000).rounded()
        if thousands < 1000 { return "\(Int(thousands))k" }
        return oneDecimal(Double(count) / 1_000_000, "M")
    }
}

func durationText(_ seconds: Int?) -> String {
    guard let seconds else { return "—" }; let s = max(0, seconds)
    if s < 60 { return "\(s)s" }; if s < 3600 { return "\(s / 60)m" }
    if s < 86400 { return "\(s / 3600)h \(s % 3600 / 60)m" }; return "\(s / 86400)d \(s % 86400 / 3600)h"
}
func ageText(_ timestamp: Int, now: Int) -> String {
    guard timestamp > 0 else { return "—" }; let s = max(0, now - timestamp)
    if s < 60 { return "now" }; if s < 3600 { return "\(s / 60)m ago" }; if s < 86400 { return "\(s / 3600)h ago" }; return "\(s / 86400)d ago"
}

struct NavigationState: Codable, Equatable {
    private var savedConductor: Bool?
    var conductor: Bool { get { savedConductor ?? false } set { savedConductor = newValue } }
    var listMode = true
    var expanded = true
    var selectedID: String?
    static func load() -> Self {
        UserDefaults.standard.data(forKey: "navigation").flatMap { try? JSONDecoder().decode(Self.self, from: $0) } ?? Self()
    }
    func save() {
        if let data = try? JSONEncoder().encode(self) { UserDefaults.standard.set(data, forKey: "navigation") }
    }
}

struct ProjectFilterOption: Identifiable, Equatable {
    var key: String
    var label: String
    var id: String { key.lowercased() }
}

enum BoardProjects {
    static func shortName(_ key: String) -> String {
        let clean = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let slash = clean.lastIndex(of: "/") else { return clean }
        return String(clean[clean.index(after: slash)...])
    }
    static func normalize(_ keys: [String]) -> [String] {
        var seen = Set<String>(), out: [String] = []
        for raw in keys {
            let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            let lower = clean.lowercased()
            if !clean.isEmpty && seen.insert(lower).inserted { out.append(clean) }
        }
        return out
    }
    /// Two owner/repo keys must match both owner and repo; a bare name (missing repo_owner)
    /// matches any key with the same short name.
    static func matches(_ candidate: String, _ selectedKey: String) -> Bool {
        let a = candidate.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let b = selectedKey.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !a.isEmpty, !b.isEmpty else { return false }
        if a == b { return true }
        if a.contains("/") != b.contains("/") { return shortName(a) == shortName(b) }
        return false
    }
    /// Folds bare names into their unique owner/repo (using allKeys when needed), then uses
    /// short repo/folder names when unique and owner/repo only to disambiguate distinct repos.
    static func options(keys: [String], selected: [String], allKeys: [String]? = nil) -> [ProjectFilterOption] {
        var ownedByLower: [String: String] = [:]
        var ownedByShort: [String: [String]] = [:]
        for raw in keys + (allKeys ?? keys) + selected {
            let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard clean.contains("/") else { continue }
            let lower = clean.lowercased()
            if ownedByLower[lower] != nil { continue }
            ownedByLower[lower] = clean
            ownedByShort[shortName(clean).lowercased(), default: []].append(clean)
        }
        func canonical(_ raw: String) -> String {
            let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !clean.isEmpty else { return "" }
            let lower = clean.lowercased()
            if clean.contains("/") { return ownedByLower[lower] ?? clean }
            if let owners = ownedByShort[lower], owners.count == 1 { return owners[0] }
            return clean
        }
        let unique = normalize((keys + selected).map(canonical))
        var counts: [String: Int] = [:]
        for key in unique { counts[shortName(key).lowercased(), default: 0] += 1 }
        return unique.map { key in
            let short = shortName(key)
            return ProjectFilterOption(key: key, label: (counts[short.lowercased()] ?? 0) > 1 ? key : short)
        }.sorted { a, b in
            let cmp = a.label.localizedCaseInsensitiveCompare(b.label)
            return cmp == .orderedSame ? a.key.localizedCaseInsensitiveCompare(b.key) == .orderedAscending : cmp == .orderedAscending
        }
    }
    static func chipLabel(selected: [String], options: [ProjectFilterOption]) -> String {
        let list = normalize(selected)
        if list.isEmpty { return "All projects" }
        var seen = Set<String>(), labels: [String] = []
        for item in list {
            let found = options.first { matches($0.key, item) }
            let id = (found?.key ?? item).lowercased()
            if seen.insert(id).inserted { labels.append(found?.label ?? shortName(item)) }
        }
        if labels.isEmpty { return "All projects" }
        return labels.count == 1 ? labels[0] : "\(labels.count) projects"
    }
    /// Short repo or folder name for headings and rows; keeps owner/repo only when another
    /// visible project shares the same short name.
    static func displayLabel(_ key: String, options: [ProjectFilterOption] = []) -> String {
        let clean = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { return "" }
        let lower = clean.lowercased()
        if let exact = options.first(where: { $0.key.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() == lower }) {
            return exact.label
        }
        guard clean.contains("/") else { return clean }
        let short = shortName(clean)
        let shortLower = short.lowercased()
        let collides = options.contains { opt in
            let optKey = opt.key.trimmingCharacters(in: .whitespacesAndNewlines)
            return optKey.lowercased() != lower && shortName(optKey).lowercased() == shortLower
        }
        return collides ? clean : short
    }
}

struct Preferences: Codable, Equatable {
    // Optional storage lets older saved preferences keep their existing values.
    private var boardFontSize: Int?
    private var savedBoardAgeHours: Int?
    private var savedBoardComputer: String?
    private var savedBoardProjects: [String]?
    private var savedGroupByComputer: Bool?
    private var savedBoardRecaps: Bool?
    private var savedBoardGrouping: String?
    var boardAgeHours: Int {
        get { savedBoardAgeHours ?? 24 }
        set { savedBoardAgeHours = newValue }
    }
    var groupByComputer: Bool {
        get { savedGroupByComputer ?? true }
        set { savedGroupByComputer = newValue }
    }
    var boardComputer: String {
        get { savedBoardComputer ?? "" }
        set { savedBoardComputer = newValue }
    }
    var boardProjects: [String] {
        get { BoardProjects.normalize(savedBoardProjects ?? []) }
        set { savedBoardProjects = BoardProjects.normalize(newValue) }
    }
    var boardRecaps: Bool {
        get { savedBoardRecaps ?? false }
        set { savedBoardRecaps = newValue }
    }
    var boardGrouping: String {
        get { savedBoardGrouping ?? "sessions" }
        set { savedBoardGrouping = newValue }
    }
    var boardTextSize: Int {
        get { boardFontSize ?? 14 }
        set { boardFontSize = newValue }
    }
    var fontSize = 13, lineSpacing = 145, columns = 0, terminalHeight = 0
    // Older builds hid modules by default. Start the visible module panel once on upgrade.
    private var modulesExpanded: Bool?
    var widgets: Bool {
        get { modulesExpanded ?? true }
        set { modulesExpanded = newValue }
    }
    var wrap = true, sidebarRight = false, showEnded = false
    var grouping = "all", order = "recent", density = "comfortable"
    var hidden: Set<String> = ["tools", "compactions"]
    /// Stats most people never need start hidden, even in preferences saved
    /// before they existed; turning one on records it here.
    static let optInStats: Set<String> = ["context"]
    private var shownStats: Set<String>?
    /// What a List row, a PR board row and the session's stats strip show. A set that was
    /// never saved follows the older Show recaps and Visible stats switches.
    enum Shown: CaseIterable {
        case listRow, boardRow, sessionStats
        var items: [String] {
            self == .sessionStats ? ["sessionTime", "thinkingTime", "prompts", "completions", "tools", "compactions", "context"]
                : ["recap", "sessionTime", "thinkingTime", "promptRecency", "completionRecency", "tools", "compactions", "context", "git", "changes", "flow"]
        }
    }
    private var listRow: Set<String>?
    private var boardRow: Set<String>?
    /// Row Flow starts on even on upgrades with a saved row set; nil until explicitly toggled.
    private var savedListFlow: Bool?
    private var savedBoardFlow: Bool?
    private var sessionStats: Set<String>?
    func shown(_ set: Shown) -> Set<String> {
        let recap = boardRecaps ? ["recap"] : []
        switch set {
        case .listRow:
            var items = listRow ?? Set(starting(["sessionTime", "thinkingTime", "promptRecency", "completionRecency", "tools", "compactions"]) + recap)
            if savedListFlow ?? true { items.insert("flow") } else { items.remove("flow") }
            return items
        // PR board rows showed both recency columns and no stats; Flow starts on for full-screen boards.
        case .boardRow:
            var items = boardRow ?? Set(["promptRecency", "completionRecency"] + recap)
            if savedBoardFlow ?? true { items.insert("flow") } else { items.remove("flow") }
            return items
        case .sessionStats: return sessionStats ?? Set(starting(["sessionTime", "thinkingTime", "prompts", "completions", "tools", "compactions"]))
        }
    }
    /// The stats whose older switch was on. Context joins them when its own older switch was
    /// on, or when every one of these was: a row that shows all the rest has a use for it.
    /// A stat that never had a switch counts as on.
    private func starting(_ stats: [String]) -> [String] {
        let on = stats.filter(visible)
        return on + (visible("context") || on.count == stats.count ? ["context"] : [])
    }
    func shows(_ key: String, in set: Shown) -> Bool { shown(set).contains(key) }
    /// The first change saves the whole set, which then stops following the older switches.
    mutating func toggle(_ key: String, in set: Shown) {
        if key == "flow" && (set == .listRow || set == .boardRow) {
            if set == .listRow {
                let next = !(savedListFlow ?? true)
                savedListFlow = next
                if var items = listRow {
                    if next { items.insert("flow") } else { items.remove("flow") }
                    listRow = items
                }
            } else {
                let next = !(savedBoardFlow ?? true)
                savedBoardFlow = next
                if var items = boardRow {
                    if next { items.insert("flow") } else { items.remove("flow") }
                    boardRow = items
                }
            }
            return
        }
        var items = shown(set)
        if !items.insert(key).inserted { items.remove(key) }
        switch set {
        case .listRow:
            items.remove("flow")
            listRow = items
        case .boardRow:
            items.remove("flow")
            boardRow = items
        case .sessionStats: sessionStats = items
        }
    }
    /// The activity windows in hours, shortest first; 0 shows every age.
    static let ageChoices = [1, 3, 6, 9, 12, 24, 0]
    static func ageLabel(_ hours: Int) -> String { hours == 0 ? "All" : "\(hours)h" }
    static func ageMenuLabel(_ hours: Int) -> String { hours == 0 ? "All ages" : hours == 1 ? "Last hour" : "Last \(hours) hours" }
    /// The board's colour for the time band a window reaches back to.
    static func agePalette(_ hours: Int) -> Int { BoardAge.allCases[ageChoices.firstIndex(of: hours) ?? 5].palette }
    /// The shared "Group by" choice for both the List and the PR board.
    var listGroupBy: GroupBy {
        get { GroupBy(computer: groupByComputer, project: grouping == "project") }
        set { groupByComputer = newValue.byComputer; grouping = newValue.byProject ? "project" : "all" }
    }
    var boardGroupBy: GroupBy {
        get { listGroupBy }
        set { listGroupBy = newValue }
    }
    func isProjectSelected(_ key: String) -> Bool {
        boardProjects.contains { BoardProjects.matches(key, $0) }
    }
    func includesProject(_ key: String) -> Bool {
        let selected = boardProjects
        if selected.isEmpty { return true }
        return selected.contains { BoardProjects.matches(key, $0) }
    }
    mutating func toggleProject(_ key: String) {
        let clean = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty else { return }
        var next = boardProjects
        if next.contains(where: { BoardProjects.matches(clean, $0) }) { next.removeAll { BoardProjects.matches(clean, $0) } }
        else { next.append(clean) }
        boardProjects = next
    }
    mutating func clearProjects() { boardProjects = [] }
    func includesActivity(_ timestamp: Int, now: Int) -> Bool {
        guard boardAgeHours > 0 else { return true }
        let cutoff = boardAgeHours == 24 ? BoardAge.day : BoardAge.age(boardAgeHours * 3600 - 1)
        return BoardAge.age(max(0, now - timestamp)).rawValue <= cutoff.rawValue
    }
    func includesSession(_ session: Session, prs: [PullRequest], now: Int, includeProject: Bool = true, matchPrProjects: Bool = false) -> Bool {
        let matchesProject = !includeProject || includesProject(session.projectKey) || (matchPrProjects && prs.contains { includesProject($0.projectKey) })
        return (showEnded || session.active) && (boardComputer.isEmpty || boardComputer == session.machine)
            && matchesProject && includesActivity(session.boardActivity(now, prs: prs), now: now)
    }
    func visible(_ key: String) -> Bool { Self.optInStats.contains(key) ? shownStats?.contains(key) ?? false : !hidden.contains(key) }
    mutating func toggle(_ key: String) {
        if Self.optInStats.contains(key) {
            var shown = shownStats ?? []
            if !shown.insert(key).inserted { shown.remove(key) }
            shownStats = shown
        } else if !hidden.insert(key).inserted { hidden.remove(key) }
    }
    static func load() -> Self { UserDefaults.standard.data(forKey: "appearance").flatMap { try? JSONDecoder().decode(Self.self, from: $0) } ?? Self() }
    func save() { if let data = try? JSONEncoder().encode(self) { UserDefaults.standard.set(data, forKey: "appearance") } }
}

enum GroupBy: String, CaseIterable {
    case one, computer, project, both
    init(computer: Bool, project: Bool) { self = computer ? (project ? .both : .computer) : (project ? .project : .one) }
    var byComputer: Bool { self == .computer || self == .both }
    var byProject: Bool { self == .project || self == .both }
    var label: String { ["one": "One list", "computer": "Computer", "project": "Project", "both": "Computer, then project"][rawValue]! }
}

enum BoardActions {
    static func watchTarget(_ text: String) -> JSON? {
        let value = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let pattern = #"^(?:https://github\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)/pull/(\d+)(?:[/?#].*)?|([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)#(\d+))$"#
        guard let match = try? NSRegularExpression(pattern: pattern).firstMatch(in: value, range: NSRange(value.startIndex..., in: value)) else { return nil }
        let offset = match.range(at: 1).location == NSNotFound ? 4 : 1
        func part(_ index: Int) -> String { Range(match.range(at: index), in: value).map { String(value[$0]) } ?? "" }
        let owner = part(offset), repo = part(offset + 1)
        guard let number = Int(part(offset + 2)), number > 0 else { return nil }
        return ["owner": owner, "repo": repo, "number": number, "url": "https://github.com/\(owner)/\(repo)/pull/\(number)"]
    }
}

/// Suppress placeholders cached by desktops before empty turns were skipped.
func recapHeadline(_ headline: String) -> String {
    let text = headline.trimmingCharacters(in: .whitespacesAndNewlines)
    return ["The agent completed the turn without captured transcript output.",
            "The agent completed the turn. The recap response could not be parsed, so check the live output for details."].contains(text) ? "" : text
}
