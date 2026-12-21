package com.crabigator.app

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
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
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

internal data class ToplineEntry(
    val session: Session,
    val prs: List<PullRequest>,
    val needsYou: Boolean,
    val isDone: Boolean = false,
    val rank: Int,
    val activityAt: Long,
    val text: String,
) {
    /** Live CLI question or permission prompt — never dismissible as handled or Done. */
    val isInteractiveNeedsYou: Boolean get() = needsYou && session.attention
    /** Topline-inferred ask from recap/variants (no live CLI prompt) — dismissible as handled. */
    val canMarkHandled: Boolean get() = needsYou && !session.attention && session.topline?.needsYou == true
    /** Recap ask dismissed for this turn — shown in Active & recent and restorable. */
    val canRestoreNeedsYou: Boolean get() = !needsYou && !isDone && session.active && !session.attention && session.topline?.handled == true
    /** Idle/completed active session movable to Done until the next prompt. */
    val canMarkDone: Boolean get() = !isDone && session.active && !session.attention && session.state != "thinking"
    /** User-marked Done session movable back to Active & recent. */
    val canRestoreFromDone: Boolean get() = isDone
}

internal data class ToplineBands(
    val needsYou: List<ToplineEntry>,
    val activeRecent: List<ToplineEntry>,
    val done: List<ToplineEntry> = emptyList(),
)

internal fun toplineIsDone(session: Session): Boolean {
    if (!session.active) return false
    if (session.attention || session.state == "thinking") return false
    return session.topline?.done == true
}

internal fun toplineNeedsYou(session: Session, prs: List<PullRequest> = emptyList()): Boolean {
    if (!session.active) return false
    if (session.attention) return true
    if (session.state == "thinking") return false
    if (session.topline?.done == true) return false
    return session.topline?.needsYou == true && session.topline.handled != true
}

