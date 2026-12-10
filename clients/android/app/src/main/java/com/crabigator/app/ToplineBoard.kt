package com.crabigator.app

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

internal data class ToplineEntry(
    val session: Session,
    val prs: List<PullRequest>,
    val needsYou: Boolean,
    val rank: Int,
    val activityAt: Long,
    val text: String,
)

internal data class ToplineBands(
    val needsYou: List<ToplineEntry>,
    val activeRecent: List<ToplineEntry>,
)

internal fun toplineNeedsYou(session: Session, prs: List<PullRequest> = emptyList()): Boolean {
    if (!session.active) return false
    if (session.attention) return true
    if (session.state == "thinking") return false
    return session.topline?.needsYou == true
}

internal fun toplineRank(session: Session, prs: List<PullRequest> = emptyList()): Int = when {
    !session.active -> 5
    session.state == "permission" -> 0
    session.state == "question" -> 1
    session.state == "thinking" -> 3
    session.topline?.needsYou == true -> 2
    else -> 4
}

internal fun toplineActivity(session: Session, prs: List<PullRequest> = emptyList(), now: Long): Long {
    if (session.active && session.state == "thinking") return now
    return maxOf(session.stats.promptAt, session.stats.completionAt, session.recapAt, session.stats.endedAt, session.stats.startedAt)
}

internal fun toplineDisplayText(session: Session): String {
    val fromServer = session.topline?.text?.trim().orEmpty()
    if (fromServer.isNotEmpty()) return fromServer
    if (session.active && session.state == "question") return "Waiting for your answer to continue"
    if (session.active && session.state == "permission") return "Needs permission approval to continue"
    if (session.recap.isNotBlank()) return session.recap
    return session.title
}

/** Only surface actionable branch problems in Topline PR rows; clean/merged PRs omit text. */
internal fun toplineMergeWarning(pr: PullRequest): String {
    if (pr.state != "OPEN") return ""
    return when {
        pr.mergeable == "CONFLICTING" -> "Conflicts"
        pr.mergeState == "BEHIND" -> "Behind"
        else -> ""
    }
}

/** Line diff counts for a Topline PR row, omitted when both counts are missing or zero. */
internal fun toplineDiffCounts(pr: PullRequest): Pair<Int, Int>? {
    val add = pr.additions ?: 0
    val del = pr.deletions ?: 0
    return if (add > 0 || del > 0) add to del else null
}

internal fun buildToplineBands(
    sessions: List<Session>,
    prs: List<PullRequest>,
    prefs: UiPreferences,
    query: String,
    now: Long,
): ToplineBands {
    val prsBySession = mutableMapOf<String, MutableList<PullRequest>>()
    for (pr in prs) {
        if (!pr.isOpenForBoard) continue
        for (session in pr.sessions) {
            val list = prsBySession.getOrPut(session.id) { mutableListOf() }
            if (list.none { it.key == pr.key }) list.add(pr)
        }
    }
    val needle = query.trim().lowercase()
    val entries = mutableListOf<ToplineEntry>()
    for (session in sessions) {
        if (!prefs.showEnded && !session.active) continue
        val sessionPrs = (prsBySession[session.id] ?: emptyList())
            .filter { it.visibleOnBoard(session.id) }
            .sortedWith(compareByDescending<PullRequest> { it.primary }.thenByDescending { it.updatedAt })
        val needs = toplineNeedsYou(session, sessionPrs)
        if (prefs.boardComputer.isNotBlank() && session.machineGroup != prefs.boardComputer) continue
        if (prefs.boardProjects.isNotEmpty()
            && !prefs.includesProject(session.projectKey)
            && sessionPrs.none { prefs.includesProject(it.projectKey) }
        ) continue
        val activity = toplineActivity(session, sessionPrs, now)
        if (!session.attention && !prefs.includesActivity(activity, now)) continue
        val text = toplineDisplayText(session)
        if (needle.isNotEmpty()) {
            val hay = buildString {
                append(session.shortId).append(' ')
                append(text).append(' ')
                append(session.title).append(' ')
                append(session.repo).append(' ')
                append(session.machineGroup).append(' ')
                append(session.branch)
            }.lowercase()
            if (needle !in hay) continue
        }
        entries.add(
            ToplineEntry(
                session = session,
                prs = sessionPrs,
                needsYou = needs,
                rank = toplineRank(session, sessionPrs),
                activityAt = activity,
                text = text,
            )
        )
    }
    entries.sortWith(
        compareBy<ToplineEntry> { it.rank }
            .thenByDescending { it.activityAt }
            .thenBy { it.session.id }
    )
    return ToplineBands(
        needsYou = entries.filter { it.needsYou },
        activeRecent = entries.filter { !it.needsYou },
    )
}

