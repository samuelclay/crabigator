package com.crabigator.app

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class ViewPreferencesTest {
    private val timing = setOf("sessionTime", "thinkingTime", "promptRecency", "completionRecency")
    private val listDefault = timing + "flow"
    private val recency = setOf("promptRecency", "completionRecency")
    private val boardDefault = recency + "flow"
    private val strip = setOf("sessionTime", "thinkingTime", "prompts", "completions")

    @Test fun freshInstallShowsNoContextInAnySet() {
        // Tools and compactions start hidden, so not every stat is on, and the old Context switch starts off.
        val fresh = UiPreferences()
        assertEquals(listDefault, fresh.listRowItems)
        assertEquals(boardDefault, fresh.boardRowItems)
        assertEquals(strip, fresh.sessionStatItems)
    }

    @Test fun oldContextSwitchTurnsContextOnForListRowsAndTheStatsStripOnly() {
        val old = UiPreferences(shown = setOf("context"))
        assertEquals(listDefault + "context", old.listRowItems)
        assertEquals(strip + "context", old.sessionStatItems)
        assertEquals("PR board rows start without context", boardDefault, old.boardRowItems)
    }

    @Test fun contextStartsOnWhenEveryOtherStatTheSetShowsIsOn() {
        val everything = UiPreferences(hidden = emptySet())
        assertEquals(listDefault + setOf("tools", "compactions", "context"), everything.listRowItems)
        assertEquals(strip + setOf("tools", "compactions", "context"), everything.sessionStatItems)
        assertEquals(boardDefault, everything.boardRowItems)
        // A hidden drawer widget is not a stat, so it does not count.
        assertTrue("context" in UiPreferences(hidden = setOf("flow", "git")).listRowItems)
        // One stat off is enough to leave context off.
        val noTools = UiPreferences(hidden = setOf("tools"))
        assertFalse("context" in noTools.listRowItems || "context" in noTools.sessionStatItems)
        // Each set looks only at the switches it shows. The strip has no recency switch; prompts and completions never had one and count as on.
        val noRecency = UiPreferences(hidden = setOf("promptRecency"))
        assertFalse("context" in noRecency.listRowItems)
        assertTrue("context" in noRecency.sessionStatItems)
        assertEquals(strip + setOf("tools", "compactions", "context"), UiPreferences(hidden = setOf("prompts", "completions")).sessionStatItems)
    }

    @Test fun aSavedContextChoiceSticksWhateverTheOldSwitchesSay() {
        // Turned off where it started on: it stays off, also after a save and reload.
        val off = UiPreferences(hidden = emptySet(), shown = setOf("context")).toggleListRow("context").toggleSessionStat("context")
        assertFalse("context" in off.listRow!! || "context" in off.sessionStats!!)
        val reloaded = preferencesFromJson(JSONObject(off.toJson().toString()))
        assertEquals(off, reloaded)
        assertFalse("context" in reloaded.listRowItems || "context" in reloaded.sessionStatItems)
        // Turned on where it started off: it stays on, also when the old switches would leave it off.
        val on = UiPreferences().toggleListRow("context").toggleBoardRow("context").toggleSessionStat("context")
        assertEquals(listOf(timing + "context", recency + "context", strip + "context"), listOf(on.listRow, on.boardRow, on.sessionStats))
        val later = preferencesFromJson(JSONObject(on.copy(hidden = setOf("tools", "compactions", "sessionTime")).toJson().toString()))
        assertTrue("context" in later.listRowItems && "context" in later.boardRowItems && "context" in later.sessionStatItems)
    }

    @Test fun listRowStartsFromTheOldVisibleStatsAndShowRecaps() {
        val old = UiPreferences(hidden = setOf("sessionTime"), shown = setOf("context"), boardRecaps = true)
        assertEquals(setOf("thinkingTime", "promptRecency", "completionRecency", "tools", "compactions", "context", "recap", "flow"), old.listRowItems)
        // Git status and changes are new on rows, so they start off whatever the old choices were.
        assertFalse(UiPreferences(hidden = emptySet(), shown = setOf("context"), boardRecaps = true).listRowItems.any { it == "git" || it == "changes" })
    }

    @Test fun boardRowStartsWithRecencyAndFollowsOnlyShowRecaps() {
        assertEquals(boardDefault + "recap", UiPreferences(boardRecaps = true).boardRowItems)
        // The old PR board rows had no stats, so the visible-stats choices do not reach them.
        assertEquals(boardDefault, UiPreferences(hidden = setOf("promptRecency", "sessionTime"), shown = setOf("context")).boardRowItems)
    }

    @Test fun sessionStatsStartFromTheOldChoicesWithPromptsAndCompletionsOn() {
        val old = UiPreferences(hidden = setOf("thinkingTime", "prompts", "completions"), shown = setOf("context"))
        assertEquals(setOf("sessionTime", "prompts", "completions", "tools", "compactions", "context"), old.sessionStatItems)
    }

    @Test fun aChangedSetIsSavedAndStopsFollowingTheOldChoices() {
        val changed = UiPreferences().toggleListRow("git")
        assertEquals(timing + "git", changed.listRow)
        assertEquals(listDefault + "git", changed.copy(hidden = emptySet(), shown = setOf("context"), boardRecaps = true).listRowItems)
        assertEquals(listDefault, changed.toggleListRow("git").listRowItems)
        // The three sets are separate: changing one leaves the others following the old choices.
        assertNull(changed.boardRow)
        assertNull(changed.sessionStats)
        assertEquals(recency + "tools", UiPreferences().toggleBoardRow("tools").boardRow)
        assertEquals(strip - "prompts", UiPreferences().toggleSessionStat("prompts").sessionStats)
        // Turning off every item leaves an empty saved set, not the derived one.
        val empty = boardDefault.fold(UiPreferences()) { p, key -> p.toggleBoardRow(key) }
        assertEquals(emptySet<String>(), empty.boardRowItems)
        val emptyList = listDefault.fold(UiPreferences()) { p, key -> p.toggleListRow(key) }
        assertEquals(emptySet<String>(), emptyList.listRowItems)
    }

    @Test fun oldSavesKeepEveryChoiceAndNewSetsRoundTrip() {
        val old = preferencesFromJson(JSONObject("""{"fontSize":15,"lineSpacing":170,"wrap":false,"columns":2,"terminalHeight":350,"modulesExpanded":false,"grouping":"project","order":"alpha","density":"compact","sidebarRight":true,"hidden":["tools","flow"],"shown":["context"],"showEnded":true,"boardFontSize":16,"boardAgeHours":6,"boardComputer":"Studio","boardRecaps":true,"boardGrouping":"prs","groupByComputer":false}"""))
        assertEquals(UiPreferences(15, 170, false, 2, 350, false, "project", "alpha", "compact", true, setOf("tools", "flow"), true, 16, 6, "Studio", true, "prs", false, setOf("context")), old)
        assertNull(old.listRow); assertNull(old.boardRow); assertNull(old.sessionStats); assertNull(old.listFlow); assertNull(old.boardFlow)
        // A set that was never changed is not written, so it keeps following the old choices after a save.
        val saved = old.toJson()
        assertFalse(saved.has("listRow") || saved.has("boardRow") || saved.has("sessionStats") || saved.has("listFlow") || saved.has("boardFlow"))
        assertEquals(old, preferencesFromJson(saved))
        val changed = old.toggleListRow("changes").toggleBoardRow("git").toggleSessionStat("tools")
        val restored = preferencesFromJson(JSONObject(changed.toJson().toString()))
        assertEquals(changed, restored)
        assertTrue("changes" in restored.listRowItems && "flow" in restored.listRowItems && "git" in restored.boardRowItems && "flow" in restored.boardRowItems && "tools" in restored.sessionStatItems)
        // Saves written before row Flow existed still start with Flow on; turning Flow off persists independently.
        assertEquals(setOf("flow"), preferencesFromJson(JSONObject("""{"listRow":[]}""")).listRowItems)
        assertEquals(setOf("flow"), preferencesFromJson(JSONObject("""{"boardRow":[]}""")).boardRowItems)
        val listFlowOff = preferencesFromJson(JSONObject("""{"listRow":[],"boardRow":[]}""")).toggleListRow("flow")
        assertEquals(emptySet<String>(), preferencesFromJson(JSONObject(listFlowOff.toJson().toString())).listRowItems)
        assertEquals(setOf("flow"), preferencesFromJson(JSONObject(listFlowOff.toJson().toString())).boardRowItems)
        val flowOff = listFlowOff.toggleBoardRow("flow")
        assertEquals(emptySet<String>(), preferencesFromJson(JSONObject(flowOff.toJson().toString())).boardRowItems)
        assertEquals(UiPreferences(), preferencesFromJson(JSONObject()))
        // Session.parse reads flow scenes and ignores empty or null scenes.
        val withFlow = Session.parse(JSONObject("""{"session_id":"s1","flow":{"scene":"train","seed":737,"hue":210.0,"level":6.5,"waiting":false,"night":true,"tint":"smoke","boost":0.5}}"""))
        assertEquals(SessionFlow("train", 737, 210.0, 6.5, false, true, "smoke", 0.5), withFlow.flow)
        assertNull(Session.parse(JSONObject("""{"session_id":"s2","flow":{"scene":null}}""")).flow)
    }

    @Test fun groupByReadsAndWritesTheTwoSavedPreferences() {
        val saved = mapOf(GroupBy.OneList to (false to "all"), GroupBy.Computer to (true to "all"), GroupBy.Project to (false to "project"), GroupBy.ComputerThenProject to (true to "project"))
        for ((choice, stored) in saved) {
            assertEquals(choice, UiPreferences(groupByComputer = stored.first, grouping = stored.second).groupBy)
            val written = UiPreferences(order = "alpha").grouped(choice)
            assertEquals(stored, written.groupByComputer to written.grouping)
            assertEquals("Project order must survive a change of grouping", "alpha", written.order)
        }
        assertEquals(listOf("One list", "Computer", "Project", "Computer, then project"), GroupBy.entries.map { it.label })
        // The default is today's default: a section for each computer, projects together.
        assertEquals(GroupBy.Computer, UiPreferences().groupBy)
    }

    @Test fun prBoardGroupingSharesComputerAndProjectChoicesWithList() {
        val list = UiPreferences().grouped(GroupBy.ComputerThenProject)
        assertEquals(GroupBy.ComputerThenProject, list.boardGroupBy)
        val board = list.boardGrouped(GroupBy.Project)
        assertEquals(GroupBy.Project, board.boardGroupBy)
        assertEquals(GroupBy.Project, board.groupBy)
        val flat = board.boardGrouped(GroupBy.OneList)
        assertEquals(GroupBy.OneList, flat.boardGroupBy)
        assertEquals(GroupBy.OneList, flat.groupBy)

        // Quick menu toggles flip each dimension independently.
        val toggled = UiPreferences().toggleGroupByProject()
        assertEquals(GroupBy.ComputerThenProject, toggled.groupBy)
        assertEquals(GroupBy.Project, toggled.toggleGroupByComputer().groupBy)
        assertEquals(GroupBy.OneList, toggled.toggleGroupByComputer().toggleGroupByProject().groupBy)
    }

    @Test fun filterChipsNameTheSavedFilters() {
        assertEquals(listOf("1h", "3h", "6h", "9h", "12h", "24h", "All"), BoardFilters.hours.map(BoardFilters::short))
        assertEquals(listOf("Last hour", "Last 3 hours", "Last 6 hours", "Last 9 hours", "Last 12 hours", "Last 24 hours", "All ages"), BoardFilters.hours.map(BoardFilters::long))
        assertEquals(listOf(51, 45, 39, 33, 27, 25, 245).map(TerminalText::palette), BoardFilters.hours.map(BoardFilters::color))
        fun session(machine: String) = Session.parse(JSONObject().put("id", machine).put("device_name", machine))
        assertEquals(listOf("Book", "Gone", "Studio"), BoardFilters.computers(listOf(session("Studio"), session("Book"), session("Studio")), "Gone"))
    }

    @Test fun projectFilterUsesShortNamesDisambiguatesAndMatchesMultipleProjects() {
        fun session(id: String, owner: String = "", repo: String = "", cwd: String = "") = Session.parse(
            JSONObject().put("session_id", id).put("repo_owner", owner).put("repo_name", repo).put("cwd", cwd).put("device_name", "Studio").put("prompts_changed_at", 9_940)
        )
        val crab = session("a", "samuelclay", "crabigator", "/p/crabigator")
        val news = session("b", "samuelclay", "NewsBlur", "/p/NewsBlur")
        val folder = session("c", cwd = "/tmp/notes/")
        assertEquals("notes", folder.projectKey)

        val unique = BoardFilters.projects(listOf(crab, news, folder), emptyList(), UiPreferences(boardAgeHours = 24), true, 10_000)
        assertEquals(listOf(
            BoardFilters.ProjectOption("samuelclay/crabigator", "crabigator"),
            BoardFilters.ProjectOption("samuelclay/NewsBlur", "NewsBlur"),
            BoardFilters.ProjectOption("notes", "notes"),
        ), unique)
        assertEquals("All projects", BoardFilters.projectLabel(emptySet(), unique))
        assertEquals("crabigator", BoardFilters.projectLabel(setOf("samuelclay/crabigator"), unique))
        assertEquals("2 projects", BoardFilters.projectLabel(setOf("samuelclay/crabigator", "notes"), unique))

        val otherCrab = PullRequest.parse(JSONObject("""{"owner":"other","repo":"crabigator","number":4,"pr":{"title":"Dup","state":"OPEN","watched":true,"updated_at":10000000}}"""))
        val duplicate = BoardFilters.projects(listOf(crab, news), listOf(otherCrab), UiPreferences(boardAgeHours = 24, boardProjects = setOf("offline/app")), false, 10_000)
        assertEquals(listOf(
            BoardFilters.ProjectOption("offline/app", "app"),
            BoardFilters.ProjectOption("samuelclay/NewsBlur", "NewsBlur"),
            BoardFilters.ProjectOption("other/crabigator", "other/crabigator"),
            BoardFilters.ProjectOption("samuelclay/crabigator", "samuelclay/crabigator"),
        ), duplicate)
        assertEquals("samuelclay/crabigator", BoardFilters.projectLabel(setOf("samuelclay/crabigator"), duplicate))
        assertEquals("crabigator", BoardFilters.projectDisplayLabel("samuelclay/crabigator", unique))
        assertEquals("NewsBlur", BoardFilters.projectDisplayLabel("samuelclay/NewsBlur", unique))
        assertEquals("notes", BoardFilters.projectDisplayLabel("notes", unique))
        assertEquals("samuelclay/crabigator", BoardFilters.projectDisplayLabel("samuelclay/crabigator", duplicate))
        assertEquals("other/crabigator", BoardFilters.projectDisplayLabel("other/crabigator", duplicate))
        assertEquals("NewsBlur", BoardFilters.projectDisplayLabel("samuelclay/NewsBlur", duplicate))
        assertEquals("mobile", BoardFilters.projectDisplayLabel("example/mobile"))
        assertEquals("Sessions", BoardFilters.projectDisplayLabel("Sessions", BoardFilters.projectOptions(listOf("acme/Sessions"), emptySet())))
        val mixedDup = BoardFilters.projectOptions(listOf("crabigator", "samuelclay/crabigator", "other/crabigator"), emptySet())
        assertEquals("samuelclay/crabigator", BoardFilters.projectDisplayLabel("samuelclay/crabigator", mixedDup))
        assertEquals("other/crabigator", BoardFilters.projectDisplayLabel("other/crabigator", mixedDup))
        assertEquals("crabigator", BoardFilters.projectDisplayLabel("crabigator", mixedDup))

        val sApp = session("sa", "Tavus-Engineering", "app", "/p/app")
        val alphaGroups = sessionListGroups(listOf(crab, sApp), listOf("Studio"), "project", "alpha")
        assertEquals(listOf("Tavus-Engineering/app", "samuelclay/crabigator"), alphaGroups.map { it.project })

        // Bare repo names fold into their unique owner/repo, and ended/old sessions stay out of the menu.
        val bareNews = session("d", repo = "newsblur", cwd = "/p/newsblur")
        val oldEnded = Session.parse(JSONObject("""{"session_id":"old","cwd":"/Users/sclay","device_name":"Studio","active":false,"prompts_changed_at":100}"""))
        val deduped = BoardFilters.projects(listOf(bareNews, news, oldEnded), emptyList(), UiPreferences(boardAgeHours = 24, showEnded = false), true, 10_000)
        assertEquals(listOf(BoardFilters.ProjectOption("samuelclay/NewsBlur", "NewsBlur")), deduped)
        assertEquals("NewsBlur", BoardFilters.projectLabel(setOf("newsblur", "samuelclay/NewsBlur"), deduped))
        assertTrue(UiPreferences(boardProjects = setOf("samuelclay/NewsBlur")).includesProject("newsblur"))
        assertFalse(UiPreferences(boardProjects = setOf("samuelclay/NewsBlur")).includesProject("other/NewsBlur"))

        var prefs = UiPreferences()
        assertTrue(prefs.boardProjects.isEmpty())
        assertTrue(prefs.includesProject("samuelclay/crabigator"))
        prefs = prefs.toggleProject("samuelclay/crabigator").toggleProject("notes")
        assertEquals(setOf("samuelclay/crabigator", "notes"), prefs.boardProjects)
        assertTrue(prefs.includesProject("SAMUELCLAY/CRABIGATOR"))
        assertFalse(prefs.includesProject("samuelclay/NewsBlur"))
        val reloaded = preferencesFromJson(JSONObject(prefs.toJson().toString()))
        assertEquals(prefs.boardProjects, reloaded.boardProjects)
        prefs = prefs.toggleProject("SAMUELCLAY/CRABIGATOR")
        assertEquals(setOf("notes"), prefs.boardProjects)
        prefs = prefs.clearProjects()
        assertTrue(prefs.boardProjects.isEmpty())

        val prA = PullRequest.parse(JSONObject("""{"owner":"samuelclay","repo":"crabigator","number":1,"sessions":[{"session_id":"a","repo_owner":"samuelclay","repo_name":"crabigator","device_name":"Studio","prompts_changed_at":9940}],"pr":{"title":"PR A","state":"OPEN","primary":true,"updated_at":10000000}}"""))
        val prB = PullRequest.parse(JSONObject("""{"owner":"samuelclay","repo":"NewsBlur","number":2,"sessions":[{"session_id":"a","repo_owner":"samuelclay","repo_name":"crabigator","device_name":"Studio","prompts_changed_at":9940},{"session_id":"b","repo_owner":"samuelclay","repo_name":"NewsBlur","device_name":"Studio","prompts_changed_at":9940}],"pr":{"title":"PR B","state":"OPEN","primary":true,"updated_at":10000000}}"""))
        val watched = PullRequest.parse(JSONObject("""{"owner":"samuelclay","repo":"crabigator","number":9,"pr":{"title":"Watch","state":"OPEN","watched":true,"updated_at":10000000}}"""))
        val otherWatch = PullRequest.parse(JSONObject("""{"owner":"samuelclay","repo":"NewsBlur","number":10,"pr":{"title":"Other","state":"OPEN","watched":true,"updated_at":10000000}}"""))
        val layout = RosterOrder().update(listOf(crab, news, folder), listOf(prA, prB, watched, otherWatch), listOf("Studio"), 10_000, 10, "all", "recent", true)
        val filtered = layout.filtered(true, "", UiPreferences(boardAgeHours = 24, boardProjects = setOf("samuelclay/crabigator", "notes")), 10_000)
        assertEquals(listOf("a", "c"), filtered.list.flatMap { it.sessions }.map { it.id })
        assertEquals(listOf("samuelclay/crabigator#9"), filtered.watched.map { it.key })

        val prFiltered = layout.filtered(true, "", UiPreferences(boardAgeHours = 24, boardGrouping = "prs", boardProjects = setOf("samuelclay/crabigator")), 10_000)
        val grouped = groupBoardByPullRequest(prFiltered.board, 10_000, { it.equals("samuelclay/crabigator", ignoreCase = true) }) { true }
        assertEquals(listOf("samuelclay/crabigator#1"), grouped.flatMap { it.bands }.flatMap { it.repositories }.flatMap { it.pullRequests }.map { it.pr.key })
        assertTrue(grouped.flatMap { it.bands }.flatMap { it.repositories }.flatMap { it.sessions }.isEmpty())
    }

    @Test fun boardSessionsCarryContextAndUncommittedWork() {
        val session = Session.parse(JSONObject("""{"session_id":"s","branch":"main","uncommitted":3,"additions":212,"deletions":48,"stats":{"tools":212,"compressions":3,"context_used":186002,"context_limit":1000000}}"""))
        assertEquals(listOf(3, 212, 48), listOf(session.uncommitted, session.additions, session.deletions))
        assertEquals("186k / 1M · 19%", session.stats.context?.label)
        assertEquals(75, session.stats.context?.palette)
        assertEquals(listOf(75, 220, 220, 203), listOf(69, 70, 84, 85).map { ContextUsage(it.toLong(), 100).palette })
        // The Worker sends null for a count it does not have; context then shows nothing.
        for (stats in listOf("""{"context_used":null,"context_limit":1000000}""", """{"context_used":5,"context_limit":null}""", """{"tools":1}""")) {
            assertNull(stats, Session.parse(JSONObject("""{"session_id":"s","stats":$stats}""")).stats.context)
        }
        val bare = Session.parse(JSONObject("""{"session_id":"s"}"""))
        assertEquals(listOf(0, 0, 0), listOf(bare.uncommitted, bare.additions, bare.deletions))
        assertNull(bare.stats.context)
    }
}
