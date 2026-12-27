import XCTest
import UIKit
import SwiftUI
import UserNotifications
@testable import Crabigator

final class CrabigatorTests: XCTestCase {
    func testAssistantGlyphMovesToProjectWithoutChangingProjectIdentity() {
        for (platform, glyph) in [("codex", "⟁"), ("claude", "ᛝ"), ("antigravity", "⋀"), ("opencode", "▣"), ("grok", "↯")] {
            let row = Session(["platform": platform, "title": "\(glyph)  Fix sync", "repo_owner": "example", "repo_name": "NewsBlur",
                               "topline": ["text": "\(glyph) Fix sync"], "session_mark": ["glyph": "◆"]])
            XCTAssertEqual(row.title, "Fix sync")
            XCTAssertEqual(toplineDisplayText(row), "Fix sync")
            XCTAssertEqual(row.glyph, "◆")
            XCTAssertEqual(row.projectKey, "example/NewsBlur")
            XCTAssertEqual(row.projectLabel(BoardProjects.displayLabel(row.projectKey)), "\(glyph)\u{00a0}NewsBlur")
            XCTAssertEqual(row.projectLabel(""), "")
        }
        let fresh = Session(["platform": "codex", "title": "New Codex session", "is_new": true, "cwd": "/src/crabigator"])
        XCTAssertEqual(fresh.projectLabel(fresh.projectKey), "⟁\u{00a0}crabigator")
        XCTAssertEqual(fresh.title, "New Codex session")
        XCTAssertEqual(Session.plainTitle("⟁Math ⟁ examples", platform: "codex"), "⟁Math ⟁ examples")
        XCTAssertEqual(Session.plainTitle("✧  Fix sync", platform: "antigravity"), "Fix sync")
        XCTAssertEqual(Session.plainTitle("⟁  Fix sync", platform: "unknown"), "⟁  Fix sync")
    }

    func testProjectHeadingOnlyShowsAnAssistantSharedByAllSessions() {
        let codex = Session(["platform": "codex"])
        let claude = Session(["platform": "claude"])
        XCTAssertEqual(Session.sharedProjectLabel("NewsBlur", sessions: [codex, codex]), "⟁\u{00a0}NewsBlur")
        XCTAssertNil(Session.sharedProjectLabel("NewsBlur", sessions: [codex, claude]))
        XCTAssertNil(Session.sharedProjectLabel("", sessions: [codex]))
    }

    func testLaunchOnlyMatchesANewSessionInTheRequestedFolderOnTheSelectedComputer() {
        let launch = SessionModel.SessionLaunch(computer: "desk", path: "/src/app/", platform: "codex")
        let data: JSON = ["session_id": "next", "device_id": "desk", "platform": "codex", "cwd": "/src/app",
                          "project_folder": "/src/app", "started_at": 10]
        func matches(_ changes: JSON) -> Bool {
            launch.matches(Session(data.merging(changes) { _, new in new }), since: 10, excluding: ["existing"])
        }
        XCTAssertTrue(matches([:]))
        XCTAssertFalse(matches(["session_id": "existing"]))
        XCTAssertFalse(matches(["started_at": 9]))
        XCTAssertFalse(matches(["active": false]))
        XCTAssertFalse(matches(["device_id": "laptop"]))
        XCTAssertFalse(matches(["platform": "claude"]))
        XCTAssertFalse(matches(["cwd": "/src/app/.worktree/feature"]))
    }

    @MainActor
    func testLaunchRejectsDuplicateTapsAndAmbiguousResults() async throws {
        let model = SessionModel()
        let source = Session(["session_id": "old", "device_id": "desk", "platform": "codex", "cwd": "/src/app"])
        model.sessions = [source]
        var spawns = 0
        model.boardRequest = { _, body in
            if body != nil {
                spawns += 1
                return ["requested_at": 50]
            }
            return ["sessions": ["one", "two"].map { id -> JSON in
                ["session_id": id, "device_id": "desk", "platform": "codex", "cwd": "/src/app", "started_at": 51]
            }]
        }
        for _ in 0..<2 { model.startSession(on: source, path: "/src/app", platform: "codex") }
        for _ in 0..<100 where model.sessionLaunch.busy { try await Task.sleep(for: .milliseconds(10)) }
        XCTAssertEqual(spawns, 1)
        XCTAssertTrue(model.sessionLaunch.failed)
        XCTAssertTrue(model.sessionLaunch.message.contains("Several"))
        XCTAssertNil(model.selectionID)
    }

    @MainActor
    func testNewSessionKeepsItsStartTimeAndDropsTheLabelOnTheFirstTurn() {
        let fresh = Session(["session_id": "new", "platform": "claude", "is_new": true, "started_at": 900,
                             "title": "New Claude session", "cwd": "/projects/app"])
        let oldPR = PullRequest(["owner": "o", "repo": "app", "number": 5, "updated_at": 200_000])
        XCTAssertEqual(fresh.boardActivity(1000, prs: [oldPR]), 900)
        let stream = SessionStream()
        stream.select(fresh)
        stream.receive(["type": "stats", "prompts": 0, "completions": 0])
        XCTAssertEqual(stream.selected?.isNew, true)
        stream.receive(["type": "stats", "prompts": 1])
        XCTAssertEqual(stream.selected?.isNew, false)
        XCTAssertEqual(stream.selected?.title, "app")
        XCTAssertFalse(Session(["title": "New Claude session"]).isNew)
    }

    func testSessionColumnsUseTheWholeDisplayAndCenterTheGripOnTheFold() {
        let fold = CGRect(x: 380, y: 0, width: 24, height: 720)
        let left = SessionColumns(width: 867, sidebarRight: false, division: fold)
        XCTAssertEqual(left.sidebar + left.gap / 2, fold.midX)
        XCTAssertEqual(left.gap, 1)
        XCTAssertEqual(left.sidebar + left.gap + left.detail, 867)
        let right = SessionColumns(width: 867, sidebarRight: true, division: fold)
        XCTAssertEqual(right.sidebar, left.detail)
        XCTAssertEqual(right.detail, left.sidebar)
        XCTAssertEqual(left.dragged(by: 30), left.sidebar + 30)
        XCTAssertEqual(right.dragged(by: 30), right.sidebar - 30)
        XCTAssertEqual(right.dragged(by: 1000), 260)
        XCTAssertEqual(left.available - left.dragged(by: 1000), 320)
        let saved = SessionColumns(width: 951, sidebarRight: false, division: fold, fraction: 0.4)
        XCTAssertEqual(saved.sidebar, 380)
        XCTAssertEqual(saved.detail, 570)
        let flat = SessionColumns(width: 951, sidebarRight: false)
        XCTAssertEqual(flat.sidebar, 360)
        XCTAssertEqual(flat.detail, 590)
        let resized = SessionColumns(width: 600, sidebarRight: false)
        XCTAssertLessThan(resized.sidebar, resized.detail, "A narrower regular-width window must retain room for the terminal")
        XCTAssertEqual(resized.sidebar + resized.detail + resized.gap, 600)
        let outside = SessionColumns(width: 350, sidebarRight: false, division: fold)
        XCTAssertEqual(outside.sidebar + outside.detail + outside.gap, 350, "A fold outside this split-view window must not consume its space")
    }

    func testReviewPageDoesNotBorrowTheFirstQuestionsCheckboxes() throws {
        let prompt: JSON = ["prompt_type": "question", "review": [JSON](), "questions": [
            ["question": "Toppings?", "multi_select": true, "options": [["label": "Cheese"], ["label": "Olives"]]]]]
        XCTAssertNil(PromptActions.question(prompt))
        XCTAssertEqual(PromptActions.options(prompt).map { $0.text("label") }, ["Submit answers", "Cancel"])
        XCTAssertEqual(try PromptActions.action(prompt, option: 1).body.array("steps").map { $0.text("text") }, ["2"])
    }
    func testPreviewChoiceConfirmsOnlyThatPage() throws {
        var prompt: JSON = ["prompt_type": "question", "current_question": 0, "cursor_row": 1,
            "questions": [
                ["question": "Layout?", "options": [["label": "List", "preview": "┌ List ┐"], ["label": "Cards", "preview": "┌ Cards ┐"]]],
                ["question": "Next?", "options": [["label": "Yes"], ["label": "No"]]]]]
        let previewSteps = try PromptActions.action(prompt, option: 1).body.array("steps")
        XCTAssertEqual(previewSteps.count, 2)
        XCTAssertEqual(previewSteps[0].text("text"), "2")
        XCTAssertEqual(previewSteps[1].text("key"), "enter")
        XCTAssertFalse(PromptActions.allowsText(prompt))
        let firstID = PromptActions.pageID(prompt)
        prompt["cursor_row"] = 2; prompt["checked"] = [2]; prompt["custom_text"] = "draft"
        XCTAssertEqual(PromptActions.pageID(prompt), firstID)
        prompt["current_question"] = 1
        XCTAssertNotEqual(PromptActions.pageID(prompt), firstID)
        let nextSteps = try PromptActions.action(prompt, option: 1).body.array("steps")
        XCTAssertEqual(nextSteps.count, 1, "A normal page advances on the digit; Enter would skip another page")
        XCTAssertTrue(PromptActions.allowsText(prompt))
    }

    @MainActor func testSocketReplayDoesNotResurrectAnAnsweredCard() {
        let stream = SessionStream()
        let old: JSON = ["prompt_type": "question", "questions": [["question": "Old?", "options": []]]]
        stream.receive(["type": "prompt", "prompt": old])
        XCTAssertNil(stream.prompt, "Only an answerable snapshot may restore a card")
        stream.prompt = old; stream.revision = 10
        stream.receive(["type": "prompt", "prompt": NSNull()])
        XCTAssertNotNil(stream.prompt, "Keep the disabled card while the snapshot loads")
        XCTAssertNil(stream.revision)
        stream.stop()
    }

    func testContextUsageReadsLikeTheCLI() {
        let usage = ContextUsage(["context_used": 186_002, "context_limit": 1_000_000])
        XCTAssertEqual(usage?.label, "186k / 1M · 19%")
        XCTAssertEqual(usage?.percent, 19)
        XCTAssertNil(ContextUsage(["context_used": 5]))
        XCTAssertNil(ContextUsage(["context_used": 5, "context_limit": 0]))
        let tokens = [0: "0", 512: "512", 1000: "1k", 9500: "9.5k", 9960: "10k", 258_400: "258k", 999_600: "1M", 1_500_000: "1.5M"]
        for (count, text) in tokens { XCTAssertEqual(ContextUsage.tokens(count), text, "\(count)") }
    }