private data class ToplineProjectGroup(val project: String, val entries: List<ToplineEntry>)
private data class ToplineMachineGroup(val machine: String, val projects: List<ToplineProjectGroup>) {
    val count: Int get() = projects.sumOf { it.entries.size }
}

private fun groupToplineActive(entries: List<ToplineEntry>, byComputer: Boolean, byProject: Boolean): List<ToplineMachineGroup> {
    val machines = LinkedHashMap<String, MutableList<ToplineEntry>>()
    for (entry in entries) {
        val m = if (byComputer) entry.session.machineGroup else ""
        machines.getOrPut(m) { mutableListOf() }.add(entry)
    }
    return machines.map { (machine, list) ->
        if (!byProject) {
            ToplineMachineGroup(machine, listOf(ToplineProjectGroup("", list)))
        } else {
            val projects = LinkedHashMap<String, MutableList<ToplineEntry>>()
            for (entry in list) {
                projects.getOrPut(entry.session.projectKey) { mutableListOf() }.add(entry)
            }
            ToplineMachineGroup(machine, projects.map { (p, rows) -> ToplineProjectGroup(p, rows) })
        }
    }
}

@Composable internal fun ToplineBoard(
    roster: List<Session>,
    pullRequests: List<PullRequest>,
    clock: State<Long>,
    query: String,
    selectedId: String?,
    state: LazyListState,
    select: (Session, List<Session>) -> Unit,
    prefs: UiPreferences = UiPreferences(),
    fullScreen: Boolean = true,
    flowPaused: Boolean = false,
    projectLabels: List<BoardFilters.ProjectOption> = emptyList(),
) {
    val spacing = LocalBoardSpacing.current
    val bands = remember(roster, pullRequests, prefs, query, clock.value / 15) {
        buildToplineBands(roster, pullRequests, prefs, query, clock.value)
    }
    val byComputer = prefs.groupByComputer
    val byProject = prefs.grouping == "project"
    val activeGroups = remember(bands.activeRecent, byComputer, byProject) {
        groupToplineActive(bands.activeRecent, byComputer, byProject)
    }
    var collapsed by rememberSaveable { mutableStateOf(emptyList<String>()) }
    val order = remember(bands.needsYou, activeGroups) {
        (bands.needsYou + activeGroups.flatMap { g -> g.projects.flatMap { it.entries } }).map { it.session }
    }
    val showFlow = fullScreen && "flow" in prefs.boardRowItems

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val flowWidth = if (showFlow) maxWidth * .15f else 0.dp
        val contentWidth = maxWidth - 24.dp - if (flowWidth > 0.dp) flowWidth + 10.dp else 0.dp
        val anyPrs = bands.needsYou.any { it.prs.isNotEmpty() } || bands.activeRecent.any { it.prs.isNotEmpty() }
        val anyMergeWarning = (bands.needsYou + bands.activeRecent).any { entry ->
            entry.prs.take(2).any { toplineMergeWarning(it).isNotEmpty() }
        }
        val prColumn = anyPrs && contentWidth >= if (anyMergeWarning) 780.dp else 720.dp
        val sideTimes = contentWidth >= 480.dp
        if (bands.needsYou.isEmpty() && bands.activeRecent.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text("No sessions match your filters", color = Muted)
            }
        }
        LazyColumn(
            state = state,
            contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 4.dp, bottom = 88.dp),
            verticalArrangement = Arrangement.spacedBy(spacing.gap(7)),
        ) {
            if (bands.needsYou.isNotEmpty()) {
                item(key = "band-needs", contentType = "band") {
                    ToplineBandHeader("Needs you", bands.needsYou.size, Peach)
                }
                items(bands.needsYou, key = { "tl-${it.session.id}" }, contentType = { "row" }) { entry ->
                    ToplineRow(
                        entry = entry,
                        selected = selectedId == entry.session.id,
                        clock = clock,
                        showProject = true,
                        showMachine = prefs.boardComputer.isBlank(),
                        prColumn = prColumn,
                        showMergeColumn = anyMergeWarning,
                        sideTimes = sideTimes,
                        flowWidth = flowWidth,
                        flowPaused = flowPaused,
                        projectLabels = projectLabels,
                    ) { select(entry.session, order) }
                }
            }
            if (bands.activeRecent.isNotEmpty()) {
                item(key = "band-active", contentType = "band") {
                    ToplineBandHeader("Active & recent", bands.activeRecent.size, CrabColors.Cyan)
                }
                activeGroups.forEach { group ->
                    if (byComputer) {
                        item(key = "tl-machine-${group.machine}", contentType = "machine") {
                            MachineHeader(group.machine, group.count, group.machine in collapsed) {
                                collapsed = if (group.machine in collapsed) collapsed - group.machine else collapsed + group.machine
                            }
                        }
                    }
                    if (!byComputer || group.machine !in collapsed) {
                        group.projects.forEach { proj ->
                            if (byProject && proj.project.isNotEmpty()) {
                                item(key = "tl-proj-${group.machine}:${proj.project}", contentType = "project") {
                                    Text(
                                        BoardFilters.projectDisplayLabel(proj.project, projectLabels),
                                        color = CrabColors.Yellow,
                                        fontSize = 12.sp,
                                        fontWeight = FontWeight.Medium,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.semantics { heading() }.padding(start = 8.dp, top = spacing.gap(4)),
                                    )
                                }
                            }
                            items(proj.entries, key = { "tl-${it.session.id}" }, contentType = { "row" }) { entry ->
                                ToplineRow(
                                    entry = entry,
                                    selected = selectedId == entry.session.id,
                                    clock = clock,
                                    showProject = !byProject,
                                    showMachine = !byComputer && prefs.boardComputer.isBlank(),
                                    prColumn = prColumn,
                                    showMergeColumn = anyMergeWarning,
                                    sideTimes = sideTimes,
                                    flowWidth = flowWidth,
                                    flowPaused = flowPaused,
                                    projectLabels = projectLabels,
                                ) { select(entry.session, order) }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable private fun ToplineBandHeader(title: String, count: Int, accent: Color) {
    val spacing = LocalBoardSpacing.current
    Row(
        Modifier
            .fillMaxWidth()
            .semantics { heading() }
            .clip(RoundedCornerShape(5.dp))
            .background(accent.copy(alpha = .13f))
            .padding(horizontal = 10.dp, vertical = spacing.gap(6)),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, color = accent, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
        Text("$count", color = accent.copy(alpha = .85f), fontSize = 11.sp, fontWeight = FontWeight.Medium)
    }
}

@Composable private fun ToplineRow(
    entry: ToplineEntry,
    selected: Boolean,
    clock: State<Long>,
    showProject: Boolean,
    showMachine: Boolean,
    prColumn: Boolean,
    showMergeColumn: Boolean,
    sideTimes: Boolean,
    flowWidth: Dp,
    flowPaused: Boolean,
    projectLabels: List<BoardFilters.ProjectOption>,
    open: () -> Unit,
) {
    val spacing = LocalBoardSpacing.current
    val session = entry.session
    val rowFlow = if (flowWidth > 0.dp && session.active) session.flow else null
    val reserveFlow = flowWidth > 0.dp && (sideTimes || rowFlow != null)
    val selection by animateFloatAsState(if (selected) 1f else 0f, tween(if (selected) 120 else 350), label = "Topline selection")
    val bgColor = when {
        selection > 0.01f -> Peach.copy(alpha = .14f * selection)
        entry.needsYou -> Peach.copy(alpha = .065f)
        else -> Panel.copy(alpha = .65f)
    }
    val borderColor = when {
        selection > 0.01f -> Peach.copy(alpha = selection)
        entry.needsYou -> Peach.copy(alpha = .32f)
        else -> Color.White.copy(alpha = .07f)
    }
    val repo = if (showProject) BoardFilters.projectDisplayLabel(session.projectKey, projectLabels) else ""
    val machine = if (showMachine) session.machineGroup else ""
    val rawTitle = session.title.trim()
    val title = if (rawTitle.equals(entry.text, ignoreCase = true) || (repo.isNotEmpty() && rawTitle.equals(repo, ignoreCase = true))) "" else rawTitle
    val textColor = when {
        entry.needsYou -> Color(0xFFF7D2A8)
        session.active -> Color(0xFFE6EDF3)
        else -> Muted
    }

    Surface(
        onClick = open,
        color = bgColor,
        border = BorderStroke(if (selected) 2.dp else .75.dp, borderColor),
        shape = RoundedCornerShape(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .alpha(if (session.active) 1f else .58f)
            .semantics { this.selected = selected },
    ) {
        Box(Modifier.fillMaxWidth()) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 54.dp)
                    .padding(
                        start = 10.dp,
                        end = if (reserveFlow) flowWidth + 18.dp else 10.dp,
                        top = spacing.gap(10),
                        bottom = spacing.gap(10),
                    ),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val fg = remember(session.color) { runCatching { Color(android.graphics.Color.parseColor(session.color)) }.getOrDefault(Peach) }
                val bg = remember(session.background) { runCatching { Color(android.graphics.Color.parseColor(session.background)) }.getOrDefault(Panel) }
                val titleSp = if (sideTimes) 17.sp else 15.5.sp
                val chipWidthSp = with(LocalDensity.current) { 40.dp.toSp() }
                val chipHeightSp = (titleSp.value * 1.18f).sp
                val inlineChip = remember(session.glyph, fg, bg, chipWidthSp, chipHeightSp) {
                    mapOf(
                        "chip" to InlineTextContent(
                            Placeholder(
                                width = chipWidthSp,
                                height = chipHeightSp,
                                placeholderVerticalAlign = PlaceholderVerticalAlign.TextCenter,
                            ),
                        ) {
                            Box(
                                Modifier.fillMaxSize().padding(end = 6.dp),
                                contentAlignment = Alignment.CenterStart,
                            ) {
                                Surface(color = bg, shape = RoundedCornerShape(4.dp), modifier = Modifier.fillMaxSize()) {
                                    Box(contentAlignment = Alignment.Center) {
                                        FittedStatusText(session.glyph, fg)
                                    }
                                }
                            }
                        },
                    )
                }
                val headline = remember(entry.text) {
                    buildAnnotatedString {
                        appendInlineContent("chip", "")
                        append(entry.text)
                    }
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(spacing.gap(4))) {
                    Text(
                        headline,
                        inlineContent = inlineChip,
                        color = textColor,
                        fontSize = titleSp,
                        fontWeight = if (entry.needsYou) FontWeight.SemiBold else FontWeight.Medium,
                        lineHeight = spacing.lineHeight(if (sideTimes) 22 else 20),
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (title.isNotEmpty() || repo.isNotEmpty() || machine.isNotEmpty()) {
                        val meta = buildAnnotatedString {
                            var added = false
                            if (title.isNotEmpty()) {
                                withStyle(SpanStyle(color = CrabColors.Title)) { append(title) }
                                added = true
                            }
                            if (repo.isNotEmpty()) {
                                if (added) withStyle(SpanStyle(color = Muted)) { append(" · ") }
                                withStyle(SpanStyle(color = CrabColors.Yellow)) { append(repo) }
                                added = true
                            }
                            if (machine.isNotEmpty()) {
                                if (added) withStyle(SpanStyle(color = Muted)) { append(" · ") }
                                withStyle(SpanStyle(color = CrabColors.computer(session.machine))) { append(machine) }
                            }
                        }
                        Text(
                            meta,
                            fontSize = 12.sp,
                            lineHeight = spacing.lineHeight(16),
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    if (!sideTimes) {
                        BoardRecency(session, clock, showPrompt = true, showCompletion = true, showStatus = true, fontSize = 12.sp)
                    }
                    if (!prColumn && entry.prs.isNotEmpty()) {
                        ToplinePrColumn(entry.prs, aligned = false, showMergeColumn = false)
                    }
                }
                if (prColumn) {
                    ToplinePrColumn(
                        entry.prs,
                        aligned = true,
                        showMergeColumn = showMergeColumn,
                        modifier = Modifier.width(if (showMergeColumn) 324.dp else 268.dp),
                    )
                }
                if (sideTimes) {
                    BoardRecency(session, clock, showPrompt = true, showCompletion = true, showStatus = true, fontSize = 12.sp)
                }
            }
            if (rowFlow != null) {
                val clip = RoundedCornerShape(6.dp)
                Box(
                    Modifier
                        .matchParentSize()
                        .padding(end = 8.dp, top = spacing.gap(4), bottom = spacing.gap(4)),
                    contentAlignment = Alignment.CenterEnd,
                ) {
                    FlowScene(
                        rowFlow,
                        Modifier
                            .width(flowWidth)
                            .fillMaxHeight()
                            .clip(clip)
                            .border(.5.dp, Color.White.copy(alpha = .08f), clip),
                        paused = flowPaused,
                    )
                }
            }
        }
    }
}

@Composable private fun ToplinePrColumn(prs: List<PullRequest>, aligned: Boolean, showMergeColumn: Boolean, modifier: Modifier = Modifier) {
    val shown = prs.take(2)
    val overflow = (prs.size - shown.size).coerceAtLeast(0)
    Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        shown.forEachIndexed { index, pr ->
            ToplinePrLine(pr, aligned = aligned, showMergeColumn = showMergeColumn, overflow = if (index == shown.lastIndex) overflow else 0)
        }
    }
}

@Composable private fun ToplinePrLine(pr: PullRequest, aligned: Boolean, showMergeColumn: Boolean, overflow: Int) {
    val diff = toplineDiffCounts(pr)
    val warning = toplineMergeWarning(pr)
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
        FittedStatusText(
            "#${pr.number}",
            if (pr.primary || pr.watched) CrabColors.Purple else Muted,
            if (aligned) Modifier.width(44.dp) else Modifier,
        )
        PrState(pr, compact = true)
        if (aligned || diff != null) {
            Row(
                (if (aligned) Modifier.width(70.dp) else Modifier).semantics(mergeDescendants = true) {
                    if (diff != null) contentDescription = "${diff.first} additions, ${diff.second} deletions"
                },
                horizontalArrangement = Arrangement.spacedBy(3.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (diff != null) {
                    FittedStatusText("+${diff.first}", Mint, Modifier.weight(1f, fill = false))
                    FittedStatusText("−${diff.second}", CrabColors.Red, Modifier.weight(1f, fill = false))
                }
            }
        }
        val ciColor = when {
            pr.checks.isBlank() -> Muted
            pr.checksFailed > 0 -> CrabColors.Red
            pr.checksPending > 0 -> CrabColors.Yellow
            else -> Mint
        }
        FittedStatusText(
            pr.checks.ifBlank { "—" },
            ciColor,
            (if (aligned) Modifier.width(46.dp) else Modifier).semantics {
                contentDescription = when {
                    pr.checks.isBlank() -> "CI status unavailable"
                    pr.checksFailed > 0 -> "${pr.checksFailed} checks failed"
                    pr.checksPending > 0 -> "${pr.checksPending} checks pending"
                    else -> "Checks passed"
                }
            },
        )
        if (aligned || pr.unresolvedComments > 0) {
            FittedStatusText(
                if (pr.unresolvedComments > 0) "💬${pr.unresolvedComments}" else "",
                CrabColors.Orange,
                (if (aligned) Modifier.width(26.dp) else Modifier).semantics {
                    contentDescription = "Unresolved comments: ${pr.unresolvedComments}"
                },
            )
        }
        if (aligned || pr.state == "OPEN") {
            val approval = when {
                pr.state != "OPEN" -> Triple("—", "Not applicable", Muted)
                pr.review == "APPROVED" -> Triple("✓", "Approved", Mint)
                pr.review == "CHANGES_REQUESTED" -> Triple("✗", "Changes requested", CrabColors.Red)
                pr.reviewDismissed -> Triple("⊘", "Review dismissed", CrabColors.Orange)
                else -> Triple("◌", "Awaiting review", Muted)
            }
            FittedStatusText(
                approval.first,
                approval.third,
                (if (aligned) Modifier.width(14.dp) else Modifier).semantics { contentDescription = "Approval: ${approval.second}" },
            )
        }
        if ((aligned && showMergeColumn) || (!aligned && warning.isNotEmpty())) {
            val mergeColor = if (warning == "Conflicts") CrabColors.Red else CrabColors.Yellow
            FittedStatusText(
                warning,
                mergeColor,
                (if (aligned) Modifier.width(50.dp) else Modifier).semantics {
                    if (warning.isNotEmpty()) contentDescription = "Branch status: $warning"
                },
            )
        }
        if (overflow > 0) {
            FittedStatusText("+$overflow", Muted)
        }
    }
}