internal fun toplineRank(session: Session, prs: List<PullRequest> = emptyList()): Int = when {
    !session.active -> 5
    session.state == "permission" -> 0
    session.state == "question" -> 1
    session.state == "thinking" -> 3
    session.topline?.done == true -> 5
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
        val done = toplineIsDone(session)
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
                isDone = done,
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
        activeRecent = entries.filter { !it.needsYou && !it.isDone },
        done = entries.filter { it.isDone },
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
    onSetHandled: ((Session, Boolean) -> Unit)? = null,
    onSetDone: ((Session, Boolean) -> Unit)? = null,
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
    var openSwipeId by remember { mutableStateOf<String?>(null) }
    val order = remember(bands.needsYou, activeGroups, bands.done) {
        (bands.needsYou + activeGroups.flatMap { g -> g.projects.flatMap { it.entries } } + bands.done).map { it.session }
    }
    val shown = prefs.toplineRowItems
    val showFlow = fullScreen && "flow" in shown
    val showPrs = "prs" in shown
    val showAnyTimes = "status" in shown || "promptRecency" in shown || "completionRecency" in shown

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val flowWidth = if (showFlow) maxWidth * .15f else 0.dp
        val contentWidth = maxWidth - 24.dp - if (flowWidth > 0.dp) flowWidth + 10.dp else 0.dp
        val allEntries = bands.needsYou + bands.activeRecent + bands.done
        val anyPrs = showPrs && allEntries.any { it.prs.isNotEmpty() }
        val anyMergeWarning = anyPrs && allEntries.any { entry ->
            entry.prs.take(2).any { toplineMergeWarning(it).isNotEmpty() }
        }
        val prColumn = anyPrs && contentWidth >= if (anyMergeWarning) 780.dp else 720.dp
        val sideTimes = showAnyTimes && contentWidth >= 480.dp
        if (bands.needsYou.isEmpty() && bands.activeRecent.isEmpty() && bands.done.isEmpty()) {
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
                        shown = shown,
                        openSwipeId = openSwipeId,
                        onOpenSwipeChange = { openSwipeId = it },
                        onSetHandled = onSetHandled,
                        onSetDone = onSetDone,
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
                                    shown = shown,
                                    openSwipeId = openSwipeId,
                                    onOpenSwipeChange = { openSwipeId = it },
                                    onSetHandled = onSetHandled,
                                    onSetDone = onSetDone,
                                ) { select(entry.session, order) }
                            }
                        }
                    }
                }
            }
            if (bands.done.isNotEmpty()) {
                item(key = "band-done", contentType = "band") {
                    ToplineBandHeader("Done", bands.done.size, CrabColors.Green)
                }
                items(bands.done, key = { "tl-${it.session.id}" }, contentType = { "row" }) { entry ->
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
                        shown = shown,
                        openSwipeId = openSwipeId,
                        onOpenSwipeChange = { openSwipeId = it },
                        onSetHandled = onSetHandled,
                        onSetDone = onSetDone,
                    ) { select(entry.session, order) }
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

private data class ToplineSwipeAction(
    val glyph: String,
    val label: String,
    val restingBg: Color,
    val commitBg: Color,
    val restingFg: Color,
    val perform: () -> Unit,
)

@OptIn(ExperimentalFoundationApi::class)
@Composable internal fun ToplineRow(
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
    shown: Set<String> = UiPreferences.TOPLINE_ROW_ITEMS.toSet(),
    openSwipeId: String? = null,
    onOpenSwipeChange: (String?) -> Unit = {},
    onSetHandled: ((Session, Boolean) -> Unit)? = null,
    onSetDone: ((Session, Boolean) -> Unit)? = null,
    open: () -> Unit,
) {
    val spacing = LocalBoardSpacing.current
    val session = entry.session
    val showChip = "chip" in shown
    val showTitleItem = "title" in shown
    val showRepoItem = "repo" in shown
    val showBranchItem = "branch" in shown
    val showMachineItem = "machine" in shown
    val showStatusItem = "status" in shown
    val showPromptItem = "promptRecency" in shown
    val showCompletionItem = "completionRecency" in shown
    val showPrsItem = "prs" in shown
    val showFlowItem = "flow" in shown
    val showAnyTimes = showStatusItem || showPromptItem || showCompletionItem
    val rowFlow = if (showFlowItem && flowWidth > 0.dp && session.active) session.flow else null
    val reserveFlow = showFlowItem && flowWidth > 0.dp && (sideTimes || rowFlow != null)
    val selection by animateFloatAsState(if (selected) 1f else 0f, tween(if (selected) 120 else 350), label = "Topline selection")
    val isRecapNeeds = entry.canMarkHandled
    val isLiveNeeds = entry.isInteractiveNeedsYou
    val accentBarColor = when {
        isLiveNeeds -> if (session.state == "permission") CrabColors.Yellow else CrabColors.DarkOrange
        isRecapNeeds -> CrabColors.Recap
        else -> null
    }
    val bgColor = when {
        selection > 0.01f -> Peach.copy(alpha = .14f * selection)
        isRecapNeeds -> Color(0xFF151C29)
        isLiveNeeds -> Color(0xFF1D1B17)
        else -> Panel.copy(alpha = .65f)
    }
    val borderColor = when {
        selection > 0.01f -> Peach.copy(alpha = selection)
        isRecapNeeds -> CrabColors.Recap.copy(alpha = .36f)
        isLiveNeeds -> Peach.copy(alpha = .42f)
        else -> Color.White.copy(alpha = .07f)
    }
    val repo = if (showProject && showRepoItem) BoardFilters.projectDisplayLabel(session.projectKey, projectLabels) else ""
    val branch = if (showBranchItem) session.branch.trim() else ""
    val machine = if (showMachine && showMachineItem) session.machineGroup else ""
    val rawTitle = session.title.trim()
    val title = if (!showTitleItem || rawTitle.equals(entry.text, ignoreCase = true) || (repo.isNotEmpty() && rawTitle.equals(repo, ignoreCase = true))) "" else rawTitle
    val textColor = when {
        entry.needsYou -> Color(0xFFF7D2A8)
        session.active -> Color(0xFFE6EDF3)
        else -> Muted
    }

    val swipeAction: ToplineSwipeAction? = when {
        isRecapNeeds && onSetHandled != null -> ToplineSwipeAction(
            glyph = "✓",
            label = "Handled",
            restingBg = Color(0xFF1B4D2E),
            commitBg = Color(0xFF277844),
            restingFg = Color(0xFFB9FFD0),
            perform = { onSetHandled(session, true) },
        )
        !entry.needsYou && entry.canMarkDone && onSetDone != null -> ToplineSwipeAction(
            glyph = "✓",
            label = "Done",
            restingBg = Color(0xFF1B4D2E),
            commitBg = Color(0xFF277844),
            restingFg = Color(0xFFB9FFD0),
            perform = { onSetDone(session, true) },
        )
        entry.canRestoreFromDone && onSetDone != null -> ToplineSwipeAction(
            glyph = "↩",
            label = "Active",
            restingBg = Color(0xFF1A3A4A),
            commitBg = Color(0xFF24556D),
            restingFg = Color(0xFFBFE8FA),
            perform = { onSetDone(session, false) },
        )
        else -> null
    }
    val swipeEnabled = swipeAction != null
    val hasContextActions = ((entry.canMarkHandled || entry.canRestoreNeedsYou) && onSetHandled != null) ||
        ((entry.canMarkDone || entry.canRestoreFromDone) && onSetDone != null)
    val density = LocalDensity.current
    val haptic = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val openWidthPx = with(density) { 96.dp.toPx() }
    val fullThresholdPx = with(density) { 148.dp.toPx() }
    val offsetX = remember(session.id) { Animatable(0f) }
    var menuOpen by remember(session.id) { mutableStateOf(false) }

    LaunchedEffect(openSwipeId, swipeEnabled) {
        if (!swipeEnabled || openSwipeId != session.id) {
            if (offsetX.value != 0f) offsetX.animateTo(0f, spring(stiffness = 420f))
        }
    }

    val revealPx = (-offsetX.value).coerceAtLeast(0f)
    val commitReady = revealPx >= fullThresholdPx
    val shape = RoundedCornerShape(8.dp)

    Box(
        Modifier
            .fillMaxWidth()
            .clip(shape),
    ) {
        if (swipeAction != null && revealPx > 1f) {
            Box(
                Modifier
                    .matchParentSize()
                    .background(if (commitReady) swipeAction.commitBg else swipeAction.restingBg)
                    .clickable {
                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                        onOpenSwipeChange(null)
                        swipeAction.perform()
                    }
                    .padding(end = 16.dp),
                contentAlignment = Alignment.CenterEnd,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(
                        swipeAction.glyph,
                        color = if (commitReady) Color.White else swipeAction.restingFg,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        swipeAction.label,
                        color = if (commitReady) Color.White else swipeAction.restingFg,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
            }
        }

        Box(
            Modifier
                .fillMaxWidth()
                .offset { IntOffset(offsetX.value.roundToInt(), 0) }
                .then(
                    if (swipeAction != null) {
                        Modifier.pointerInput(session.id, swipeAction.label) {
                            var crossed = false
                            detectHorizontalDragGestures(
                                onDragStart = {
                                    crossed = false
                                    if (openSwipeId != null && openSwipeId != session.id) {
                                        onOpenSwipeChange(null)
                                    }
                                },
                                onHorizontalDrag = { _, dragAmount ->
                                    val raw = offsetX.value + dragAmount
                                    val clamped = when {
                                        raw > 0f -> raw * 0.15f
                                        raw < -fullThresholdPx * 1.5f -> -fullThresholdPx * 1.5f
                                        else -> raw
                                    }
                                    scope.launch { offsetX.snapTo(clamped) }
                                    val nowCrossed = -clamped >= fullThresholdPx
                                    if (nowCrossed != crossed) {
                                        crossed = nowCrossed
                                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    }
                                },
                                onDragCancel = {
                                    scope.launch { offsetX.animateTo(0f, spring(stiffness = 420f)) }
                                    if (openSwipeId == session.id) onOpenSwipeChange(null)
                                },
                                onDragEnd = {
                                    val current = offsetX.value
                                    if (-current >= fullThresholdPx) {
                                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                        onOpenSwipeChange(null)
                                        scope.launch { offsetX.snapTo(0f) }
                                        swipeAction.perform()
                                    } else if (-current >= openWidthPx * 0.5f) {
                                        onOpenSwipeChange(session.id)
                                        scope.launch { offsetX.animateTo(-openWidthPx, spring(stiffness = 420f)) }
                                    } else {
                                        if (openSwipeId == session.id) onOpenSwipeChange(null)
                                        scope.launch { offsetX.animateTo(0f, spring(stiffness = 420f)) }
                                    }
                                },
                            )
                        }
                    } else Modifier,
                ),
        ) {
            Surface(
                color = bgColor,
                border = BorderStroke(if (selected) 2.dp else .75.dp, borderColor),
                shape = shape,
                modifier = Modifier
                    .fillMaxWidth()
                    .alpha(when {
                        !session.active -> .58f
                        entry.isDone -> .72f
                        else -> 1f
                    })
                    .semantics { this.selected = selected }
                    .combinedClickable(
                        onClick = {
                            if (openSwipeId == session.id) {
                                onOpenSwipeChange(null)
                            } else {
                                if (openSwipeId != null) onOpenSwipeChange(null)
                                open()
                            }
                        },
                        onLongClick = if (hasContextActions) {
                            {
                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                menuOpen = true
                            }
                        } else null,
                    ),
            ) {
                Box(Modifier.fillMaxWidth()) {
                    if (accentBarColor != null) {
                        Box(
                            Modifier
                                .align(Alignment.CenterStart)
                                .width(3.dp)
                                .fillMaxHeight()
                                .padding(vertical = 3.dp)
                                .clip(RoundedCornerShape(2.dp))
                                .background(accentBarColor),
                        )
                    }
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
                        val headline = remember(entry.text, showChip) {
                            buildAnnotatedString {
                                if (showChip) appendInlineContent("chip", "")
                                append(entry.text)
                            }
                        }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(spacing.gap(4))) {
                            Text(
                                headline,
                                inlineContent = if (showChip) inlineChip else emptyMap(),
                                color = textColor,
                                fontSize = titleSp,
                                fontWeight = if (entry.needsYou) FontWeight.SemiBold else FontWeight.Medium,
                                lineHeight = spacing.lineHeight(if (sideTimes) 22 else 20),
                                maxLines = 3,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (title.isNotEmpty() || repo.isNotEmpty() || branch.isNotEmpty() || machine.isNotEmpty()) {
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
                                    if (branch.isNotEmpty()) {
                                        if (added) withStyle(SpanStyle(color = Muted)) { append(" · ") }
                                        withStyle(SpanStyle(color = Color(0xFF7EE787))) { append("⎇ $branch") }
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
                            if (!sideTimes && showAnyTimes) {
                                ToplineStatusAndBadge(entry, clock, showStatusItem, showPromptItem, showCompletionItem)
                            }
                            if (!prColumn && showPrsItem && entry.prs.isNotEmpty()) {
                                ToplinePrColumn(entry.prs, aligned = false, showMergeColumn = false)
                            }
                        }
                        if (prColumn && showPrsItem) {
                            ToplinePrColumn(
                                entry.prs,
                                aligned = true,
                                showMergeColumn = showMergeColumn,
                                modifier = Modifier.width(if (showMergeColumn) 324.dp else 268.dp),
                            )
                        }
                        if (sideTimes && showAnyTimes) {
                            ToplineStatusAndBadge(entry, clock, showStatusItem, showPromptItem, showCompletionItem)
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

            DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                if (entry.canMarkHandled && onSetHandled != null) {
                    DropdownMenuItem(
                        text = { Text("Mark as handled", color = CrabColors.Green, fontWeight = FontWeight.SemiBold) },
                        onClick = {
                            menuOpen = false
                            onOpenSwipeChange(null)
                            onSetHandled(session, true)
                        },
                    )
                } else if (entry.canRestoreNeedsYou && onSetHandled != null) {
                    DropdownMenuItem(
                        text = { Text("Move back to Needs you", color = Peach, fontWeight = FontWeight.Medium) },
                        onClick = {
                            menuOpen = false
                            onSetHandled(session, false)
                        },
                    )
                }
                if (entry.canMarkDone && onSetDone != null) {
                    DropdownMenuItem(
                        text = { Text("Move to Done", color = CrabColors.Green, fontWeight = FontWeight.SemiBold) },
                        onClick = {
                            menuOpen = false
                            onOpenSwipeChange(null)
                            onSetDone(session, true)
                        },
                    )
                } else if (entry.canRestoreFromDone && onSetDone != null) {
                    DropdownMenuItem(
                        text = { Text("Move back to Active", color = CrabColors.Cyan, fontWeight = FontWeight.Medium) },
                        onClick = {
                            menuOpen = false
                            onOpenSwipeChange(null)
                            onSetDone(session, false)
                        },
                    )
                }
                DropdownMenuItem(
                    text = { Text("Open session") },
                    onClick = {
                        menuOpen = false
                        open()
                    },
                )
            }
        }
    }
}

@Composable private fun ToplineStatusAndBadge(
    entry: ToplineEntry,
    clock: State<Long>,
    showStatus: Boolean = true,
    showPrompt: Boolean = true,
    showCompletion: Boolean = true,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        BoardRecency(entry.session, clock, showPrompt = showPrompt, showCompletion = showCompletion, showStatus = showStatus, fontSize = 12.sp)
        if (showStatus) when {
            entry.isInteractiveNeedsYou -> {
                val isPerm = entry.session.state == "permission"
                val tone = if (isPerm) CrabColors.Yellow else CrabColors.DarkOrange
                Text(
                    if (isPerm) "Permission" else "Live prompt",
                    color = tone,
                    fontSize = 10.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    modifier = Modifier
                        .clip(RoundedCornerShape(4.dp))
                        .background(tone.copy(alpha = .15f))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
            entry.canMarkHandled -> {
                Text(
                    "Recap",
                    color = Color(0xFF82AAFF),
                    fontSize = 10.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    modifier = Modifier
                        .clip(RoundedCornerShape(4.dp))
                        .background(CrabColors.Recap.copy(alpha = .18f))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
            entry.canRestoreNeedsYou -> {
                Text(
                    "✓ Handled",
                    color = CrabColors.Green,
                    fontSize = 10.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    modifier = Modifier
                        .clip(RoundedCornerShape(4.dp))
                        .background(CrabColors.Green.copy(alpha = .12f))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
        }
    }
}

@Composable internal fun ToplineUndoToast(undo: ToplineUndo?, visible: Boolean, onUndo: () -> Unit) {
    AnimatedVisibility(
        visible = visible && undo != null,
        enter = fadeIn(tween(180)) + slideInVertically(tween(180)) { it / 2 },
        exit = fadeOut(tween(160)) + slideOutVertically(tween(160)) { it / 2 },
    ) {
        Surface(
            color = Color(0xFF232B35),
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, CrabColors.Green.copy(alpha = .32f)),
            shadowElevation = 8.dp,
            modifier = Modifier
                .fillMaxWidth()
                .widthIn(max = 420.dp)
                .padding(horizontal = 14.dp),
        ) {
            Row(
                Modifier.padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text("✓", color = CrabColors.Green, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                Text(
                    undo?.message.orEmpty(),
                    color = Color(0xFFE6EDF3),
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Surface(
                    onClick = onUndo,
                    color = Peach.copy(alpha = .22f),
                    shape = RoundedCornerShape(7.dp),
                ) {
                    Text(
                        "Undo",
                        color = Color(0xFFF7D2A8),
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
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