    func testContextStatStartsHiddenEvenInOlderSavedPreferences() throws {
        XCTAssertFalse(Preferences().visible("context"))
        // Preferences saved before the context stat existed list only what they hid.
        let saved = try JSONEncoder().encode(Preferences())
        var json = try XCTUnwrap(JSONSerialization.jsonObject(with: saved) as? [String: Any])
        json.removeValue(forKey: "shownStats")
        json["hidden"] = ["tools"]
        var older = try JSONDecoder().decode(Preferences.self, from: JSONSerialization.data(withJSONObject: json))
        XCTAssertTrue(older.visible("compactions"))
        XCTAssertFalse(older.visible("context"))
        older.toggle("context")
        XCTAssertTrue(older.visible("context"))
        let reloaded = try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(older))
        XCTAssertTrue(reloaded.visible("context"))
        older.toggle("context")
        XCTAssertFalse(older.visible("context"))
    }

    func testContextStartsOnlyWhereTheOlderSwitchesAskForIt() throws {
        func reload(_ prefs: Preferences) throws -> Preferences { try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs)) }
        // A fresh install hides Tools and Compactions, so context starts off everywhere.
        var prefs = Preferences()
        for set in Preferences.Shown.allCases { XCTAssertFalse(prefs.shows("context", in: set), "\(set)") }
        // The older Context switch turns it on for the List and the stats strip, never the PR board.
        prefs.toggle("context")
        for saved in [prefs, try reload(prefs)] {
            XCTAssertTrue(saved.shows("context", in: .listRow))
            XCTAssertTrue(saved.shows("context", in: .sessionStats))
            XCTAssertFalse(saved.shows("context", in: .boardRow))
        }
        prefs.toggle("context")
        // Every other stat on: a row that shows all the rest shows context too.
        prefs.toggle("tools")
        XCTAssertFalse(prefs.shows("context", in: .listRow), "Compactions is still hidden")
        XCTAssertFalse(prefs.shows("context", in: .sessionStats))
        prefs.toggle("compactions")
        XCTAssertTrue(prefs.shows("context", in: .listRow))
        XCTAssertTrue(prefs.shows("context", in: .sessionStats))
        XCTAssertFalse(prefs.shows("context", in: .boardRow))
        // The strip has no Last prompt switch: it counts prompts, which never had one.
        prefs.toggle("promptRecency")
        XCTAssertFalse(prefs.shows("context", in: .listRow))
        XCTAssertTrue(prefs.shows("context", in: .sessionStats))
        prefs.toggle("promptRecency")
        // A saved choice wins and sticks, off or on, whatever the older switches say.
        prefs.toggle("context", in: .listRow)
        prefs.toggle("context", in: .boardRow)
        prefs.toggle("context")
        XCTAssertFalse(try reload(prefs).shows("context", in: .listRow), "Turned off, with every older switch on")
        prefs.toggle("context"); prefs.toggle("tools")
        XCTAssertTrue(try reload(prefs).shows("context", in: .boardRow), "Turned on where it starts off")
        XCTAssertFalse(try reload(prefs).shows("context", in: .sessionStats), "The unsaved set still follows the older switches")
    }

    func testRowAndStatsSetsStartFromTheOlderSwitches() throws {
        // A fresh install: the List shows times, recency and Flow; the PR board recency and Flow.
        var prefs = Preferences()
        XCTAssertEqual(prefs.shown(.listRow), ["sessionTime", "thinkingTime", "promptRecency", "completionRecency", "flow"])
        XCTAssertEqual(prefs.shown(.boardRow), ["promptRecency", "completionRecency", "flow"])
        XCTAssertEqual(prefs.shown(.sessionStats), ["sessionTime", "thinkingTime", "prompts", "completions"])
        // Older choices carry over: Show recaps, hidden and shown stats, and the opt-in Context switch.
        prefs.boardRecaps = true
        for key in ["thinkingTime", "promptRecency", "tools", "context"] { prefs.toggle(key) }
        XCTAssertEqual(prefs.shown(.listRow), ["recap", "sessionTime", "completionRecency", "tools", "context", "flow"])
        XCTAssertEqual(prefs.shown(.boardRow), ["recap", "promptRecency", "completionRecency", "flow"], "PR board rows showed both recency columns, no stats, and Flow")
        XCTAssertEqual(prefs.shown(.sessionStats), ["sessionTime", "prompts", "completions", "tools", "context"])
        // The first change saves that set, which stops following the older switches. The others still do.
        prefs.toggle("git", in: .listRow)
        prefs.boardRecaps = false; prefs.toggle("tools")
        XCTAssertEqual(prefs.shown(.listRow), ["recap", "sessionTime", "completionRecency", "tools", "context", "git", "flow"])
        XCTAssertEqual(prefs.shown(.boardRow), ["promptRecency", "completionRecency", "flow"])
        XCTAssertEqual(prefs.shown(.sessionStats), ["sessionTime", "prompts", "completions", "context"])
        prefs.toggle("git", in: .listRow)
        XCTAssertFalse(prefs.shows("git", in: .listRow))
        // Each set is saved under the key every client uses, and only once it has changed.
        func saved(_ prefs: Preferences) throws -> [String: Any] { try XCTUnwrap(JSONSerialization.jsonObject(with: JSONEncoder().encode(prefs)) as? [String: Any]) }
        var json = try saved(prefs)
        XCTAssertEqual(Set(try XCTUnwrap(json["listRow"] as? [String])), ["recap", "sessionTime", "completionRecency", "tools", "context"])
        XCTAssertNil(json["boardRow"]); XCTAssertNil(json["sessionStats"])
        prefs.toggle("changes", in: .boardRow); prefs.toggle("prompts", in: .sessionStats)
        json = try saved(prefs)
        XCTAssertEqual(Set(try XCTUnwrap(json["boardRow"] as? [String])), ["promptRecency", "completionRecency", "changes"])
        XCTAssertEqual(Set(try XCTUnwrap(json["sessionStats"] as? [String])), ["sessionTime", "completions", "context"])
        XCTAssertEqual(try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs)), prefs)
        // Preferences saved before row Flow existed still start with Flow on; toggling either off persists independently.
        var preFlow = json
        preFlow.removeValue(forKey: "savedListFlow"); preFlow.removeValue(forKey: "savedBoardFlow")
        let upgraded = try JSONDecoder().decode(Preferences.self, from: JSONSerialization.data(withJSONObject: preFlow))
        XCTAssertTrue(upgraded.shows("flow", in: .listRow))
        XCTAssertTrue(upgraded.shows("flow", in: .boardRow))
        prefs.toggle("flow", in: .listRow)
        XCTAssertFalse(prefs.shows("flow", in: .listRow))
        XCTAssertTrue(prefs.shows("flow", in: .boardRow), "List and PR board keep separate Flow choices")
        prefs.toggle("flow", in: .boardRow)
        let reloadedFlowOff = try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs))
        XCTAssertFalse(reloadedFlowOff.shows("flow", in: .listRow))
        XCTAssertFalse(reloadedFlowOff.shows("flow", in: .boardRow))
        prefs.toggle("flow", in: .listRow); prefs.toggle("flow", in: .boardRow)
        XCTAssertTrue(prefs.shows("flow", in: .listRow) && prefs.shows("flow", in: .boardRow))
        // Preferences saved before the sets existed still load, and derive them again.
        for key in ["listRow", "boardRow", "sessionStats", "savedListFlow", "savedBoardFlow"] { json.removeValue(forKey: key) }
        let older = try JSONDecoder().decode(Preferences.self, from: JSONSerialization.data(withJSONObject: json))
        XCTAssertEqual(older.shown(.listRow), ["sessionTime", "completionRecency", "context", "flow"])
        XCTAssertEqual(older.shown(.boardRow), ["promptRecency", "completionRecency", "flow"])
        XCTAssertEqual(Preferences.Shown.listRow.items, Preferences.Shown.boardRow.items)
        XCTAssertEqual(Preferences.Shown.listRow.items, ["recap", "sessionTime", "thinkingTime", "promptRecency", "completionRecency", "tools", "compactions", "context", "git", "changes", "flow"])
        XCTAssertEqual(Preferences.Shown.sessionStats.items, ["sessionTime", "thinkingTime", "prompts", "completions", "tools", "compactions", "context"])
    }

    func testGroupByMapsOntoTheTwoOlderSettings() {
        var prefs = Preferences()
        XCTAssertEqual(prefs.listGroupBy, .computer, "A fresh install groups by computer")
        for (choice, computer, grouping) in [(GroupBy.one, false, "all"), (.computer, true, "all"), (.project, false, "project"), (.both, true, "project")] {
            prefs.listGroupBy = choice
            XCTAssertEqual(prefs.groupByComputer, computer, choice.rawValue)
            XCTAssertEqual(prefs.grouping, grouping, choice.rawValue)
            XCTAssertEqual(prefs.listGroupBy, choice)
            XCTAssertEqual(prefs.boardGroupBy, choice, "The PR board shares computer and project grouping")
        }
        // Changing Group by on the PR board updates both views while preserving project sort order.
        prefs.order = "alpha"
        prefs.boardGroupBy = .project
        XCTAssertEqual(prefs.listGroupBy, .project)
        XCTAssertEqual(prefs.order, "alpha")
        prefs.boardGroupBy = .one
        XCTAssertEqual(prefs.listGroupBy, .one)
        prefs.boardGroupBy = .both
        XCTAssertEqual(prefs.listGroupBy, .both)
        XCTAssertEqual(GroupBy.allCases.map(\.label), ["One list", "Computer", "Project", "Computer, then project"])

        // Ungrouping by project on the PR board merges repos within each time band in recency order.
        let now = 100_000
        let a = Session(["session_id": "a", "repo_owner": "acme", "repo_name": "alpha", "device_name": "Studio", "active": true, "prompts_changed_at": now - 90])
        let b = Session(["session_id": "b", "repo_owner": "acme", "repo_name": "beta", "device_name": "Studio", "active": true, "prompts_changed_at": now - 20])
        let c = Session(["session_id": "c", "repo_owner": "acme", "repo_name": "alpha", "device_name": "Studio", "active": true, "prompts_changed_at": now - 10])
        let order = RosterOrder()
        prefs.listGroupBy = .both
        order.update([a, b, c], prs: [], prefs: prefs, now: now, elapsed: 0)
        XCTAssertEqual(order.board.map(\.project), ["acme/alpha", "acme/beta"])
        XCTAssertEqual(order.board.flatMap(\.sessions).map(\.id), ["c", "a", "b"])
        prefs.listGroupBy = .computer
        order.update([a, b, c], prs: [], prefs: prefs, now: now, elapsed: 1)
        XCTAssertEqual(order.board.map(\.project), [""])
        XCTAssertEqual(order.board.flatMap(\.sessions).map(\.id), ["c", "b", "a"])

        let prA = PullRequest(["owner": "acme", "repo": "alpha", "number": 1, "pr": ["primary": true, "state": "OPEN"]])
        let prB = PullRequest(["owner": "acme", "repo": "beta", "number": 2, "pr": ["primary": true, "state": "OPEN"]])
        let ungroupedPrs = groupBoardByPullRequest(order.board, prsBySession: ["a": [prA], "b": [prB]], now: now, groupByProject: false)
        XCTAssertEqual(ungroupedPrs.map(\.project), [""])
        XCTAssertEqual(ungroupedPrs.first?.pullRequests.map(\.pr.repo), ["acme/beta", "acme/alpha"])
    }

    func testBoardSessionsCarryGitStatusContextAndTimeBands() {
        let full = Session(["session_id": "a", "branch": "main", "uncommitted": 3, "additions": 212, "deletions": 48, "stats": ["tools": 7, "context_used": 742_000, "context_limit": 1_000_000],
                            "flow": ["scene": "train", "seed": 737, "hue": 210.0, "level": 6.5, "waiting": false, "night": true, "tint": "smoke", "boost": 0.5]])
        XCTAssertEqual([full.uncommitted, full.additions, full.deletions], [3, 212, 48])
        XCTAssertEqual(full.context?.label, "742k / 1M · 74%")
        XCTAssertEqual(full.flow, SessionFlow(["scene": "train", "seed": 737, "hue": 210.0, "level": 6.5, "waiting": false, "night": true, "tint": "smoke", "boost": 0.5]))
        // A server that does not send them yet, or sends null, leaves the lines out.
        let bare = Session(["session_id": "b", "stats": ["context_used": NSNull(), "context_limit": 1_000_000] as [String: Any], "flow": ["scene": NSNull()] as [String: Any]])
        XCTAssertEqual([bare.uncommitted, bare.additions, bare.deletions], [0, 0, 0])
        XCTAssertNil(bare.context)
        XCTAssertNil(bare.flow)
        for (used, palette) in [(690_000, 75), (700_000, 220), (840_000, 220), (850_000, 203)] {
            XCTAssertEqual(ContextUsage(["context_used": used, "context_limit": 1_000_000])?.palette, palette, "\(used)")
        }
        XCTAssertEqual(Preferences.ageChoices.map(Preferences.ageLabel), ["1h", "3h", "6h", "9h", "12h", "24h", "48h", "72h", "All"])
        XCTAssertEqual(Preferences.ageChoices.map(Preferences.ageMenuLabel), ["Last hour", "Last 3 hours", "Last 6 hours", "Last 9 hours", "Last 12 hours", "Last 24 hours", "Last 48 hours", "Last 72 hours", "All ages"])
        XCTAssertEqual(Preferences.ageChoices.map(Preferences.agePalette), [51, 45, 39, 33, 27, 25, 245, 245, 245])
    }

    func testProjectFilterUsesShortNamesDisambiguatesAndMatchesMultipleProjects() throws {
        let unique = BoardProjects.options(keys: ["samuelclay/crabigator", "samuelclay/NewsBlur", "notes"], selected: [])
        XCTAssertEqual(unique, [
            ProjectFilterOption(key: "samuelclay/crabigator", label: "crabigator"),
            ProjectFilterOption(key: "samuelclay/NewsBlur", label: "NewsBlur"),
            ProjectFilterOption(key: "notes", label: "notes"),
        ])
        XCTAssertEqual(BoardProjects.chipLabel(selected: [], options: unique), "All projects")
        XCTAssertEqual(BoardProjects.chipLabel(selected: ["samuelclay/crabigator"], options: unique), "crabigator")
        XCTAssertEqual(BoardProjects.chipLabel(selected: ["samuelclay/crabigator", "notes"], options: unique), "2 projects")

        let duplicate = BoardProjects.options(keys: ["samuelclay/crabigator", "other/crabigator", "samuelclay/NewsBlur"], selected: ["offline/app"])
        XCTAssertEqual(duplicate, [
            ProjectFilterOption(key: "offline/app", label: "app"),
            ProjectFilterOption(key: "samuelclay/NewsBlur", label: "NewsBlur"),
            ProjectFilterOption(key: "other/crabigator", label: "other/crabigator"),
            ProjectFilterOption(key: "samuelclay/crabigator", label: "samuelclay/crabigator"),
        ])
        XCTAssertEqual(BoardProjects.chipLabel(selected: ["samuelclay/crabigator"], options: duplicate), "samuelclay/crabigator")
        XCTAssertEqual(BoardProjects.displayLabel("samuelclay/crabigator", options: unique), "crabigator")
        XCTAssertEqual(BoardProjects.displayLabel("samuelclay/NewsBlur", options: unique), "NewsBlur")
        XCTAssertEqual(BoardProjects.displayLabel("notes", options: unique), "notes")
        XCTAssertEqual(BoardProjects.displayLabel("samuelclay/crabigator", options: duplicate), "samuelclay/crabigator")
        XCTAssertEqual(BoardProjects.displayLabel("other/crabigator", options: duplicate), "other/crabigator")
        XCTAssertEqual(BoardProjects.displayLabel("samuelclay/NewsBlur", options: duplicate), "NewsBlur")
        XCTAssertEqual(BoardProjects.displayLabel("example/mobile"), "mobile")
        XCTAssertEqual(BoardProjects.displayLabel("Sessions", options: BoardProjects.options(keys: ["acme/Sessions"], selected: [])), "Sessions")
        let mixedDup = BoardProjects.options(keys: ["crabigator", "samuelclay/crabigator", "other/crabigator"], selected: [])
        XCTAssertEqual(BoardProjects.displayLabel("samuelclay/crabigator", options: mixedDup), "samuelclay/crabigator")
        XCTAssertEqual(BoardProjects.displayLabel("other/crabigator", options: mixedDup), "other/crabigator")
        XCTAssertEqual(BoardProjects.displayLabel("crabigator", options: mixedDup), "crabigator")

        let order = RosterOrder()
        var alphaPrefs = Preferences()
        alphaPrefs.grouping = "project"
        alphaPrefs.order = "alpha"
        let sCrab = Session(["session_id": "sc", "repo_owner": "samuelclay", "repo_name": "crabigator", "device_name": "Studio", "active": true, "prompts_changed_at": 100])
        let sApp = Session(["session_id": "sa", "repo_owner": "Tavus-Engineering", "repo_name": "app", "device_name": "Studio", "active": true, "prompts_changed_at": 50])
        order.update([sCrab, sApp], prs: [], prefs: alphaPrefs, now: 200, elapsed: 10)
        XCTAssertEqual(order.list.map(\.project), ["Tavus-Engineering/app", "samuelclay/crabigator"])

        var prefs = Preferences()
        XCTAssertTrue(prefs.boardProjects.isEmpty)
        XCTAssertTrue(prefs.includesProject("samuelclay/crabigator"))
        prefs.toggleProject("samuelclay/crabigator")
        prefs.toggleProject("notes")
        XCTAssertEqual(prefs.boardProjects, ["samuelclay/crabigator", "notes"])
        XCTAssertTrue(prefs.includesProject("SAMUELCLAY/CRABIGATOR"))
        XCTAssertTrue(prefs.includesProject("notes"))
        XCTAssertFalse(prefs.includesProject("samuelclay/NewsBlur"))
        let reloaded = try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs))
        XCTAssertEqual(reloaded.boardProjects, ["samuelclay/crabigator", "notes"])
        prefs.toggleProject("SAMUELCLAY/CRABIGATOR")
        XCTAssertEqual(prefs.boardProjects, ["notes"])
        prefs.clearProjects()
        XCTAssertTrue(prefs.boardProjects.isEmpty)

        let now = 10_000
        let crab = Session(["session_id": "a", "repo_owner": "samuelclay", "repo_name": "crabigator", "cwd": "/p/crabigator", "device_name": "Studio", "active": true, "prompts_changed_at": now - 60])
        let news = Session(["session_id": "b", "repo_owner": "samuelclay", "repo_name": "NewsBlur", "cwd": "/p/NewsBlur", "device_name": "Studio", "active": true, "prompts_changed_at": now - 60])
        let folder = Session(["session_id": "c", "cwd": "/tmp/scratch/", "device_name": "Studio", "active": true, "prompts_changed_at": now - 60])
        XCTAssertEqual(folder.projectKey, "scratch")
        prefs.boardProjects = ["samuelclay/crabigator", "scratch"]
        XCTAssertTrue(prefs.includesSession(crab, prs: [], now: now))
        XCTAssertFalse(prefs.includesSession(news, prs: [], now: now))
        XCTAssertTrue(prefs.includesSession(folder, prs: [], now: now))

        let prA = PullRequest(["owner": "samuelclay", "repo": "crabigator", "number": 1, "pr": ["title": "PR A", "state": "OPEN", "primary": true, "updated_at": now * 1000]])
        let prB = PullRequest(["owner": "samuelclay", "repo": "NewsBlur", "number": 2, "pr": ["title": "PR B", "state": "OPEN", "primary": true, "updated_at": now * 1000]])
        let sections = [RosterSection(machine: "Studio", project: "samuelclay/crabigator", age: .hour, sessions: [crab, news])]
        let grouped = groupBoardByPullRequest(sections, prsBySession: ["a": [prA, prB], "b": [prB]], now: now, includesProject: prefs.includesProject)
        XCTAssertEqual(grouped.flatMap(\.pullRequests).map(\.id), ["samuelclay/crabigator#1"])
        XCTAssertTrue(grouped.flatMap(\.sessions).isEmpty)

        // Bare repo names fold into their unique owner/repo instead of duplicating entries.
        let folded = BoardProjects.options(keys: ["newsblur", "samuelclay/NewsBlur", "samuelclay/crabigator"], selected: [])
        XCTAssertEqual(folded, [
            ProjectFilterOption(key: "samuelclay/crabigator", label: "crabigator"),
            ProjectFilterOption(key: "samuelclay/NewsBlur", label: "NewsBlur"),
        ])
        XCTAssertEqual(BoardProjects.chipLabel(selected: ["newsblur", "samuelclay/NewsBlur"], options: folded), "NewsBlur")
        prefs.boardProjects = ["samuelclay/NewsBlur"]
        XCTAssertTrue(prefs.includesProject("newsblur"))
        XCTAssertTrue(prefs.includesProject("samuelclay/NewsBlur"))
        XCTAssertFalse(prefs.includesProject("other/NewsBlur"))
        let fromAll = BoardProjects.options(keys: ["newsblur"], selected: [], allKeys: ["samuelclay/NewsBlur"])
        XCTAssertEqual(fromAll, [ProjectFilterOption(key: "samuelclay/NewsBlur", label: "NewsBlur")])
    }

    func testComputerColorsMatchEveryClient() {
        for (name, palette) in [("claybook", 220), ("claybook-m4", 208), ("claymac-studio", 69), ("claybook-tavus", 115), (" ClayMac-Studio.LOCAL ", 69), ("ClayMac Studio", 69), ("ClayBook M4", 208), ("ClayBook Tavus", 115)] {
            XCTAssertEqual(Crab.computerPalette(name), palette, name)
        }
    }

    func testParagraphReflowPreservesUncertainBoundaries() {
        let cases: [(String, String, String)] = [
            ("continuation 0", "  This paragraph describes the updated reading experience\ncontinuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("continuation 2", "  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("no margin evidence", "  This paragraph describes the updated reading experience\n  continuing with details on the following row.", "  This paragraph describes the updated reading experience\n  continuing with details on the following row."),
            ("short deliberate line", "  This is a short line\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This is a short line\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("sentence break", "  This paragraph describes the updated reading experience.\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience.\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("heading", "  This paragraph describes the updated reading experience:\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience:\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("blank line", "  This paragraph describes the updated reading experience\n\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\n\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("new sentence", "  This paragraph describes the updated reading experience\n  Continuing with another sentence.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\n  Continuing with another sentence.\n───────────────────────────────────────────────────────────"),
            ("bulleted list", "  - This paragraph describes the updated reading experience\n    continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  - This paragraph describes the updated reading experience\n    continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("numbered list", "  1. This paragraph describes the updated reading experience\n    continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  1. This paragraph describes the updated reading experience\n    continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("indented code", "    This paragraph describes the updated reading experience\n    continuing with details on the following row.\n───────────────────────────────────────────────────────────", "    This paragraph describes the updated reading experience\n    continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("fenced code", "  ```text\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n  ```\n───────────────────────────────────────────────────────────", "  ```text\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n  ```\n───────────────────────────────────────────────────────────"),
            ("tilde fence", "~~~\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n~~~\n───────────────────────────────────────────────────────────", "~~~\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n~~~\n───────────────────────────────────────────────────────────"),
            ("table", "  This paragraph | describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph | describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("aligned columns", "  This paragraph  describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph  describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("assignment", "  This paragraph = describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph = describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("shell prompt", "  $ This paragraph describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  $ This paragraph describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("hyphenated split", "  This paragraph describes the updated reading experience-\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience-\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("wide glyph", "  This paragraph describes the updated 界 reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated 界 reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("combining glyph", "  This paragraph describes the updatéd reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updatéd reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("emoji", "  This paragraph describes the updated 🦀 reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated 🦀 reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("unindented source", "This paragraph describes the updated reading experience\ncontinuing with details on the following row.\n───────────────────────────────────────────────────────────", "This paragraph describes the updated reading experience\ncontinuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("too wide", "  This paragraph describes the updated reading experience more text\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience more text\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("next word fits", "  This paragraph describes the updated reading experience\n  a short continuation\n─────────────────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\n  a short continuation\n─────────────────────────────────────────────────────────────────────"),
            ("uncertain word split", "  This paragraph describes the updated reading experience\ncontinuing with details on the following row.\n─────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\ncontinuing with details on the following row.\n─────────────────────────────────────────────────────────"),
            ("word boundary padding", "  This paragraph describes the updated reading experience \ncontinuing with details on the following row.\n─────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience continuing with details on the following row.\n─────────────────────────────────────────────────────────"),
            ("two matching margins", "  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.", "  This paragraph describes the updated reading experience continuing with details on the following row.\n\n  This paragraph describes the updated reading experience continuing with details on the following row."),
            ("different source widths", "  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n────────────────────────────────────────────────────────────────────────────────────────────────────\n\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n────────────────────────────────────────────────────────────────────────────────────────────────────\n\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("archive paragraph", "  Dashboard upsell: the rotating \"Reason to upgrade\" box can now pick Listen, and its upgrade button highlights the Listen\n  line in the modal. I tested that in Django by forcing it to pick Listen. Its reasons were never translated, so I\n  wrapped all ten for translation.\n\n──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────", "  Dashboard upsell: the rotating \"Reason to upgrade\" box can now pick Listen, and its upgrade button highlights the Listen line in the modal. I tested that in Django by forcing it to pick Listen. Its reasons were never translated, so I wrapped all ten for translation.\n\n──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────"),
            ("mixed fence", "```text\n~~~\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n```\n───────────────────────────────────────────────────────────", "```text\n~~~\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n```\n───────────────────────────────────────────────────────────"),
            ("short closing fence", "````text\n```\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n````\n───────────────────────────────────────────────────────────", "````text\n```\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n````\n───────────────────────────────────────────────────────────"),
            ("fence with trailing code", "```text\n``` still code\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n```\n───────────────────────────────────────────────────────────", "```text\n``` still code\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n```\n───────────────────────────────────────────────────────────"),
            ("shell command", "  git log --all --oneline --decorate --graph\n  git status --short\n─────────────────────────────────────────────", "  git log --all --oneline --decorate --graph\n  git status --short\n─────────────────────────────────────────────"),
            ("unknown command with flags", "  mytool log --all --oneline --decorate --graph\n  continuing with flags\n────────────────────────────────────────────────", "  mytool log --all --oneline --decorate --graph\n  continuing with flags\n────────────────────────────────────────────────"),
            ("python imports", "  from example.package.module import first, second\n  import another.package\n────────────────────────────────────────────────────", "  from example.package.module import first, second\n  import another.package\n────────────────────────────────────────────────────"),
            ("split URL", "  See the documentation at https://example.com/documentation/section\n  additional-details for this section\n────────────────────────────────────────────────────────────────────", "  See the documentation at https://example.com/documentation/section\n  additional-details for this section\n────────────────────────────────────────────────────────────────────"),
            ("path continuation", "  This paragraph describes the updated reading experience\n  path/fragment follows here\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\n  path/fragment follows here\n───────────────────────────────────────────────────────────"),
            ("identifier split", "  This paragraph describes the updated reading experience\n  continuation_of_identifier follows here\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\n  continuation_of_identifier follows here\n───────────────────────────────────────────────────────────"),
            ("distant rule", "  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n───────────────────────────────────────────────────────────", "  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n───────────────────────────────────────────────────────────"),
            ("matching tied margins", "───────────────────────────────────────────────────────────\n\n  This paragraph describes the updated reading experience\n  continuing with details on the following row.\n───────────────────────────────────────────────────────────", "───────────────────────────────────────────────────────────\n\n  This paragraph describes the updated reading experience continuing with details on the following row.\n───────────────────────────────────────────────────────────"),
            ("source width 40", "  This is prose about word word word\n  continuing with the next detail.\n────────────────────────────────────────", "  This is prose about word word word continuing with the next detail.\n────────────────────────────────────────"),
            ("source width 80", "  This is prose about word word word word word word word word word word word\n  continuing with the next detail.\n────────────────────────────────────────────────────────────────────────────────", "  This is prose about word word word word word word word word word word word continuing with the next detail.\n────────────────────────────────────────────────────────────────────────────────"),
            ("source width 122", "  This is prose about word word word word word word word word word word word word word word word word word word word word\n  continuing with the next detail.\n──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────", "  This is prose about word word word word word word word word word word word word word word word word word word word word continuing with the next detail.\n──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────")
        ]
        for (name, source, expected) in cases {
            let text = TerminalText.parse(source, size: 13, spacing: 1.5, wrap: true)
            XCTAssertEqual(text.string, expected, name)
            XCTAssertEqual(TerminalText.parse(source, size: 13, spacing: 1.5, wrap: false).string, source, "No-wrap: " + name)
        }
    }
    func testParagraphReflowPreservesANSIStylesAndLinks() {
        let first = "  This paragraph describes the updated reading experience"
        let source = "\u{1b}[2C\u{1b}[1m" + first.dropFirst(2).replacingOccurrences(of: " ", with: "\u{1b}[C") + "\u{1b}[0m\n\u{1b}[2C\u{1b}[31mcontinuing with \u{1b}]8;;https://example.com\u{7}linked text\u{1b}]8;;\u{7} and https://example.org.\n" + String(repeating: "─", count: first.count + 2)
        let text = TerminalText.parse(source, size: 13, spacing: 1.5, wrap: true)
        XCTAssertTrue(text.string.hasPrefix(first + " continuing with linked text"))
        let ns = text.string as NSString
        XCTAssertEqual(text.attribute(.foregroundColor, at: ns.range(of: "continuing").location, effectiveRange: nil) as? UIColor, TerminalText.palette(1))
        XCTAssertTrue((text.attribute(.font, at: 2, effectiveRange: nil) as? UIFont)?.fontDescriptor.symbolicTraits.contains(.traitBold) == true)
        XCTAssertEqual((text.attribute(.link, at: ns.range(of: "linked").location, effectiveRange: nil) as? URL)?.absoluteString, "https://example.com")
        XCTAssertEqual((text.attribute(.link, at: ns.range(of: "https://example.org").location, effectiveRange: nil) as? URL)?.absoluteString, "https://example.org")
    }
    @MainActor func testReflowUsesFewerRowsAndAdaptsToViewportChanges() {
        let rows = [
            "  Dashboard upsell: the rotating \"Reason to upgrade\" box can now pick Listen, and its upgrade button highlights the Listen",
            "  line in the modal. I tested that in Django by forcing it to pick Listen. Its reasons were never translated, so I",
            "  wrapped all ten for translation."
        ]
        let source = rows.joined(separator: "\n") + "\n" + String(repeating: "─", count: 122)
        let reflowed = TerminalText.parse(source, size: 13, spacing: 1.5, wrap: true)
        let unchanged = NSMutableAttributedString(attributedString: TerminalText.parse(source, size: 13, spacing: 1.5, wrap: false))
        let paragraph = NSMutableParagraphStyle()
        paragraph.minimumLineHeight = 19.5; paragraph.maximumLineHeight = 19.5; paragraph.lineBreakMode = .byWordWrapping
        unchanged.addAttribute(.paragraphStyle, value: paragraph, range: NSRange(location: 0, length: unchanged.length - 123))
        func height(_ text: NSAttributedString, width: CGFloat) -> CGFloat {
            let view = UITextView(usingTextLayoutManager: true)
            view.textContainerInset = .zero; view.textContainer.lineFragmentPadding = 0
            view.attributedText = text
            return view.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height
        }
        var savedRows = false
        for width: CGFloat in [240, 320, 500, 740, 240] {
            let before = height(unchanged, width: width), after = height(reflowed, width: width)
            XCTAssertLessThanOrEqual(after, before, "Width \(width)")
            savedRows = savedRows || after < before
        }
        XCTAssertTrue(savedRows)
        let cell = (" " as NSString).size(withAttributes: [.font: UIFont.monospacedSystemFont(ofSize: 13, weight: .regular)]).width
        let view = UITextView(usingTextLayoutManager: true)
        view.textContainerInset = .zero; view.textContainer.lineFragmentPadding = 0
        view.attributedText = reflowed
        for width: CGFloat in [240, 500, 740, 240] {
            view.frame = CGRect(x: 0, y: 0, width: width, height: 1000)
            view.layoutIfNeeded()
            var starts = [CGFloat: CGFloat]()
            for (offset, character) in reflowed.string.prefix(while: { $0 != "\n" }).enumerated() where character != " " {
                let caret = view.caretRect(for: view.position(from: view.beginningOfDocument, offset: offset)!)
                starts[caret.minY] = min(starts[caret.minY] ?? .greatestFiniteMagnitude, caret.minX)
            }
            XCTAssertGreaterThan(starts.count, 1)
            XCTAssertEqual((reflowed.attribute(.paragraphStyle, at: 2, effectiveRange: nil) as? NSParagraphStyle)?.headIndent, cell * 2)
            let firstLine = view.caretRect(for: view.position(from: view.beginningOfDocument, offset: 2)!).minX
            for x in starts.values { XCTAssertEqual(x, firstLine, accuracy: 0.5, "Every wrapped line aligns with the first line's two-space prefix") }
        }
    }
    func testModuleSummaryUsesWorkingTreeTotalsAndVisibleModules() {
        let session = Session(["id": "summary"])
        let data = SessionModuleData(session: session, details: [
            "git": ["files": [["path": "a", "additions": 12, "deletions": 3], ["path": "b", "additions": 8, "deletions": 4]]],
            "changes": ["by_language": [["changes": [["name": "symbol", "additions": 999]]]]]
        ])
        let prs = [PullRequest(["number": 1, "additions": 1000]), PullRequest(["number": 42, "primary": true])]
        let summary = ModuleSummary(data: data, prs: prs, prefs: Preferences())
        XCTAssertEqual(summary.prLabel, "PR #42 +1")
        XCTAssertEqual(summary.fileCount, 2)
        XCTAssertEqual(summary.additions, 20)
        XCTAssertEqual(summary.deletions, 7)
        var hidden = Preferences(); hidden.hidden.formUnion(["git", "prs"])
        XCTAssertTrue(ModuleSummary(data: data, prs: prs, prefs: hidden).isEmpty)
        XCTAssertTrue(ModuleSummary(data: SessionModuleData(session: session, details: [:]), prs: [], prefs: Preferences()).isEmpty)
        let clean = ModuleSummary(data: SessionModuleData(session: session, details: ["git": ["files": []]]), prs: [], prefs: Preferences())
        XCTAssertEqual(clean.fileCount, 0)
        XCTAssertNil(clean.additions)
        XCTAssertTrue(ModuleSummary(data: SessionModuleData(session: session, details: ["git": ["files": [], "is_repo": false]]), prs: [], prefs: Preferences()).isEmpty)
    }
    @MainActor func testTerminalRulesClipAtEachViewportWidthWithoutChangingText() {
        for symbol in ["-", "─", "━", "=", "x"] {
            let rule = String(repeating: symbol, count: 120)
            let source = "  \u{1b}[33m\(rule.prefix(60))\u{1b}[31m\(rule.suffix(60))\u{1b}[0m   \nInput\n" + rule + "\nAfter"
            let parsed = TerminalText.parse(source, size: 13, spacing: 1.5, wrap: true)
            XCTAssertEqual(parsed.string, "  " + rule + "\nInput\n" + rule + "\nAfter")
            XCTAssertEqual(parsed.attribute(.foregroundColor, at: 2, effectiveRange: nil) as? UIColor, TerminalText.palette(3))
            XCTAssertEqual(parsed.attribute(.foregroundColor, at: 62, effectiveRange: nil) as? UIColor, TerminalText.palette(1))
            let view = UITextView(usingTextLayoutManager: true)
            view.textContainerInset = .zero
            view.textContainer.lineFragmentPadding = 0
            view.attributedText = parsed
            for width: CGFloat in [140, 300, 140] {
                view.frame = CGRect(x: 0, y: 0, width: width, height: 500)
                view.layoutIfNeeded()
                func top(_ word: String) -> CGFloat {
                    let offset = (parsed.string as NSString).range(of: word).location
                    return view.caretRect(for: view.position(from: view.beginningOfDocument, offset: offset)!).minY
                }
                XCTAssertEqual(top("Input"), 19.5, accuracy: 1)
                XCTAssertEqual(top("After"), 58.5, accuracy: 1)
            }
        }
        for row in ["--", "----- title -----", "aaab", "   "] {
            let parsed = TerminalText.parse(row, size: 13, spacing: 1.5, wrap: true)
            if parsed.length > 0 {
                XCTAssertEqual((parsed.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle)?.lineBreakMode, .byWordWrapping)
            }
        }
    }
    func testModuleRecapsHidePlaceholdersAndUseSecondsForAges() {
        let empty = "The agent completed the turn without captured transcript output."
        let now = 1_800_000_000
        let selected = Session(["id": "recaps", "recap": ["headline": empty, "generated_at": now * 1000]])
        XCTAssertTrue(selected.recap.isEmpty)
        let details: [String: JSON] = [
            "recap": ["latest": ["headline": empty, "generated_at": now * 1000]],
            "recap_history": ["history": [["headline": "Shipped the fix", "generated_at": (now - 420) * 1000], ["headline": empty]]],
            "commit_history": ["history": [["subject": "Fix capture", "timestamp": now - 7200]]]]
        let data = SessionModuleData(session: selected, details: details)
        XCTAssertEqual(data.recap, "Shipped the fix")
        XCTAssertEqual(data.history.count, 1)
        XCTAssertEqual(ageText(data.recapAt, now: now), "7m ago")
        XCTAssertEqual(ageText(data.commits[0].int("timestamp"), now: now), "2h ago")
        let roster = Session(["id": "roster", "recap": ["headline": "Roster recap", "generated_at": (now - 420) * 1000]])
        XCTAssertEqual(SessionModuleData(session: roster, details: [:]).recapAt, now - 420)
        let pr = PullRequest(["owner": "o", "repo": "r", "number": 1, "updated_at": (now - 10800) * 1000])
        XCTAssertEqual(ageText(pr.updatedAt, now: now), "3h ago")
    }

    func testTerminalLinksSurviveColorsAndRejectExecutableSchemes() {
        let source = "🦀 \u{1b}]8;id=pr;https://example.com/pr;a=1\u{1b}\\Read \u{1b}[1mPR\u{1b}[0m\u{1b}]8;;\u{7} plain\n(https://example.com/a_\u{1b}[34m(b)).\n\u{1b}]8;;javascript:alert(1)\u{7}unsafe\u{1b}]8;;\u{7}"
        let text = TerminalText.parse(source, size: 13, spacing: 1.45, wrap: true)
        let ns = text.string as NSString
        func link(_ word: String) -> String? { (text.attribute(.link, at: ns.range(of: word).location, effectiveRange: nil) as? URL)?.absoluteString }
        XCTAssertEqual(text.string, "🦀 Read PR plain\n(https://example.com/a_(b)).\nunsafe")
        XCTAssertEqual(link("Read"), "https://example.com/pr;a=1")
        XCTAssertEqual(link("PR"), "https://example.com/pr;a=1")
        XCTAssertNil(link("plain"))
        XCTAssertEqual(link("https"), "https://example.com/a_(b)")
        XCTAssertNil(link(")."))
        XCTAssertNil(link("unsafe"))
    }
    @MainActor func testDisconnectedDesktopStopsWaitingAndClearsItsQuestion() {
        let stream = SessionStream()
        XCTAssertFalse(stream.desktopStatusKnown)
        stream.prompt = ["prompt_type": "question"]
        stream.receive(["type": "desktop_status", "connected": false])
        XCTAssertTrue(stream.desktopStatusKnown)
        XCTAssertFalse(stream.connected)
        XCTAssertNil(stream.prompt)
        XCTAssertFalse(stream.screenLoaded, "Disconnected must be shown even without a terminal frame")
        stream.receive(["type": "desktop_status", "connected": true])
        XCTAssertTrue(stream.connected)
        stream.stop()
        XCTAssertFalse(stream.desktopStatusKnown, "A new connection must not reuse stale presence")
    }

    func testModulesKeepTheLastRecapAndStructuredDiffsWhileRefreshing() throws {
        var prefs = Preferences()
        XCTAssertTrue(prefs.widgets)
        prefs.widgets = false
        XCTAssertFalse(try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs)).widgets)
        let selected = Session(["id": "modules", "state": "thinking", "recap": ["headline": "Roster recap"]])
        let data = SessionModuleData(session: selected, details: [
            "recap": ["status": "waiting"],
            "recap_history": ["history": [["headline": "Previous turn", "bullets": ["Keep this detail"]]]],
            "git": ["branch": "main", "files": [["path": "Session.swift", "status": "M", "additions": 12, "deletions": 3]]],
            "stats": ["prompts": 3, "tools": 9]])
        XCTAssertEqual(data.recap, "Previous turn")
        XCTAssertEqual(data.bullets, ["Keep this detail"])
        XCTAssertEqual(data.files.first?.name, "Session.swift")
        XCTAssertEqual(data.files.first?.additions, 12)
        XCTAssertEqual(data.stats.int("tools"), 9)
        XCTAssertEqual(SessionModuleData(session: selected, details: [:]).recap, "Roster recap")
    }
    func session(_ id: String, prompt: Int, machine: String = "Mac", state: String = "complete") -> Session {
        Session(["session_id": id, "title": id, "device_name": machine, "prompts_changed_at": prompt, "state": state, "active": true])
    }
    @MainActor func testPreviousPromptAtBottomSkipsCodexComposer() async throws {
        let placeholder = "Ask Codex to do anything"
        let turn = "\u{1b}[0m\u{1b}[48;2;59;60;65;2m› \u{1b}[22m"
        let composer = "\u{1b}[48;2;49;51;56;1m›\u{1b}[22m "
        let reset = "\u{1b}[0m"
        let history = (1...4).map { "\(turn)Submitted \($0)\(reset)" }.joined(separator: "\n")
        // A user can submit the exact placeholder text as a real turn.
        let output = Array(repeating: "Output row", count: 40).joined(separator: "\n")
        let screen = "\(turn)\(placeholder)\(reset)\n\(output)\n"
        var pinned = true
        let terminal = TerminalViewport(history: history, screen: "", preferences: Preferences(),
                                        pinned: Binding(get: { pinned }, set: { pinned = $0 }))
        let coordinator = terminal.makeCoordinator()
        let view = TerminalScrollView(frame: CGRect(x: 0, y: 0, width: 320, height: 300))
        coordinator.view = view
        view.layoutIfNeeded()
        func render(_ live: String) async throws {
            coordinator.parent.screen = live
            coordinator.update()
            for _ in 0..<100 where coordinator.appliedRevision != coordinator.revision {
                try await Task.sleep(for: .milliseconds(20))
            }
            XCTAssertEqual(coordinator.appliedRevision, coordinator.revision)
        }
        for input in ["\u{1b}[2m" + placeholder, "Unsent draft"] {
            try await render(screen + composer + input + reset + "\n  GPT-6 · ← for agents")
            XCTAssertEqual(view.previous.accessibilityLabel, "Previous prompt, 5 of 5, " + placeholder)
            XCTAssertTrue(view.nextPrompt.isHidden)
        }

        let text = view.text
        let submittedOffset = (text.text as NSString).range(of: "› " + placeholder).location
        let position = try XCTUnwrap(text.position(from: text.beginningOfDocument, offset: submittedOffset))
        let expectedY = text.caretRect(for: position).minY - 6
        coordinator.jump(view.previous)
        for _ in 0..<50 where view.isAnimatingScroll { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertEqual(text.contentOffset.y, expectedY, accuracy: 1)
        XCTAssertEqual(view.previous.accessibilityLabel, "Previous prompt, 4 of 5, Submitted 4")

        coordinator.jumpToBottom()
        for _ in 0..<50 where view.isAnimatingScroll { try await Task.sleep(for: .milliseconds(20)) }
        coordinator.parent.history = ""
        try await render("› Actual submission\nResponse\n› " + placeholder + "\n")
        XCTAssertEqual(view.previous.accessibilityLabel, "Previous prompt, 1 of 1, Actual submission")
        try await render("› " + placeholder + "\n  GPT-6 · ← for agents")
        XCTAssertTrue(view.previous.isHidden)
    }

    @MainActor func testPromptNumbersChangeAtEachCrossingDuringDragAndCoast() async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        let controller = UIViewController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        var pinned = true
        let rows = (1...6).map { prompt in
            (["› Prompt \(prompt)"] + (1...80).map { "Output row \($0)" }).joined(separator: "\n")
        }
        let terminal = TerminalViewport(history: rows.joined(separator: "\n"), screen: "", preferences: Preferences(),
                                        pinned: Binding(get: { pinned }, set: { pinned = $0 }))
        let coordinator = terminal.makeCoordinator()
        let view = TerminalScrollView(frame: CGRect(x: 0, y: 0, width: 320, height: 400))
        controller.view.addSubview(view)
        view.layoutIfNeeded()
        coordinator.view = view
        view.text.delegate = coordinator
        coordinator.update()
        for _ in 0..<100 where coordinator.appliedRevision == 0 { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertEqual(view.previous.accessibilityLabel, "Previous prompt, 6 of 6, Prompt 6")

        // Navigate back until the previous button offers prompt 2.
        for index in stride(from: 6, through: 3, by: -1) {
            XCTAssertEqual(view.previous.tag, index - 1)
            coordinator.jump(view.previous)
        }
        for _ in 0..<50 where view.isAnimatingScroll { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertEqual(view.previous.tag, 1)
        let text = view.text
        let offset = (text.text as NSString).range(of: "› Prompt 2").location
        let position = try XCTUnwrap(text.position(from: text.beginningOfDocument, offset: offset))
        let promptY = text.caretRect(for: position).minY
        func checkOffset(_ y: CGFloat, previous: Int, next: Int, line: UInt = #line) {
            text.setContentOffset(CGPoint(x: 0, y: y), animated: false)
            XCTAssertEqual(view.previous.accessibilityLabel, "Previous prompt, \(previous) of 6, Prompt \(previous)", line: line)
            XCTAssertEqual(view.nextPrompt.accessibilityLabel, "Next prompt, \(next) of 6, Prompt \(next)", line: line)
        }

        coordinator.scrollViewWillBeginDragging(text)
        XCTAssertEqual(view.previous.tag, 1)
        checkOffset(promptY + 3, previous: 2, next: 3)
        checkOffset(promptY - 3, previous: 1, next: 2)
        checkOffset(promptY + 3, previous: 2, next: 3)
        coordinator.scrollViewDidEndDragging(text, willDecelerate: true)
        checkOffset(promptY - 3, previous: 1, next: 2)
        coordinator.update()
        XCTAssertEqual(view.previous.tag, 0)
        coordinator.scrollViewDidEndDecelerating(text)
        XCTAssertEqual(view.previous.tag, 0)
    }

    @MainActor func testSmallScrollHoldsTheVisibleTerminalUntilReturningToBottom() async throws {
        var pinned = true
        let terminal = TerminalViewport(history: String(repeating: "Earlier output\n", count: 60),
                                        screen: "› Current prompt\nReading here\nWorking",
                                        preferences: Preferences(),
                                        pinned: Binding(get: { pinned }, set: { pinned = $0 }))
        let coordinator = terminal.makeCoordinator()
        let view = TerminalScrollView(frame: CGRect(x: 0, y: 0, width: 320, height: 360))
        let text = view.text
        text.isEditable = false
        text.delegate = coordinator
        coordinator.view = view
        view.layoutIfNeeded()
        coordinator.update()
        for _ in 0..<100 where coordinator.appliedRevision == 0 { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertGreaterThan(view.bottomOffset.y, 100)
        let visible = text.text
        // A frame is already being parsed when the user pulls back a few points.
        coordinator.parent.screen = "In flight"
        coordinator.update()
        coordinator.scrollViewWillBeginDragging(text)
        let readingY = view.bottomOffset.y - 4
        text.setContentOffset(CGPoint(x: 0, y: readingY), animated: false)
        coordinator.scrollViewDidEndDragging(text, willDecelerate: false)
        XCTAssertFalse(pinned)
        for frame in 1...4 {
            coordinator.parent.history = String(repeating: "Changed history\n", count: 60 + frame)
            coordinator.parent.screen = "› New prompt \(frame)\n" + String(repeating: "New line\n", count: frame)
            coordinator.update()
            try await Task.sleep(for: .milliseconds(50))
            XCTAssertTrue(text.text == visible, "Incoming output changed the text being read")
            XCTAssertEqual(text.contentOffset.y, readingY, accuracy: 0.1)
            XCTAssertFalse(view.bottomButton.isHidden)
        }
        // An explicit appearance change should restyle the text being read.
        coordinator.parent.preferences.fontSize += 1
        coordinator.update()
        for _ in 0..<100 where coordinator.rendering { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertEqual(coordinator.appliedStyle?.fontSize, coordinator.parent.preferences.fontSize)
        XCTAssertTrue(text.text == visible)
        // Returning by hand must catch up even if the session has gone quiet.
        coordinator.scrollViewWillBeginDragging(text)
        text.setContentOffset(view.bottomOffset, animated: false)
        coordinator.scrollViewDidEndDecelerating(text)
        for _ in 0..<100 where coordinator.appliedRevision != coordinator.revision { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertTrue(pinned)
        XCTAssertTrue(text.text.contains("New prompt 4"))
        XCTAssertEqual(text.contentOffset.y, view.bottomOffset.y, accuracy: 0.5)
    }

    @MainActor func testFollowButtonAnimatesWithoutUpdatesJumpingToTheEnd() async throws {
        if UIAccessibility.isReduceMotionEnabled { throw XCTSkip("Animation is disabled by Reduce Motion") }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 320, height: 400)
        let controller = UIViewController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        let terminal = TerminalViewport(history: "", screen: "", preferences: Preferences(), pinned: .constant(true))
        let coordinator = terminal.makeCoordinator()
        coordinator.wasPinned = false
        coordinator.style = terminal.preferences
        let view = TerminalScrollView(frame: window.bounds)
        controller.view.addSubview(view)
        coordinator.view = view
        view.text.delegate = coordinator
        view.text.text = (0..<200).map { "History row \($0)" }.joined(separator: "\n")
        view.layoutIfNeeded(); view.text.layoutIfNeeded()
        view.text.setContentOffset(.zero, animated: false)
        let bottom = view.text.contentSize.height - view.text.bounds.height
        XCTAssertGreaterThan(bottom, 0)
        coordinator.update()
        var intermediate = false
        for _ in 0..<20 {
            try await Task.sleep(for: .milliseconds(40))
            let offset = view.text.contentOffset.y
            if offset > 0 && offset < bottom - 1 { intermediate = true }
            // Unchanged live updates must not replace the animation with a jump.
            coordinator.update()
        }
        XCTAssertTrue(intermediate, "The terminal must pass through intermediate offsets")
        // TextKit refines its estimated document height as distant rows appear.
        let finalBottom = view.text.contentSize.height - view.text.bounds.height + view.text.adjustedContentInset.bottom
        XCTAssertEqual(view.text.contentOffset.y, finalBottom, accuracy: 1)
        XCTAssertFalse(view.isAnimatingScroll)
    }

    @MainActor func testFollowRequestedDuringCoastingRunsWhenIdleEvenWithoutNewOutput() {
        let terminal = TerminalViewport(history: "", screen: "", preferences: Preferences(), pinned: .constant(true))
        let coordinator = terminal.makeCoordinator()
        let view = TerminalScrollView(frame: CGRect(x: 0, y: 0, width: 320, height: 400))
        coordinator.view = view
        view.text.text = Array(repeating: "A history row", count: 200).joined(separator: "\n")
        view.layoutIfNeeded()
        view.text.layoutIfNeeded()
        XCTAssertGreaterThan(view.text.contentSize.height, view.text.bounds.height)
        view.text.setContentOffset(.zero, animated: false)
        // No new source revision: ending a coast must still honor the follow button.
        coordinator.scrollViewDidEndDecelerating(view.text)
        XCTAssertGreaterThan(view.text.contentOffset.y, 0)
        XCTAssertEqual(view.text.contentOffset.y, view.text.contentSize.height - view.text.bounds.height, accuracy: 1)
    }
    @MainActor func testScrollToBottomReachesEndWhenTextKitRefinesEstimatedHeight() async throws {
        if UIAccessibility.isReduceMotionEnabled { throw XCTSkip("Animation is disabled by Reduce Motion") }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 390, height: 600)
        let controller = UIViewController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { window.isHidden = true }

        let rule = String(repeating: "─", count: 200)
        let clippedTop = (0..<1000).map { _ in rule }.joined(separator: "\n") + "\n"
        let shortLines = (0..<6000).map { "\($0)" }.joined(separator: "\n") + "\n"
        let longHistory = clippedTop + shortLines
        let screen = "❯ Final prompt at the very bottom\n  Final response line 1\n  Final response line 2\n  Final response line 3\n"

        var pinned = true
        let terminal = TerminalViewport(history: longHistory, screen: screen, preferences: Preferences(),
                                        pinned: Binding(get: { pinned }, set: { pinned = $0 }))
        let coordinator = terminal.makeCoordinator()
        let view = TerminalScrollView(frame: window.bounds)
        view.text.isEditable = false
        view.text.textContainerInset = UIEdgeInsets(top: 16, left: 12, bottom: 16, right: 12)
        view.text.delegate = coordinator
        view.delegate = coordinator
        controller.view.addSubview(view)
        coordinator.view = view
        coordinator.update()
        for _ in 0..<200 where coordinator.appliedRevision != coordinator.revision {
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTAssertEqual(coordinator.appliedRevision, coordinator.revision)
        try await Task.sleep(for: .milliseconds(200))
        view.layoutIfNeeded()
        view.text.layoutIfNeeded()
        XCTAssertEqual(view.text.contentOffset.y, view.bottomOffset.y, accuracy: 2)

        // Unpin, jump to top, and tap the floating bottom button.
        pinned = false
        coordinator.update()
        view.text.setContentOffset(.zero, animated: false)
        try await Task.sleep(for: .milliseconds(100))

        coordinator.jumpToBottom()
        for _ in 0..<100 where view.isAnimatingScroll {
            try await Task.sleep(for: .milliseconds(20))
        }
        try await Task.sleep(for: .milliseconds(200))
        view.layoutIfNeeded()
        view.text.layoutIfNeeded()
        XCTAssertEqual(view.text.contentOffset.y, view.bottomOffset.y, accuracy: 2)

        // Shrinking the terminal height while pinned keeps the bottom visible.
        view.frame = CGRect(x: 0, y: 0, width: 390, height: 420)
        view.layoutIfNeeded()
        view.text.layoutIfNeeded()
        XCTAssertEqual(view.text.contentOffset.y, view.bottomOffset.y, accuracy: 2)
    }

    @MainActor func testSessionDetailButtonsReachBottomFromTopAndMiddle() async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 390, height: 844)
        let model = SessionModel()
        let stream = SessionStream()
        let session = Session(["session_id": "repro-session", "title": "Repro", "device_name": "Mac", "state": "complete", "active": true])
        stream.selected = session
        let rule = String(repeating: "─", count: 160)
        let topAndMiddle = (0..<1200).map { _ in rule }.joined(separator: "\n") + "\n"
        let bottomWrapped = (0..<400).map {
            "  \($0). " + Array(repeating: "wrapped prose words across many lines", count: 18).joined(separator: " ")
        }.joined(separator: "\n") + "\n"
        stream.history = topAndMiddle + bottomWrapped
        stream.screen = "❯ Final prompt\n  Done.\n"
        stream.historyLoaded = true
        stream.screenLoaded = true

        let hosting = UIHostingController(rootView: SessionDetail(model: model, stream: stream, wide: false, active: true, close: {}))
        window.rootViewController = hosting
        window.makeKeyAndVisible()
        defer { window.isHidden = true }

        try await Task.sleep(for: .milliseconds(600))
        func findTerminal(_ root: UIView) -> TerminalScrollView? {
            if let t = root as? TerminalScrollView { return t }
            for sub in root.subviews { if let found = findTerminal(sub) { return found } }
            return nil
        }
        let terminal = try XCTUnwrap(findTerminal(hosting.view))
        let text = terminal.text
        XCTAssertEqual(text.contentOffset.y, terminal.bottomOffset.y, accuracy: 2)

        // Scroll to the middle, then tap the floating bottom button.
        text.setContentOffset(CGPoint(x: 0, y: text.contentSize.height * 0.4), animated: false)
        (text.delegate as? UIScrollViewDelegate)?.scrollViewWillBeginDragging?(text)
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertFalse(terminal.bottomButton.isHidden)

        terminal.bottomButton.sendActions(for: .touchUpInside)
        try await Task.sleep(for: .milliseconds(700))
        XCTAssertEqual(text.contentOffset.y, terminal.bottomOffset.y, accuracy: 2)
        XCTAssertTrue(terminal.follow)
    }
    func testIndependentTextSizesPreserveSavedTerminalSettings() throws {
        let legacy = Data(#"{"fontSize":19,"lineSpacing":170,"columns":2,"terminalHeight":350,"wrap":false,"widgets":true,"sidebarRight":true,"showEnded":true,"grouping":"project","order":"alpha","density":"compact","hidden":["tools"]}"#.utf8)
        var prefs = try JSONDecoder().decode(Preferences.self, from: legacy)
        XCTAssertEqual(prefs.boardTextSize, 14)
        XCTAssertEqual(prefs.questionTextSize, 14)
        XCTAssertEqual(prefs.fontSize, 19)
        XCTAssertEqual(prefs.lineSpacing, 170)
        XCTAssertTrue(prefs.sidebarRight)
        XCTAssertTrue(prefs.groupByComputer)
        prefs.groupByComputer = false
        prefs.boardTextSize = 20
        prefs.questionTextSize = 22
        let restored = try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs))
        XCTAssertEqual(restored, prefs)
        XCTAssertEqual(restored.boardTextSize, 20)
        XCTAssertEqual(restored.questionTextSize, 22)
        XCTAssertFalse(restored.groupByComputer)
        XCTAssertEqual(restored.fontSize, 19)
    }
    func testOrderingKeepsLiveContentButOnlyMovesOnNewSessionsOrTenMinutes() {
        let order = RosterOrder(), prefs = Preferences()
        let a = session("a", prompt: 100), b = session("b", prompt: 90)
        order.update([a, b], prs: [], prefs: prefs, now: 100, elapsed: 0)
        order.update([a, session("b", prompt: 200)], prs: [], prefs: prefs, now: 200, elapsed: 20)
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["a", "b"])
        XCTAssertEqual(order.list.flatMap(\.sessions)[1].promptAt, 200)
        order.update([a, session("b", prompt: 200), session("c", prompt: 300)], prs: [], prefs: prefs, now: 300, elapsed: 30)
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["c", "b", "a"])
        order.update([session("a", prompt: 400), b, session("c", prompt: 300)], prs: [], prefs: prefs, now: 400, elapsed: 629)
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["c", "b", "a"])
        order.update([session("a", prompt: 400), b, session("c", prompt: 300)], prs: [], prefs: prefs, now: 400, elapsed: 630)
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["a", "c", "b"])
    }
    func testMachinesKeepTheirOriginalPlaceAfterDisappearing() {
        let order = RosterOrder(), prefs = Preferences()
        order.update([session("a", prompt: 30, machine: "First"), session("b", prompt: 20, machine: "Second")], prs: [], prefs: prefs, elapsed: 0)
        order.update([session("b", prompt: 40, machine: "Second")], prs: [], prefs: prefs, elapsed: 10)
        order.update([session("b", prompt: 40, machine: "Second"), session("a", prompt: 50, machine: "First")], prs: [], prefs: prefs, elapsed: 20)
        XCTAssertEqual(order.machines, ["First", "Second"])
        XCTAssertEqual(order.list.map(\.machine), ["First", "Second"])
    }
    func testComputerGroupingSwitchesBothViewsAndKeepsRealMachineNames() {
        let order = RosterOrder()
        var prefs = Preferences()
        let rows = [session("first-new", prompt: 99990, machine: "First"),
                    session("first-old", prompt: 99900, machine: "First"),
                    session("second", prompt: 99950, machine: "Second")]
        order.update(rows, prs: [], prefs: prefs, now: 100000, elapsed: 0)
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["first-new", "first-old", "second"])
        prefs.groupByComputer = false
        order.update(rows, prs: [], prefs: prefs, now: 100000, elapsed: 1)
        XCTAssertEqual(order.list.map(\.machine), [""])
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["first-new", "second", "first-old"])
        XCTAssertEqual(order.board.flatMap(\.sessions).map(\.id), ["first-new", "second", "first-old"])
        XCTAssertEqual(order.machines, ["First", "Second"])
        order.update(rows, prs: [], prefs: prefs, now: 100001, elapsed: 2)
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["first-new", "second", "first-old"])
        XCTAssertEqual(order.board.flatMap(\.sessions).map(\.id), ["first-new", "second", "first-old"])
        prefs.boardComputer = "Second"
        XCTAssertEqual(order.list.flatMap(\.sessions).filter { prefs.includesSession($0, prs: [], now: 100000) }.map(\.id), ["second"])
        prefs.groupByComputer = true
        order.update(rows, prs: [], prefs: prefs, now: 100002, elapsed: 3)
        XCTAssertEqual(order.list.map(\.machine), ["First", "Second"])
        XCTAssertEqual(order.board.map(\.machine), ["First", "Second"])
    }
    func testMixedComputersShareOnePullRequestBlock() {
        var prefs = Preferences(); prefs.groupByComputer = false
        let rows = [session("first", prompt: 99990, machine: "First"), session("second", prompt: 99900, machine: "Second")]
        let pr = PullRequest(["owner": "owner", "repo": "repo", "number": 1, "pr": ["primary": true]])
        let order = RosterOrder()
        order.update(rows, prs: [], prefs: prefs, now: 100000, elapsed: 0)
        let grouped = groupBoardByPullRequest(order.board, prsBySession: ["first": [pr], "second": [pr]], now: 100000)
        XCTAssertEqual(grouped.flatMap(\.pullRequests).count, 1)
        XCTAssertEqual(grouped.flatMap(\.pullRequests).flatMap(\.sessions).map(\.id), ["first", "second"])
    }
    func testCompletedAgeUsesPromptNotCompletionWhileWorkingStaysRecent() {
        let order = RosterOrder()
        var old = session("old", prompt: 100); old.completionAt = 10000
        order.update([old, session("working", prompt: 100, state: "thinking")], prs: [], prefs: Preferences(), now: 10000, elapsed: 0)
        XCTAssertEqual(order.board.first { $0.sessions.contains { $0.id == "old" } }?.age, .three)
        XCTAssertEqual(order.board.first { $0.sessions.contains { $0.id == "working" } }?.age, .hour)
    }
    func testNewPromptMovesIntoLastHourWithoutReorderingOtherRows() {
        let order = RosterOrder(), prefs = Preferences(), now = 100_000
        let recent = session("recent", prompt: now - 10)
        let otherRecent = session("other-recent", prompt: now - 20)
        let target = session("portal", prompt: now - 7200)
        var old = session("old", prompt: now - 8000)
        order.update([recent, otherRecent, target, old], prs: [], prefs: prefs, now: now, elapsed: 0)
        XCTAssertEqual(order.board.first { $0.sessions.contains { $0.id == target.id } }?.age, .three)

        // A quick response may already be complete when the next roster update arrives.
        let prompted = session("portal", prompt: now + 1)
        old.completionAt = now + 1
        order.update([prompted, old, otherRecent, recent], prs: [], prefs: prefs, now: now + 1, elapsed: 1)
        XCTAssertEqual(order.board.map(\.age), [.hour, .three])
        XCTAssertEqual(order.board.first?.sessions.map(\.id), ["recent", "other-recent", "portal"])
        XCTAssertEqual(order.board.last?.sessions.map(\.id), ["old"])
        XCTAssertEqual(order.list.flatMap(\.sessions).map(\.id), ["recent", "other-recent", "portal", "old"])

        order.update([prompted, old, otherRecent, recent], prs: [], prefs: prefs, now: now + 601, elapsed: 601)
        XCTAssertEqual(order.board.first?.sessions.first?.id, "portal")
    }
    func testWorkingSessionMovesUpBeforeItsPromptTimestampArrives() {
        let order = RosterOrder(), prefs = Preferences(), now = 100_000
        var target = session("portal", prompt: now - 7200)
        order.update([target], prs: [], prefs: prefs, now: now, elapsed: 0)
        target.state = "thinking"
        order.update([target], prs: [], prefs: prefs, now: now + 1, elapsed: 1)
        XCTAssertEqual(order.board.map(\.age), [.hour])
        target.state = "complete"; target.promptAt = now + 1
        order.update([target], prs: [], prefs: prefs, now: now + 3601, elapsed: 2)
        XCTAssertEqual(order.board.map(\.age), [.three])
    }
    func testWaitingSessionsAgeOnRefreshInBothBoardViews() {
        let now = 100_000
        for state in ["question", "permission"] {
            let order = RosterOrder()
            var target = session("waiting", prompt: now - 5 * 3600, state: "thinking")
            target.completionAt = target.promptAt
            let pr = PullRequest(["owner": "owner", "repo": "repo", "number": 1,
                                  "pr": ["primary": true], "sessions": [["session_id": target.id]]])
            order.update([target], prs: [pr], prefs: Preferences(), now: now, elapsed: 0)
            XCTAssertEqual(order.board.map(\.age), [.hour])
            target.state = state
            order.update([target], prs: [pr], prefs: Preferences(), now: now + 12, elapsed: 12)
            XCTAssertEqual(order.board.map(\.age), [.six])
            XCTAssertEqual(groupBoardByPullRequest(order.board, prsBySession: order.prsBySession, now: now + 12).map(\.age), [.six])
            XCTAssertTrue(target.attention, "Waiting must still show its attention indicator")
            var recentOnly = Preferences(); recentOnly.boardAgeHours = 1
            XCTAssertFalse(recentOnly.includesSession(target, prs: [pr], now: now + 12))

            // No new events: the next refresh must still advance the age band.
            order.update([target], prs: [pr], prefs: Preferences(), now: now + 3600, elapsed: 24)
            XCTAssertEqual(order.board.map(\.age), [.nine])
            XCTAssertEqual(groupBoardByPullRequest(order.board, prsBySession: order.prsBySession, now: now + 3600).map(\.age), [.nine])
        }
    }
    func testBoardFiltersMatchCliAgesAndKeepWorkingSessions() throws {
        var prefs = Preferences()
        XCTAssertEqual(prefs.boardAgeHours, 24)
        let now = 200_000
        var old = session("old", prompt: now - 7200)
        old.completionAt = now
        prefs.boardAgeHours = 1
        XCTAssertFalse(prefs.includesSession(old, prs: [], now: now))
        old.state = "thinking"
        XCTAssertTrue(prefs.includesSession(old, prs: [], now: now))
        old.state = "complete"; prefs.boardAgeHours = 3
        XCTAssertTrue(prefs.includesSession(old, prs: [], now: now))
        prefs.boardComputer = "Another Mac"
        XCTAssertFalse(prefs.includesSession(old, prs: [], now: now))
        prefs.boardComputer = ""; prefs.boardAgeHours = 0; prefs.boardRecaps = true; prefs.boardGrouping = "prs"
        XCTAssertTrue(prefs.includesSession(session("unknown", prompt: 0), prs: [], now: now))
        XCTAssertEqual(try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs)), prefs)
        for hours in Preferences.ageChoices where hours > 0 {
            prefs.boardAgeHours = hours
            XCTAssertTrue(prefs.includesActivity(now - hours * 3600 + 1, now: now))
            XCTAssertFalse(prefs.includesActivity(now - hours * 3600 - 1, now: now))
        }
    }
    func testGroupingByPRCombinesSessionsAcrossTimeBands() {
        let now = 200_000, first = session("first", prompt: 199_990), second = session("second", prompt: 192_800)
        let pr = PullRequest(["owner": "owner", "repo": "repo", "number": 1, "pr": ["title": "Shared PR", "primary": true]])
        let source = [RosterSection(machine: "Mac", project: "repo", age: .hour, sessions: [first]), RosterSection(machine: "Mac", project: "repo", age: .three, sessions: [second])]
        var prefs = Preferences(); prefs.boardAgeHours = 1
        let grouped = groupBoardByPullRequest(source, prsBySession: [first.id: [pr], second.id: [pr]], now: now) { prefs.includesActivity($0, now: now) }
        XCTAssertEqual(grouped.count, 1)
        XCTAssertEqual(grouped.first?.age, .hour)
        XCTAssertEqual(grouped.first?.pullRequests.first?.sessions.map(\.id), ["first", "second"])
        XCTAssertTrue(grouped.first?.sessions.isEmpty == true)
    }
    func testPRGroupsUseTheirOwnEventsOnlyWhenNoSessionHasPrompted() {
        let now = 200_000, never = session("never", prompt: 0)
        var primary = PullRequest(["owner": "owner", "repo": "repo", "number": 1, "pr": ["primary": true]])
        primary.updatedAt = now - 7200
        var secondary = PullRequest(["owner": "owner", "repo": "repo", "number": 2])
        secondary.updatedAt = now
        var prefs = Preferences(); prefs.boardAgeHours = 1
        let source = [RosterSection(machine: "Mac", project: "repo", age: .hour, sessions: [never])]
        XCTAssertTrue(groupBoardByPullRequest(source, prsBySession: [never.id: [primary, secondary]], now: now) { prefs.includesActivity($0, now: now) }.isEmpty)
        primary.updatedAt = now
        XCTAssertEqual(groupBoardByPullRequest(source, prsBySession: [never.id: [primary]], now: now).first?.age, .hour)
        let oldPrompt = [RosterSection(machine: "Mac", project: "repo", age: .three, sessions: [session("never", prompt: now - 7200)])]
        XCTAssertTrue(groupBoardByPullRequest(oldPrompt, prsBySession: [never.id: [primary]], now: now) { prefs.includesActivity($0, now: now) }.isEmpty)
    }
    func testMergedAndClosedPRsHideFromThePRBoard() {
        let merged = PullRequest(["owner": "owner", "repo": "repo", "number": 1,
            "pr": ["state": "MERGED", "primary": true],
            "sessions": [["session_id": "owner", "pr_primary": true]],
            "touching": [["session_id": "reader", "pr_primary": false]]])
        XCTAssertFalse(merged.visibleOnBoard(for: "owner"))
        XCTAssertFalse(merged.visibleOnBoard(for: "reader"))
        XCTAssertFalse(merged.isOpenForBoard)
        var closed = merged; closed.state = "CLOSED"
        XCTAssertFalse(closed.visibleOnBoard(for: "owner"))
        XCTAssertFalse(closed.isOpenForBoard)
        var watched = merged; watched.watched = true
        XCTAssertFalse(watched.visibleOnBoard(for: "reader"))
        var open = merged; open.state = "OPEN"
        XCTAssertTrue(open.visibleOnBoard(for: "owner"))
        XCTAssertTrue(open.visibleOnBoard(for: "reader"))
        XCTAssertTrue(open.isOpenForBoard)
        let source = [RosterSection(machine: "Mac", project: "owner/repo", age: .hour,
            sessions: [session("owner", prompt: 100), session("reader", prompt: 100)])]
        let groups = groupBoardByPullRequest(source, prsBySession: ["owner": [merged], "reader": [closed]], now: 100)
        XCTAssertTrue(groups.flatMap(\.pullRequests).isEmpty, "Merged and closed PRs stay off the PR board")
        XCTAssertEqual(groups.flatMap(\.sessions).map(\.id), ["owner", "reader"], "Active sessions stay on the board without merged PR rows")
    }
    func testWatchTargetsAndNewWatchRecency() {
        XCTAssertEqual(BoardActions.watchTarget("owner/repo#12")?.int("number"), 12)
        XCTAssertEqual(BoardActions.watchTarget("https://github.com/owner/repo/pull/12/files")?.text("repo"), "repo")
        XCTAssertNil(BoardActions.watchTarget("https://other.test/owner/repo/pull/12"))
        XCTAssertNil(BoardActions.watchTarget("owner/repo#0"))
        let watched = PullRequest(["owner": "owner", "repo": "repo", "number": 12, "updated_at": 100, "pr": ["watched": true]])
        XCTAssertEqual(watched.updatedAt, 100)
    }
    func testPromptTranslationForCheckboxesCustomAnswersAndGrok() throws {
        let q: JSON = ["question": "Choose", "multi_select": true, "allows_other": true, "options": [["label": "A"], ["label": "B"]]]
        let prompt: JSON = ["prompt_type": "question", "questions": [q], "cursor_row": 1]
        XCTAssertEqual(try PromptActions.action(prompt, option: 1).body.array("steps").first?.text("text"), "2")
        let custom = try PromptActions.action(prompt, text: "Elsewhere").body.array("steps")
        XCTAssertEqual(custom.map { $0.text("key", $0.text("text", $0.text("type"))) }, ["down", "down", "Elsewhere", "delay", "down", "enter"])
        var grok = prompt; grok["ui"] = "grok_card"
        XCTAssertEqual(try PromptActions.action(grok, option: 1).body.array("steps").map { $0.text("key") }, ["down", "space"])
        var single = q; single["multi_select"] = false; grok["questions"] = [single]
        XCTAssertEqual(try PromptActions.action(grok, text: "Custom").body.array("steps").last?.text("key"), "enter")
        XCTAssertThrowsError(try PromptActions.action(prompt, option: 9))
        XCTAssertThrowsError(try PromptActions.action(["prompt_type": "text", "state": "permission"], text: "yes"))
    }
    func testCustomAnswerReplacesTextAlreadyOnTheRow() throws {
        let q: JSON = ["question": "Which crust?", "allows_other": true, "options": [["label": "Thin"], ["label": "Thick"], ["label": "Stuffed"]]]
        let prompt: JSON = ["prompt_type": "question", "questions": [q], "current_question": 0, "cursor_row": 2]
        func steps(_ p: JSON) throws -> [String] { try PromptActions.action(p, text: "extra crispy").body.array("steps").map { $0.text("key", $0.text("text", $0.text("type"))) } }
        XCTAssertEqual(try steps(prompt), ["4", "extra crispy", "delay", "enter"])
        // Pressing 4 would send "extra" at once, so walk there and delete it from its end.
        var typed = prompt; typed["custom_text"] = "extra"
        let replace = ["\u{5}"] + Array(repeating: "backspace", count: 5) + ["extra crispy", "delay", "enter"]
        XCTAssertEqual(try steps(typed), ["down", "down"] + replace)
        typed["cursor_row"] = 4
        XCTAssertEqual(try steps(typed), replace)
    }
    func testCursorRepaintsKeepThePageButTicksAndPagesDoNot() {
        let q: JSON = ["question": "Toppings", "multi_select": true, "options": [["label": "A"], ["label": "B"]]]
        let seen: JSON = ["prompt_type": "question", "questions": [q, q], "current_question": 1, "cursor_row": 1, "checked": [1]]
        var moved = seen; moved["cursor_row"] = 3
        XCTAssertTrue(PromptActions.samePage(seen, moved))
        var ticked = seen; ticked["checked"] = [1, 2]
        XCTAssertFalse(PromptActions.samePage(seen, ticked), "A tick changes what Submit sends")
        var next = seen; next["current_question"] = 0
        XCTAssertFalse(PromptActions.samePage(seen, next))
        var review = seen; review["review"] = [JSON]()
        XCTAssertFalse(PromptActions.samePage(seen, review))
    }
    func testReviewAndPermissionNeverUseGenericFreeText() throws {
        let review: JSON = ["prompt_type": "question", "review": [:]]
        XCTAssertEqual(try PromptActions.action(review, option: 0).body.array("steps").first?.text("text"), "1")
        let permission: JSON = ["prompt_type": "permission", "options": [["label": "Allow", "value": "y"]]]
        XCTAssertEqual(try PromptActions.action(permission, option: 0).body.text("text"), "y")
        XCTAssertFalse(PromptActions.allowsText(permission))
    }
    func testTerminalModifiersMatchDesktop() {
        XCTAssertEqual(terminalKey("←", shift: true), "\u{1b}[1;2D")
        XCTAssertEqual(terminalKey("↑", shift: true, control: true, alt: true), "\u{1b}[1;8A")
        XCTAssertEqual(terminalKey("⌫", alt: true), "\u{1b}\u{7f}")
        XCTAssertEqual(terminalKey("Enter", shift: true), "\u{1b}[13;2u")
        XCTAssertEqual(terminalKey("c", control: true), "\u{3}")
        XCTAssertEqual(terminalKey("Tab", shift: true), "\u{1b}[Z")
    }
    func testPairingRejectsCredentialAndPathInjection() throws {
        XCTAssertEqual(try API.origin(" https://example.com/ "), "https://example.com")
        for origin in ["http://example.com", "https://user:secret@example.com", "https://example.com/path", "https://example.com?secret=1", "https://example.com#fragment"] { XCTAssertThrowsError(try API.origin(origin)) }
        XCTAssertEqual(API.pairingCode("abcdefghi"), "ABC-DEF-GHI")
        XCTAssertEqual(API.pairingCode("https://drinkcrabigator.com/dashboard?setup=k7mq2p9wx"), "K7M-Q2P-9WX")
        XCTAssertEqual(API.pairingCode("crabigator://pair?code=abc-def-ghi"), "ABC-DEF-GHI")
        XCTAssertEqual(API.pairingCode("crabigator://pair?t=rawToken12345&d=desk-1"), "rawToken12345")
        XCTAssertEqual(API.pairingToken(from: URL(string: "crabigator://pair?t=tok_abc123&d=d1")!), "tok_abc123")
        XCTAssertEqual(API.pairingToken(from: URL(string: "crabigator://pair?code=ab1cd2ef3")!), "AB1-CD2-EF3")
        let crossHost = try API.pairingRequest(code: "abcdefghi", origin: "https://self-host.example/", mobileID: "m1", name: "iPhone", existingOrigin: "https://drinkcrabigator.com", existingToken: "old-secret")
        XCTAssertNil(crossHost.value(forHTTPHeaderField: "Authorization"))
        let sameHost = try API.pairingRequest(code: "abcdefghi", origin: "https://drinkcrabigator.com/", mobileID: "m1", name: "iPhone", existingOrigin: "https://drinkcrabigator.com", existingToken: "same-secret")
        XCTAssertEqual(sameHost.value(forHTTPHeaderField: "Authorization"), "Bearer same-secret")
        let pasted = API.formatPairingInput("https://drinkcrabigator.com/dashboard?setup=k7m-q2p-9wx")
        XCTAssertEqual(pasted.text, "K7M-Q2P-9WX")
        XCTAssertTrue(pasted.extractedFromURL)
        let typed = API.formatPairingInput("ab12")
        XCTAssertEqual(typed.text, "AB1-2")
        XCTAssertFalse(typed.extractedFromURL)
    }
    @MainActor func testSampleWorkspaceAnswersPromptAndResetsOffline() {
        let workspace = SampleWorkspace()
        XCTAssertEqual(workspace.needsYouCount(), 2)
        XCTAssertEqual(workspace.sessions.first { $0.id == "sample-retry" }?.flow?.waiting, true)
        workspace.answer(sessionID: "sample-retry", optionIndex: 0)
        XCTAssertEqual(workspace.needsYouCount(), 1)
        XCTAssertNil(workspace.prompts["sample-retry"])
        let updated = workspace.sessions.first { $0.id == "sample-retry" }
        XCTAssertEqual(updated?.state, "thinking")
        XCTAssertEqual(updated?.flow?.waiting, false)
        XCTAssertTrue(workspace.screens["sample-retry", default: ""].contains("Exponential backoff"))
        XCTAssertTrue(workspace.hasChanges)
        workspace.sendMessage(sessionID: "sample-retry", text: "Show the tests")
        XCTAssertTrue(workspace.screens["sample-retry", default: ""].contains("your message stayed on this device"))
        workspace.reset()
        XCTAssertEqual(workspace.needsYouCount(), 2)
        XCTAssertNotNil(workspace.prompts["sample-retry"])
        XCTAssertFalse(workspace.hasChanges)
    }
    func testTerminalStylesSpacingAndTrim() {
        let text = TerminalText.parse("\u{1b}[2mDim\u{1b}[1mBold\u{1b}[22mPlain\u{1b}[38;5;208mOrange\u{1b}[0m\tX   \nY\u{1b}[4CZ", size: 13, spacing: 1.45, wrap: true)
        XCTAssertEqual(text.string, "DimBoldPlainOrange      X\nY    Z")
        XCTAssertEqual((text.attribute(.foregroundColor, at: 0, effectiveRange: nil) as? UIColor)?.cgColor.alpha, 0.5)
        XCTAssertEqual((text.attribute(.foregroundColor, at: 3, effectiveRange: nil) as? UIColor)?.cgColor.alpha, 1)
        XCTAssertEqual(text.attribute(.foregroundColor, at: 12, effectiveRange: nil) as? UIColor, TerminalText.palette(208))
    }
    func testSpinnerFramesHaveStableAdvancesAndLineHeight() {
        XCTAssertNotNil(UIFont(name: "NotoSansSymbols2-Regular", size: 13), "The bundled symbol font must be registered")
        for size: CGFloat in [10, 13, 20] {
            let font = UIFont.monospacedSystemFont(ofSize: size, weight: .regular)
            let expected = (" " as NSString).size(withAttributes: [.font: font]).width
            var heights: [CGFloat] = []
            for symbol in ["·", "✢", "✳", "✶", "✻", "✽", "⏵"] {
                let parsed = TerminalText.parse(symbol + " Bash", size: size, spacing: 1.45, wrap: true)
                let attributes = parsed.attributes(at: 0, effectiveRange: nil)
                let advance = (symbol as NSString).size(withAttributes: [.font: attributes[.font]!]).width + (attributes[.kern] as? CGFloat ?? 0)
                XCTAssertEqual(advance, expected, accuracy: 0.01)
                let paragraph = attributes[.paragraphStyle] as! NSParagraphStyle
                heights.append(paragraph.maximumLineHeight)
                XCTAssertEqual(paragraph.minimumLineHeight, paragraph.maximumLineHeight)
            }
            XCTAssertEqual(Set(heights).count, 1)
        }
    }
    func testCompletionOpensTheSessionAndSurvivesPromptCleanup() {
        let id = "12345678-abcdef"
        let content = NotificationContent.completion(["platform": "codex", "title": "Fix sync"], id: id)
        XCTAssertEqual(content.title, "Codex finished")
        XCTAssertEqual(content.body, "Fix sync")
        XCTAssertEqual(content.threadIdentifier, id)
        XCTAssertNotNil(content.sound)
        XCTAssertTrue(content.categoryIdentifier.isEmpty)
        XCTAssertEqual(NotificationContent.targetSession(content.userInfo), id)
        XCTAssertEqual(NotificationContent.targetSession(["session_id": id]), id)
        let request = UNNotificationRequest(identifier: "done", content: content, trigger: nil)
        XCTAssertTrue(NotificationContent.resolvedRequests([request], by: ["session_id": id, "resolved_revision": 7]).isEmpty)
        let fallback = NotificationContent.completion([:], id: id)
        XCTAssertEqual(fallback.title, "Turn complete")
        XCTAssertTrue(fallback.body.contains("12345678"))
    }
    func testCompletionCleanupMatchesOnlyTheRequestedTurnOrSession() {
        func done(_ id: String, _ turn: String) -> UNNotificationRequest {
            UNNotificationRequest(identifier: turn, content: NotificationContent.completion([:], id: id, turn: turn), trigger: nil)
        }
        let prompt = NotificationContent.content(["state": "permission", "prompt_revision": 6], id: "a")
        let requests = [done("a", "old"), done("a", "new"), done("b", "other"),
                        UNNotificationRequest(identifier: "permission", content: prompt, trigger: nil)]
        XCTAssertEqual(NotificationContent.completionRequests(requests), ["old", "new", "other"])
        XCTAssertEqual(NotificationContent.completionRequests(requests, id: "a"), ["old", "new"])
        XCTAssertEqual(NotificationContent.completionRequests(requests, id: "a", turn: "old"), ["old"])
        XCTAssertTrue(NotificationContent.completionRequests(requests, id: "b", turn: "old").isEmpty)
        XCTAssertEqual(NotificationContent.staleCompletions(requests, id: "a", snapshot: ["completion_id": "new"]), ["old"])
        XCTAssertEqual(NotificationContent.staleCompletions(requests, id: "a", snapshot: ["completion_id": NSNull()]), ["old", "new"])
        XCTAssertTrue(NotificationContent.staleCompletions(requests, id: "a", snapshot: [:]).isEmpty)
    }
    func testNotificationsUseRevisionSilentDefaultAndGuardPermissionReplies() {
        let defaults = Credentials.defaults
        let oldSound = defaults.object(forKey: "notificationSound")
        defer { defaults.set(oldSound, forKey: "notificationSound") }
        defaults.removeObject(forKey: "notificationSound")
        let content = NotificationContent.content(["title": "Session", "state": "permission", "prompt_revision": 42], id: "session")
        #if targetEnvironment(macCatalyst)
        XCTAssertNotNil(content.sound)
        #else
        XCTAssertNil(content.sound)
        #endif
        XCTAssertEqual(content.userInfo["revision"] as? Int, 42)
        XCTAssertEqual(content.categoryIdentifier, NotificationContent.category)
        XCTAssertEqual(content.threadIdentifier, "session")
    }
    func testQuestionSoundFollowsAnExplicitMuteAndDefaultsOn() {
        let defaults = Credentials.defaults
        let oldQuestion = defaults.object(forKey: "questionSound"), oldSound = defaults.object(forKey: "notificationSound")
        defer {
            defaults.set(oldQuestion, forKey: "questionSound")
            defaults.set(oldSound, forKey: "notificationSound")
        }
        defaults.removeObject(forKey: "questionSound")
        defaults.removeObject(forKey: "notificationSound")
        let question: JSON = ["state": "question"]
        XCTAssertNotNil(NotificationContent.content(question, id: "q").sound)
        defaults.set(false, forKey: "notificationSound")
        XCTAssertNil(NotificationContent.content(question, id: "q").sound)
        defaults.set(true, forKey: "questionSound")
        XCTAssertNotNil(NotificationContent.content(question, id: "q").sound)
        XCTAssertNil(NotificationContent.content(["state": "permission"], id: "p").sound)
    }
    func testNotificationBodyListsEveryChoiceAfterTheQuestion() {
        let labels = ["Thin", "Thick", "Stuffed", "Deep dish", "Gluten free", "Cauliflower"]
        let snapshot: JSON = ["prompt_revision": 3, "prompt": ["prompt_type": "question", "questions": [["question": "Which pizza crust?", "options": labels.map { ["label": $0] }]]]]
        XCTAssertEqual(NotificationContent.content(snapshot, id: "s").body, "Which pizza crust?\n" + labels.joined(separator: " · "))
    }
    func testDelayedResolutionRemovesOnlyAnsweredRevisionsFromItsSession() {
        let fallback = UNMutableNotificationContent()
        fallback.userInfo = ["session_id": "session"]
        let otherFallback = UNMutableNotificationContent()
        otherFallback.userInfo = ["session_id": "other-session"]
        let requests = [("old", "session", 4), ("answered", "session", 5), ("new", "session", 6), ("other", "other-session", 4)].map { name, session, revision in
            UNNotificationRequest(identifier: name, content: NotificationContent.content(["prompt_revision": revision], id: session), trigger: nil)
        } + [
            UNNotificationRequest(identifier: "fallback", content: fallback, trigger: nil),
            UNNotificationRequest(identifier: "other-fallback", content: otherFallback, trigger: nil),
        ]
        XCTAssertEqual(NotificationContent.resolvedRequests(requests, by: ["session_id": "session", "resolved_revision": 5]), ["old", "answered", "fallback"])
        XCTAssertTrue(NotificationContent.resolvedRequests(requests, by: ["session_id": "session"]).isEmpty)
        XCTAssertTrue(NotificationContent.resolvedRequests(requests, by: ["session_id": "session", "resolved_revision": -1]).isEmpty)
    }

    func testSilentReplacementUpdatesOnPageChangeAndSkipsCursorMoves() {
        let questions: [JSON] = [
            ["question": "First?", "options": [["label": "A"], ["label": "B"]]],
            ["question": "Second?", "options": [["label": "C"], ["label": "D"]]],
        ]
        let q1: JSON = ["title": "Session", "state": "question", "attention_pending": true, "desktop_connected": true,
                        "prompt_revision": 10, "prompt": ["prompt_type": "question", "current_question": 0, "cursor_row": 1, "questions": questions]]
        let q1Cursor: JSON = ["title": "Session", "state": "question", "attention_pending": true, "desktop_connected": true,
                              "prompt_revision": 11, "prompt": ["prompt_type": "question", "current_question": 0, "cursor_row": 2, "questions": questions]]
        let q2: JSON = ["title": "Session", "state": "question", "attention_pending": true, "desktop_connected": true,
                        "prompt_revision": 12, "prompt": ["prompt_type": "question", "current_question": 1, "cursor_row": 1, "questions": questions]]
        let review: JSON = ["title": "Session", "state": "question", "attention_pending": true, "desktop_connected": true,
                            "prompt_revision": 13, "prompt": ["prompt_type": "question", "review": [["question": "First?", "answer": "A"]], "questions": questions]]
        let deliveredQ1 = [UNNotificationRequest(identifier: "s1", content: NotificationContent.content(q1, id: "s1"), trigger: nil)]
        let deliveredQ2 = [UNNotificationRequest(identifier: "s1", content: NotificationContent.content(q2, id: "s1", silent: true), trigger: nil)]

        XCTAssertFalse(NotificationContent.needsReplacement(delivered: [], id: "s1", snapshot: q2))
        XCTAssertFalse(NotificationContent.needsReplacement(delivered: deliveredQ1, id: "s1", snapshot: q1))
        XCTAssertFalse(NotificationContent.needsReplacement(delivered: deliveredQ1, id: "s1", snapshot: q1Cursor))
        XCTAssertTrue(NotificationContent.needsReplacement(delivered: deliveredQ1, id: "s1", snapshot: q2))
        XCTAssertTrue(NotificationContent.needsReplacement(delivered: deliveredQ2, id: "s1", snapshot: review))
        XCTAssertFalse(NotificationContent.needsReplacement(delivered: deliveredQ2, id: "s1", snapshot: q1))

        let silentQ2 = NotificationContent.content(q2, id: "s1", silent: true)
        XCTAssertNil(silentQ2.sound)
        XCTAssertEqual(silentQ2.interruptionLevel, .passive)
        XCTAssertEqual(silentQ2.subtitle, "Question 2 of 2")
        XCTAssertNotNil(silentQ2.userInfo["page_id"] as? String)
    }

    @MainActor func testNotificationStreamActionClassifiesSessionEvents() {
        XCTAssertEqual(Notifications.streamAction(for: ["type": "connected"]), .reconcileAll)
        XCTAssertEqual(Notifications.streamAction(for: ["type": "attention_cleared", "session": ["id": "s1", "resolved_revision": 12]]), .removeResolved(id: "s1", revision: 12))
        XCTAssertEqual(Notifications.streamAction(for: ["type": "attention_cleared", "session": ["id": "s1"]]), .reconcile(id: "s1"))
        XCTAssertEqual(Notifications.streamAction(for: ["type": "prompt_updated", "session": ["id": "s1", "prompt_revision": 13]]), .reconcile(id: "s1"))
        XCTAssertEqual(Notifications.streamAction(for: ["type": "question", "session": ["id": "s1"]]), .watch)
        XCTAssertEqual(Notifications.streamAction(for: ["type": "updated", "session": ["id": "s1", "state": "permission"]]), .watch)
        XCTAssertEqual(Notifications.streamAction(for: ["type": "updated", "session": ["id": "s1", "state": "thinking"]]), .reconcile(id: "s1"))
        XCTAssertEqual(Notifications.streamAction(for: ["type": "updated", "session": ["id": "s1", "is_active": false]]), .remove(id: "s1"))
        XCTAssertEqual(Notifications.streamAction(for: ["type": "updated", "session": ["id": "s1", "ended_at": 12345]]), .remove(id: "s1"))
        XCTAssertEqual(Notifications.streamAction(for: ["type": "deleted", "session": ["id": "s1"]]), .remove(id: "s1"))
        XCTAssertNil(Notifications.streamAction(for: ["type": "updated", "session": ["id": "s1", "completions_changed_at": 999]]))
    }
    func testNotificationCategoriesRemoveDuplicateActionsIncludingOldNotifications() {
        let categories = NotificationContent.categories()
        XCTAssertTrue(categories.contains { $0.identifier == "CRABIGATOR_PROMPT_SLOT_0" })
        XCTAssertTrue(categories.contains { $0.identifier == "CRABIGATOR_PROMPT_3_1" })
        XCTAssertTrue(categories.allSatisfy { $0.actions.isEmpty })
        XCTAssertEqual(NotificationContent.choice("option_2@7@session", id: "session"), .init(option: 2, revision: 7))
        XCTAssertNil(NotificationContent.choice("option_2@7@session", id: "other"))
    }
    @MainActor func testPhoneReturnSendsOnceAndPastedLinesStayIntact() {
        let view = ReturnTextView()
        var sends = 0
        view.onReturn = { sends += 1 }
        XCTAssertEqual(view.returnKeyType, .send)
        view.insertText("Hello")
        view.insertText("\n")
        XCTAssertEqual(sends, 1)
        XCTAssertEqual(view.text, "Hello")
        view.insertText(" first\nsecond")
        XCTAssertEqual(view.text, "Hello first\nsecond")
        XCTAssertEqual(sends, 1)
    }
    func testContentExtensionListsEveryPromptCategory() throws {
        let plugin = try XCTUnwrap(Bundle.main.builtInPlugInsURL?.appendingPathComponent("NotificationContentExtension.appex"))
        let info = try XCTUnwrap(Bundle(url: plugin)?.infoDictionary?["NSExtension"] as? [String: Any])
        let categories = (info["NSExtensionAttributes"] as? [String: Any])?["UNNotificationExtensionCategory"] as? [String]
        XCTAssertEqual(Set(categories ?? []), Set(NotificationContent.extensionCategories))
    }
    func testMultiSelectSubmitTicksEveryChangedBoxThenSubmits() throws {
        let q: JSON = ["question": "Toppings", "multi_select": true, "options": [["label": "A"], ["label": "B"], ["label": "C"]]]
        let prompt: JSON = ["prompt_type": "question", "questions": [q], "cursor_row": 1, "checked": [2]]
        let steps = try PromptActions.action(prompt, submit: true, toggling: [0, 1]).body.array("steps")
        XCTAssertEqual(steps.map { $0.text("key", $0.text("text")) }, ["1", "2", "down", "down", "down", "down", "enter"])
        var grok = prompt; grok["ui"] = "grok_card"
        XCTAssertEqual(try PromptActions.action(grok, submit: true, toggling: [2]).body.array("steps").map { $0.text("key") }, ["down", "down", "space", "enter"])
        var single = q; single["multi_select"] = false
        XCTAssertThrowsError(try PromptActions.action(["prompt_type": "question", "questions": [single]], submit: true, toggling: [0]))
    }
    func testWaitingTasksStayActiveUntilTheSessionEnds() {
        var task = Session([
            "id": "tasks", "state": "waiting_on_tasks", "active": true, "prompts_changed_at": 10,
            "topline": ["text": "Running tests", "kind": "working", "needs_you": true, "done": true]
        ])
        XCTAssertEqual(task.statusLabel, "Waiting on tasks")
        XCTAssertTrue(task.isWorking)
        XCTAssertFalse(task.attention)
        XCTAssertEqual(task.boardActivity(500, prs: []), 500)
        XCTAssertEqual(toplineActivity(task, now: 500), 500)
        XCTAssertEqual(toplineRank(task), 3)
        XCTAssertFalse(toplineNeedsYou(task))
        XCTAssertFalse(toplineIsDone(task))
        let bands = buildToplineBands(sessions: [task], prsBySession: [:], preferences: Preferences(), query: "", now: 500)
        XCTAssertEqual(bands.activeRecent.first?.canMarkDone, false)
        task.active = false
        XCTAssertEqual(task.statusLabel, "Ended")
        XCTAssertFalse(task.isWorking)
        XCTAssertEqual(task.boardActivity(500, prs: []), 10)
    }

    func testToplineBandsPrioritizeAsksAndExcludeEndedSessions() {
        let now = 2_000_000
        let ask = Session([
            "session_id": "s-ask", "state": "question", "active": true, "title": "Old ask",
            "repo_owner": "samuelclay", "repo_name": "NewsBlur", "device_name": "Studio",
            "prompts_changed_at": now - 10_000,
            "topline": ["text": "Grandfather old plans or migrate?", "kind": "ask", "needs_you": true, "updated_at": now],
        ])
        let working = Session([
            "session_id": "s-work", "state": "thinking", "active": true, "title": "Crabigator",
            "repo_owner": "samuelclay", "repo_name": "crabigator", "device_name": "ClayBook",
            "prompts_changed_at": now - 60,
            "topline": ["text": "Building Topline board view", "kind": "working", "needs_you": true, "updated_at": now],
        ])
        let endedWithNeeds = Session([
            "session_id": "s-dead", "state": "complete", "active": false, "title": "Dead session",
            "repo_owner": "samuelclay", "repo_name": "NewsBlur", "device_name": "Studio",
            "prompts_changed_at": now - 600,
            "topline": ["text": "Old question from dead session", "kind": "ask", "needs_you": true, "updated_at": now],
        ])
        let done = Session([
            "session_id": "s-done", "state": "complete", "active": true, "title": "Android bug",
            "repo_owner": "samuelclay", "repo_name": "NewsBlur", "device_name": "Studio",
            "prompts_changed_at": now - 900,
            "topline": ["text": "PR #2251 green and clean", "kind": "ready", "needs_you": false, "updated_at": now],
        ])
        var prefs = Preferences()
        prefs.boardAgeHours = 1 // 1h window; live ask stays pinned, dead session stays hidden.
        let bands = buildToplineBands(
            sessions: [done, working, endedWithNeeds, ask],
            prsBySession: [:],
            preferences: prefs,
            query: "",
            now: now
        )
        XCTAssertEqual(bands.needsYou.map(\.id), ["s-ask"])
        XCTAssertEqual(bands.needsYou.first?.text, "Grandfather old plans or migrate?")
        XCTAssertEqual(bands.activeRecent.map(\.id), ["s-work", "s-done"])
    }
    @MainActor
    func testToplineHandledAppliesOnlyToRecapAsksAndNeverLivePrompts() {
        let now = Int(Date().timeIntervalSince1970)
        let liveQuestion = Session([
            "session_id": "s-live-q", "state": "question", "active": true, "title": "Auth",
            "prompts_changed_at": now - 60,
            "topline": ["text": "Allow pushing to main?", "kind": "ask", "needs_you": true, "updated_at": now],
        ])
        let livePerm = Session([
            "session_id": "s-live-p", "state": "permission", "active": true, "title": "Deploy",
            "prompts_changed_at": now - 50,
            "topline": ["text": "Run wrangler deploy?", "kind": "ask", "needs_you": true, "updated_at": now],
        ])
        let recapAsk = Session([
            "session_id": "s-recap", "state": "complete", "active": true, "title": "Variants",
            "prompts_changed_at": now - 120,
            "topline": ["text": "Pick one of 6 Needs You variants", "kind": "ask", "needs_you": true, "updated_at": now],
        ])
        let alreadyHandled = Session([
            "session_id": "s-handled", "state": "complete", "active": true, "title": "Old",
            "prompts_changed_at": now - 180,
            "topline": ["text": "Merge PR #2444 after CI?", "kind": "done", "needs_you": false, "handled": true, "updated_at": now],
        ])

        let bands = buildToplineBands(
            sessions: [alreadyHandled, recapAsk, liveQuestion, livePerm],
            prsBySession: [:],
            preferences: Preferences(),
            query: "",
            now: now
        )
        XCTAssertEqual(bands.needsYou.map(\.id), ["s-live-p", "s-live-q", "s-recap"])
        XCTAssertTrue(bands.needsYou[0].isInteractiveNeedsYou)
        XCTAssertFalse(bands.needsYou[0].canMarkHandled)
        XCTAssertTrue(bands.needsYou[1].isInteractiveNeedsYou)
        XCTAssertFalse(bands.needsYou[1].canMarkHandled)
        XCTAssertFalse(bands.needsYou[2].isInteractiveNeedsYou)
        XCTAssertTrue(bands.needsYou[2].canMarkHandled)

        XCTAssertEqual(bands.activeRecent.map(\.id), ["s-handled"])
        XCTAssertTrue(bands.activeRecent[0].canRestoreNeedsYou)

        // Optimistic local toggle moves recap ask into Active & recent, while ignoring live prompts.
        let model = SessionModel()
        model.sessions = [liveQuestion, recapAsk]
        model.applyToplineHandledLocally(sessionID: "s-live-q", handled: true)
        XCTAssertTrue(model.sessions[0].topline?.needsYou == true)
        XCTAssertFalse(model.sessions[0].topline?.handled == true)

        model.applyToplineHandledLocally(sessionID: "s-recap", handled: true)
        XCTAssertFalse(model.sessions[1].topline?.needsYou == true)
        XCTAssertTrue(model.sessions[1].topline?.handled == true)

        model.applyToplineHandledLocally(sessionID: "s-recap", handled: false)
        XCTAssertTrue(model.sessions[1].topline?.needsYou == true)
        XCTAssertFalse(model.sessions[1].topline?.handled == true)
    }
    @MainActor
    func testToplineDoneBandIsUserOnlyAndAutoExitsOnThinkingOrLivePrompt() {
        let now = Int(Date().timeIntervalSince1970)
        let completed = Session([
            "session_id": "s-comp", "state": "complete", "active": true, "title": "Refactor",
            "prompts_changed_at": now - 120,
            "topline": ["text": "Finished auth refactor", "kind": "done", "needs_you": false, "updated_at": now],
        ])
        let userDone = Session([
            "session_id": "s-done", "state": "complete", "active": true, "title": "Shipped",
            "prompts_changed_at": now - 200,
            "topline": ["text": "Merged PR #101", "kind": "done", "needs_you": false, "done": true, "updated_at": now],
        ])
        let thinkingEvenWithDone = Session([
            "session_id": "s-think", "state": "thinking", "active": true, "title": "New turn",
            "prompts_changed_at": now - 5,
            "topline": ["text": "Working on next prompt", "kind": "done", "needs_you": false, "done": true, "updated_at": now],
        ])
        let liveEvenWithDone = Session([
            "session_id": "s-live", "state": "question", "active": true, "title": "Live ask",
            "prompts_changed_at": now - 5,
            "topline": ["text": "Deploy now?", "kind": "done", "needs_you": false, "done": true, "updated_at": now],
        ])

        let bands = buildToplineBands(
            sessions: [completed, userDone, thinkingEvenWithDone, liveEvenWithDone],
            prsBySession: [:],
            preferences: Preferences(),
            query: "",
            now: now
        )
        // Only explicitly marked Done (and not thinking/live) lands in Done.
        XCTAssertEqual(bands.needsYou.map(\.id), ["s-live"])
        XCTAssertEqual(bands.activeRecent.map(\.id), ["s-think", "s-comp"])
        XCTAssertEqual(bands.done.map(\.id), ["s-done"])
        XCTAssertTrue(bands.activeRecent.last?.canMarkDone == true)
        XCTAssertFalse(bands.activeRecent.first?.canMarkDone == true)
        XCTAssertTrue(bands.done.first?.canRestoreFromDone == true)

        let model = SessionModel()
        model.sessions = [completed, thinkingEvenWithDone, liveEvenWithDone]
        model.applyToplineDoneLocally(sessionID: "s-think", done: true)
        model.applyToplineDoneLocally(sessionID: "s-live", done: true)
        model.applyToplineDoneLocally(sessionID: "s-comp", done: true)
        XCTAssertEqual(model.sessions[0].topline?.done, true)

        let afterMove = buildToplineBands(
            sessions: model.sessions,
            prsBySession: [:],
            preferences: Preferences(),
            query: "",
            now: now
        )
        XCTAssertEqual(afterMove.done.map(\.id), ["s-comp"])
        XCTAssertEqual(afterMove.needsYou.map(\.id), ["s-live"])

        model.applyToplineDoneLocally(sessionID: "s-comp", done: false)
        XCTAssertEqual(model.sessions[0].topline?.done, false)
    }
    func testBoardLayoutRightRailActivatesOnClosedDuoAndLandscapePhonesOnly() {
        // Closed iPhone Duo portrait: 382×644 safe area + 84pt trailing system gutter (toolbarVerticalEdge == .trailing)
        XCTAssertEqual(
            BoardLayout.rightRailMode(
                safeSize: CGSize(width: 382, height: 644),
                safeTrailing: 84,
                hasSystemVerticalTrailingRail: true,
                wide: false,
                tabletop: false
            ),
            .systemTrailing(gutterWidth: 84, topClearance: BoardLayout.systemTrailingTopClearance)
        )
        // Closed iPhone Duo landscape and regular iPhone landscape
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 590, height: 445), safeTrailing: 0, hasSystemVerticalTrailingRail: false, wide: false, tabletop: false),
            .inlineTrailing
        )
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 667, height: 355), safeTrailing: 0, hasSystemVerticalTrailingRail: false, wide: false, tabletop: false),
            .inlineTrailing
        )
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 756, height: 381), safeTrailing: 59, hasSystemVerticalTrailingRail: false, wide: false, tabletop: false),
            .inlineTrailing
        )
        // Standard portrait iPhones stay on top bars + bottom mode pill
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 375, height: 647), safeTrailing: 0, hasSystemVerticalTrailingRail: false, wide: false, tabletop: false),
            .none
        )
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 402, height: 780), safeTrailing: 0, hasSystemVerticalTrailingRail: false, wide: false, tabletop: false),
            .none
        )
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 440, height: 860), safeTrailing: 0, hasSystemVerticalTrailingRail: false, wide: false, tabletop: false),
            .none
        )
        // Open Duo / iPad (wide) and tabletop fold stay on their dedicated layouts
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 951, height: 669), safeTrailing: 0, hasSystemVerticalTrailingRail: false, wide: true, tabletop: false),
            .none
        )
        XCTAssertEqual(
            BoardLayout.rightRailMode(safeSize: CGSize(width: 382, height: 644), safeTrailing: 84, hasSystemVerticalTrailingRail: true, wide: false, tabletop: true),
            .none
        )

        // SessionDetail expands full-width across the 84pt trailing gutter and hides the status bar on closed Duo only
        XCTAssertEqual(SessionDetailLayout.fullWidthTrailingGutter(safeTrailing: 84, hasSystemVerticalTrailingRail: true, wide: false, tabletop: false), 84)
        XCTAssertEqual(SessionDetailLayout.fullWidthTrailingGutter(safeTrailing: 0, hasSystemVerticalTrailingRail: true, wide: false, tabletop: false), 84)
        XCTAssertEqual(SessionDetailLayout.fullWidthTrailingGutter(safeTrailing: 0, hasSystemVerticalTrailingRail: false, wide: false, tabletop: false), 0)
        XCTAssertEqual(SessionDetailLayout.fullWidthTrailingGutter(safeTrailing: 84, hasSystemVerticalTrailingRail: true, wide: true, tabletop: false), 0)
        XCTAssertEqual(SessionDetailLayout.fullWidthTrailingGutter(safeTrailing: 84, hasSystemVerticalTrailingRail: true, wide: false, tabletop: true), 0)
        XCTAssertTrue(SessionDetailLayout.hidesStatusBar(hasSystemVerticalTrailingRail: true, wide: false, showingSession: true, conductor: false))
        XCTAssertFalse(SessionDetailLayout.hidesStatusBar(hasSystemVerticalTrailingRail: true, wide: false, showingSession: false, conductor: false))
        XCTAssertFalse(SessionDetailLayout.hidesStatusBar(hasSystemVerticalTrailingRail: true, wide: false, showingSession: true, conductor: true))
        XCTAssertFalse(SessionDetailLayout.hidesStatusBar(hasSystemVerticalTrailingRail: true, wide: true, showingSession: true, conductor: false))
        XCTAssertFalse(SessionDetailLayout.hidesStatusBar(hasSystemVerticalTrailingRail: false, wide: false, showingSession: true, conductor: false))
    }
    func testToplineSwipeTapSuppressionCancelsTapEvenWhenSwipeIsReversed() {
        var guardState = ToplineSwipeTapSuppression()
        // Normal tap with no swipe opens the session.
        XCTAssertTrue(guardState.allowTap(at: 10.0))

        // Dragging left to reveal Done, then reversing back to 0 and releasing:
        // Case A: DragGesture.onEnded runs before Button.action on finger-up.
        guardState.beginSwipe()
        XCTAssertFalse(guardState.allowTap(at: 11.0))
        guardState.endSwipe(at: 11.1)
        XCTAssertFalse(guardState.allowTap(at: 11.1), "Spurious button tap on cancelled swipe release must not open session")
        // Once the spurious release tap is consumed, a fresh deliberate tap opens immediately.
        XCTAssertTrue(guardState.allowTap(at: 11.2))

        // Case B: Button.action runs before DragGesture.onEnded on finger-up.
        guardState.beginSwipe()
        XCTAssertFalse(guardState.allowTap(at: 12.0), "Tap while swipe is active must not open session")
        guardState.endSwipe(at: 12.0)
        // After cooldown elapses without a spurious tap, a subsequent normal tap works.
        XCTAssertTrue(guardState.allowTap(at: 12.0 + ToplineSwipeTapSuppression.cooldown + 0.01))
    }
    func testToplineRowPreferencesDefaultAllOnIncludingBranchAndPersistIndependently() throws {
        var prefs = Preferences()
        let expected = Set(["chip", "title", "repo", "branch", "machine", "status", "promptRecency", "completionRecency", "prs", "flow"])
        XCTAssertEqual(prefs.shown(.toplineRow), expected)
        XCTAssertTrue(prefs.shows("branch", in: .toplineRow))

        prefs.toggle("branch", in: .toplineRow)
        prefs.toggle("prs", in: .toplineRow)
        prefs.toggle("flow", in: .toplineRow)
        let reloaded = try JSONDecoder().decode(Preferences.self, from: JSONEncoder().encode(prefs))
        XCTAssertFalse(reloaded.shows("branch", in: .toplineRow))
        XCTAssertFalse(reloaded.shows("prs", in: .toplineRow))
        XCTAssertFalse(reloaded.shows("flow", in: .toplineRow))
        XCTAssertTrue(reloaded.shows("title", in: .toplineRow))
        XCTAssertTrue(reloaded.shows("flow", in: .boardRow), "Topline row toggles stay independent of PR board")
    }
    func testToplinePrDiffCountsAndMergeWarningsOmitClean() {
        let clean = PullRequest([
            "owner": "samuelclay", "repo": "crabigator", "number": 42,
            "pr": ["state": "OPEN", "mergeable": "MERGEABLE", "merge_state_status": "CLEAN", "additions": 148, "deletions": 32],
        ])
        XCTAssertEqual(toplineMergeWarning(clean), "")
        XCTAssertEqual(toplineDiffCounts(clean)?.additions, 148)
        XCTAssertEqual(toplineDiffCounts(clean)?.deletions, 32)

        let conflicts = PullRequest([
            "owner": "samuelclay", "repo": "crabigator", "number": 43,
            "pr": ["state": "OPEN", "mergeable": "CONFLICTING", "additions": 5, "deletions": 0],
        ])
        XCTAssertEqual(toplineMergeWarning(conflicts), "Conflicts")
        XCTAssertEqual(toplineDiffCounts(conflicts)?.additions, 5)
        XCTAssertEqual(toplineDiffCounts(conflicts)?.deletions, 0)

        let behind = PullRequest([
            "owner": "samuelclay", "repo": "crabigator", "number": 44,
            "pr": ["state": "OPEN", "mergeable": "MERGEABLE", "merge_state_status": "BEHIND", "additions": 0, "deletions": 0],
        ])
        XCTAssertEqual(toplineMergeWarning(behind), "Behind")
        XCTAssertNil(toplineDiffCounts(behind))

        let merged = PullRequest([
            "owner": "samuelclay", "repo": "crabigator", "number": 45,
            "pr": ["state": "MERGED", "mergeable": "CONFLICTING", "additions": 10, "deletions": 4],
        ])
        XCTAssertEqual(toplineMergeWarning(merged), "")
    }
    @MainActor
    func testSessionStreamTracksAndClearsSuggestion() {
        let stream = SessionStream()
        stream.selected = Session(["session_id": "s-1", "state": "complete", "active": true])
        stream.receive(["type": "stats", "suggestion": "Run it"])
        XCTAssertEqual(stream.suggestion, "Run it")

        // Absent suggestion clears the previous one
        stream.receive(["type": "stats", "prompts": 1])
        XCTAssertNil(stream.suggestion)

        // Leaving ready/complete clears the suggestion
        stream.receive(["type": "stats", "suggestion": "delete it"])
        XCTAssertEqual(stream.suggestion, "delete it")
        stream.receive(["type": "state", "state": "thinking"])
        XCTAssertNil(stream.suggestion)

        // Disconnect clears the suggestion
        stream.receive(["type": "stats", "suggestion": "push it"])
        XCTAssertEqual(stream.suggestion, "push it")
        stream.receive(["type": "desktop_status", "connected": false])
        XCTAssertNil(stream.suggestion)
    }
    func testQuestionNavigationAndSelectionAcrossAllAssistants() throws {
        let q: JSON = ["question": "Crust?", "allows_other": true, "options": [["label": "Thin"], ["label": "Thick"]]]
        let qs = [q, q, q]
        func keys(_ p: JSON, navigate: Int? = nil, option: Int? = nil) throws -> [String] {
            try PromptActions.action(p, option: option, navigate: navigate).body.array("steps").map { $0.text("key", $0.text("text")) }
        }

        // Claude: Back disabled on Q1, Skip shown when unanswered, Next shown when answered
        let claude1: JSON = ["prompt_type": "question", "questions": qs, "current_question": 0, "cursor_row": 1]
        XCTAssertFalse(PromptActions.canGoBack(claude1))
        XCTAssertTrue(PromptActions.canGoForward(claude1))
        XCTAssertEqual(PromptActions.pageCounter(claude1), "1 of 3")
        XCTAssertEqual(PromptActions.forwardLabel(claude1), "Skip")
        XCTAssertEqual(try keys(claude1, navigate: 1), ["right"])

        // Claude: cursor on text row steps up before paging right
        var claudeOnText = claude1; claudeOnText["cursor_row"] = 3; claudeOnText["checked"] = [2]
        XCTAssertEqual(PromptActions.forwardLabel(claudeOnText), "Next")
        XCTAssertTrue(PromptActions.isSelected(claudeOnText, option: 1))
        XCTAssertEqual(try keys(claudeOnText, navigate: 1), ["up", "right"])

        // Claude: last page can advance to Review, Review can go Back
        let claudeLast: JSON = ["prompt_type": "question", "questions": qs, "current_question": 2, "cursor_row": 1]
        XCTAssertTrue(PromptActions.canGoForward(claudeLast))
        XCTAssertEqual(PromptActions.forwardLabel(claudeLast), "Review")
        let claudeReview: JSON = ["prompt_type": "question", "questions": qs, "review": [["question": "Crust?", "answer": "Thick"]]]
        XCTAssertTrue(PromptActions.canGoBack(claudeReview))
        XCTAssertFalse(PromptActions.canGoForward(claudeReview))
        XCTAssertEqual(try keys(claudeReview, navigate: -1), ["left"])

        // opencode: single-select, review Enter/Escape, write-in Escape before paging
        let ocWrite: JSON = ["prompt_type": "question", "questions": qs, "current_question": 1, "ui": "opencode_write_in"]
        XCTAssertEqual(try keys(ocWrite, navigate: -1), ["escape", "left"])
        let ocReview: JSON = ["prompt_type": "question", "questions": qs, "review": [JSON](), "ui": "opencode"]
        XCTAssertEqual(try keys(ocReview, option: 0), ["enter"])
        XCTAssertEqual(try keys(ocReview, option: 1), ["escape"])
        XCTAssertEqual(try keys(ocReview, navigate: -1), ["left"])

        // Grok: single-select sends digit 1..9 (not 'a') and has no review tab on last page
        let grokLast: JSON = ["prompt_type": "question", "questions": qs, "current_question": 2, "cursor_row": 1, "ui": "grok_card"]
        XCTAssertFalse(PromptActions.canGoForward(grokLast))
        XCTAssertEqual(try keys(grokLast, option: 1), ["2"])
        XCTAssertEqual(PromptActions.grokKey(10), "a")

        // Codex sync + confirm + async
        let codexConfirm: JSON = ["prompt_type": "question", "questions": qs, "review": [["question": "Submit?", "answer": "1 unanswered"]], "ui": "codex_confirm"]
        XCTAssertEqual(PromptActions.options(codexConfirm).map { $0.text("label") }, ["Proceed", "Go back"])
        XCTAssertEqual(try keys(codexConfirm, option: 0), ["1", "enter"])
        XCTAssertEqual(try keys(codexConfirm, option: 1), ["escape"])
        XCTAssertEqual(try keys(codexConfirm, navigate: -1), ["escape"])
        let codexAsync: JSON = ["prompt_type": "question", "questions": qs, "current_question": 1, "ui": "codex_async"]
        XCTAssertEqual(try keys(codexAsync, navigate: -1), ["shift_right"])
        XCTAssertEqual(try keys(codexAsync, navigate: 1), ["shift_left"])

        // Antigravity: write-in escapes before paging, no review tab on last page
        let agyWrite: JSON = ["prompt_type": "question", "questions": qs, "current_question": 1, "ui": "antigravity_write_in"]
        XCTAssertEqual(try keys(agyWrite, navigate: -1), ["escape", "left"])
        let agyLast: JSON = ["prompt_type": "question", "questions": qs, "current_question": 2, "cursor_row": 1, "ui": "antigravity"]
        XCTAssertFalse(PromptActions.canGoForward(agyLast))
    }

    func testMergedTitleAndToplineHistoryInterleavesNewestFirst() {
        let session = Session(["id": "titles-test"])
        let details: [String: JSON] = [
            "title_history": ["history": ["Initial setup", "Finish rollout"], "timestamps": [1000, 1300]],
            "topline_history": ["history": [
                ["text": "Fixing iOS push delivery", "kind": "working", "updated_at": 1150],
                ["text": "Ready to deploy Worker", "kind": "ready", "updated_at": 1400],
            ]],
        ]
        let data = SessionModuleData(session: session, details: details)
        XCTAssertEqual(data.titleCount, 2)
        XCTAssertEqual(data.toplineCount, 2)
        XCTAssertEqual(data.titleTimeline, [
            TitleTimelineEntry(isTopline: true, text: "Ready to deploy Worker", timestamp: 1400),
            TitleTimelineEntry(isTopline: false, text: "Finish rollout", timestamp: 1300),
            TitleTimelineEntry(isTopline: true, text: "Fixing iOS push delivery", timestamp: 1150),
            TitleTimelineEntry(isTopline: false, text: "Initial setup", timestamp: 1000),
        ])
    }

    @MainActor func testPushEnvironmentReadsPlatformEntitlementKey() {
        func profile(_ key: String, _ value: String) -> Data {
            Data("CMS-prefix<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>Entitlements</key><dict><key>\(key)</key><string>\(value)</string></dict></dict></plist>CMS-suffix".utf8)
        }
        let iosDev = profile("aps-environment", "development")
        let macDev = profile("com.apple.developer.aps-environment", "development")
        let macProd = profile("com.apple.developer.aps-environment", "production")
        XCTAssertEqual(Notifications.pushEnvironment(fromProfile: iosDev, key: "aps-environment"), "sandbox")
        XCTAssertEqual(Notifications.pushEnvironment(fromProfile: macDev, key: "com.apple.developer.aps-environment"), "sandbox")
        XCTAssertEqual(Notifications.pushEnvironment(fromProfile: macProd, key: "com.apple.developer.aps-environment"), "production")
        XCTAssertEqual(Notifications.pushEnvironment(fromProfile: macDev, key: "aps-environment"), "production")
        XCTAssertNil(Notifications.pushEnvironment(fromProfile: Data("not a plist".utf8), key: "aps-environment"))
    }

    func testFlowCellsMaskAndRasterizeProduceExpectedPixels() {
        XCTAssertEqual(FlowCells.mask(0x20), 0)
        XCTAssertEqual(FlowCells.mask(0x2588), 255)
        XCTAssertEqual(FlowCells.mask(0x2580), 0x0F)
        XCTAssertEqual(FlowCells.mask(0x2584), 0xF0)
        XCTAssertEqual(FlowCells.mask(0x258C), 0x55)
        XCTAssertEqual(FlowCells.mask(0x2590), 0xAA)
        XCTAssertEqual(FlowCells.mask(0x2801), 0x01)
        XCTAssertEqual(FlowCells.mask(0x2880), 0x80)
        XCTAssertNil(FlowCells.mask(UInt32(UnicodeScalar("A").value)))

        let clear: UInt32 = 0x0100_0000
        let cells: [UInt32] = [0x2580, 0x112233, clear, UInt32(UnicodeScalar("A").value), 0x445566, 0x010203]
        var pixels: [UInt32] = []
        let frame = cells.withUnsafeBufferPointer { FlowCells.rasterize($0.baseAddress, columns: 2, rows: 1, pixels: &pixels) }
        XCTAssertEqual(frame.image?.width, 4)
        XCTAssertEqual(frame.image?.height, 4)
        XCTAssertEqual(pixels[0], UInt32(0x112233FF).bigEndian)
        XCTAssertEqual(pixels[8], 0)
        XCTAssertEqual(pixels[2], UInt32(0x010203FF).bigEndian)
        XCTAssertEqual(frame.glyphs.count, 1)
        XCTAssertEqual(frame.glyphs.first?.character, "A")
    }
}
