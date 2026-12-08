package com.crabigator.app

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected as semSelected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

/** Offline 3-mode walkthrough (`Topline`, `List`, `PRs`). Never creates an API client or saves preferences. */
@OptIn(ExperimentalLayoutApi::class)
@Composable internal fun DemoView(onPair: (() -> Unit)? = null, done: () -> Unit) {
    var workspace by remember { mutableStateOf(SampleWorkspaceState.create()) }
    var prefs by remember { mutableStateOf(SampleWorkspaceState.defaultPreferences()) }
    var mode by rememberSaveable { mutableStateOf("topline") } // list | prs | topline
    var selectedId by rememberSaveable { mutableStateOf<String?>(null) }
    var expanded by rememberSaveable { mutableStateOf(true) }
    var collapsedMachines by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var viewOpen by remember { mutableStateOf(false) }
    var draft by rememberSaveable { mutableStateOf("") }
    var pinned by rememberSaveable(selectedId) { mutableStateOf(true) }
    val clock = produceState(System.currentTimeMillis() / 1000) {
        while (true) { value = System.currentTimeMillis() / 1000; delay(1000) }
    }
    val selected = workspace.sessions.firstOrNull { it.id == selectedId }
    val spacing = animatedBoardSpacing(prefs.density)
    val needsCount = remember(workspace, prefs, clock.value / 60) {
        workspace.needsYouCount(prefs, clock.value)
    }
    val gridState = rememberLazyGridState()
    val boardState = rememberLazyListState()
    val toplineState = rememberLazyListState()
    val ordering = remember { RosterOrder() }
    val machines = remember(workspace.sessions) { workspace.sessions.map { it.machineGroup }.distinct() }
    val layout = remember(workspace, machines, prefs.grouping, prefs.order, prefs.groupByComputer, clock.value / 60) {
        ordering.update(workspace.sessions, workspace.prs, machines, clock.value, 0L, prefs.grouping, prefs.order, prefs.groupByComputer)
    }
    val visible = remember(layout, prefs, clock.value / 60) {
        layout.filtered(prefs.showEnded, "", prefs, clock.value)
    }
    val projects = remember(workspace, prefs, mode, clock.value / 60) {
        BoardFilters.projects(workspace.sessions, workspace.prs, prefs, mode == "list", clock.value)
    }

    fun selectSession(session: Session) {
        selectedId = session.id
        expanded = false
        draft = ""
        pinned = true
    }

    BackHandler {
        when {
            viewOpen -> viewOpen = false
            selectedId != null -> { selectedId = null; expanded = true }
            else -> done()
        }
    }

    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding().background(Ink)) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (selected != null) {
                TextButton(onClick = { selectedId = null; expanded = true }) { Text("Back") }
            }
            Text(
                "Crabigator demo",
                modifier = Modifier.weight(1f).padding(vertical = 8.dp),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (workspace.hasChanges) {
                TextButton(onClick = { workspace = SampleWorkspaceState.create(); draft = ""; pinned = true }) {
                    Text("Reset", color = CrabColors.Cyan)
                }
            }
            if (onPair != null) {
                TextButton(onClick = { done(); onPair() }) {
                    Text("Pair", color = Peach, fontWeight = FontWeight.SemiBold)
                }
            }
            TextButton(onClick = done) { Text("Done") }
        }
        Row(
            Modifier.fillMaxWidth().background(Panel).padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(Modifier.size(6.dp).background(Mint, CircleShape))
            Text(
                "Sample data · Nothing is sent to a computer or AI service",
                color = Mint,
                style = MaterialTheme.typography.bodySmall,
            )
        }

        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val wide = maxWidth >= 700.dp
            val showSplit = wide && selected != null && !expanded

            @Composable fun boardPane(modifier: Modifier, fullScreen: Boolean) {
                Box(modifier.fillMaxHeight()) {
                    Column(Modifier.fillMaxSize()) {
                        Row(
                            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                when (mode) {
                                    "topline" -> "Needs you pinned first"
                                    "prs" -> "Open pull requests"
                                    else -> "Grouped by computer"
                                },
                                color = MutedText,
                                fontSize = 12.sp,
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (wide && selected != null) {
                                Control(
                                    if (expanded) R.drawable.ic_collapse else R.drawable.ic_expand,
                                    if (expanded) "Return to session" else "Expand board",
                                ) { expanded = !expanded }
                            }
                            ViewButton(viewOpen) { viewOpen = !viewOpen }
                        }
                        CompositionLocalProvider(LocalBoardSpacing provides spacing) {
                            when (mode) {
                                "topline" -> ToplineBoard(
                                    roster = workspace.sessions,
                                    pullRequests = workspace.prs,
                                    clock = clock,
                                    query = "",
                                    selectedId = selectedId.takeUnless { expanded },
                                    state = toplineState,
                                    select = { s, _ -> selectSession(s) },
                                    prefs = prefs,
                                    fullScreen = fullScreen,
                                    flowPaused = false,
                                    projectLabels = projects,
                                )
                                "list" -> BoxWithConstraints(Modifier.weight(1f)) {
                                    val count = (maxWidth.value / 320).toInt().coerceAtLeast(1)
                                    val cardWidth = (maxWidth - 24.dp - 8.dp * (count - 1)) / count
                                    val flowWidth = if (fullScreen && "flow" in prefs.listRowItems) (cardWidth * .16f).coerceAtMost(110.dp) else 0.dp
                                    val groups = visible.list
                                    val counts = groups.groupBy { it.machine }.mapValues { (_, sec) -> sec.sumOf { it.sessions.size } }
                                    LazyVerticalGrid(
                                        columns = GridCells.Fixed(count),
                                        state = gridState,
                                        contentPadding = PaddingValues(12.dp, 4.dp, 12.dp, 86.dp),
                                        verticalArrangement = Arrangement.spacedBy(spacing.gap(8)),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        groups.forEachIndexed { index, group ->
                                            if (index == 0 || groups[index - 1].machine != group.machine) {
                                                stickyHeader(key = "demo-machine-${group.machine}") {
                                                    MachineHeader(group.machine, counts.getValue(group.machine), group.machine in collapsedMachines) {
                                                        collapsedMachines = if (group.machine in collapsedMachines) collapsedMachines - group.machine else collapsedMachines + group.machine
                                                    }
                                                }
                                            }
                                            if (group.machine in collapsedMachines) return@forEachIndexed
                                            if (group.project.isNotEmpty()) {
                                                item(key = "demo-proj-${group.machine}-${group.project}", span = { GridItemSpan(maxLineSpan) }) {
                                                    Text(BoardFilters.projectDisplayLabel(group.project, projects), color = Muted, fontSize = 12.sp, modifier = Modifier.padding(vertical = 4.dp))
                                                }
                                            }
                                            gridItems(group.sessions, key = { it.id }) { session ->
                                                SessionCard(
                                                    session = session,
                                                    selected = !expanded && session.id == selectedId,
                                                    now = clock,
                                                    prefs = prefs,
                                                    showMachine = false,
                                                    flowWidth = flowWidth,
                                                ) { selectSession(session) }
                                            }
                                        }
                                    }
                                }
                                else -> PrBoard(
                                    groups = visible.board,
                                    watched = emptyList(),
                                    clock = clock,
                                    query = "",
                                    selectedId = selectedId.takeUnless { expanded },
                                    collapsed = collapsedMachines,
                                    state = boardState,
                                    toggle = { machine ->
                                        collapsedMachines = if (machine in collapsedMachines) collapsedMachines - machine else collapsedMachines + machine
                                    },
                                    select = { s, _ -> selectSession(s) },
                                    prefs = prefs,
                                    fullScreen = fullScreen,
                                    flowPaused = false,
                                    projectLabels = projects,
                                )
                            }
                        }
                    }
                    DemoModeFooter(
                        mode = mode,
                        needsCount = needsCount,
                        modifier = Modifier.align(Alignment.BottomCenter).padding(12.dp),
                    ) { next ->
                        if (next == mode && wide && selected != null) expanded = !expanded
                        else mode = next
                    }
                }
            }

            if (wide) {
                Row(Modifier.fillMaxSize()) {
                    boardPane(if (showSplit) Modifier.width(330.dp) else Modifier.fillMaxWidth(), fullScreen = !showSplit)
                    if (showSplit && selected != null) {
                        Box(Modifier.width(1.dp).fillMaxHeight().background(Hairline))
                        DemoSessionDetail(
                            session = selected,
                            workspace = workspace,
                            prefs = prefs,
                            draft = draft,
                            pinned = pinned,
                            wide = true,
                            onDraft = { draft = it },
                            onPinned = { pinned = it },
                            onFontSize = { prefs = prefs.copy(fontSize = it.coerceIn(9, 24)) },
                            onToggleWidgets = { prefs = prefs.copy(widgets = !prefs.widgets) },
                            onPromptAction = { action ->
                                workspace = workspace.handlePromptAction(selected.id, action)
                                pinned = true
                            },
                            onSend = {
                                workspace = workspace.sendMessage(selected.id, draft)
                                draft = ""
                                pinned = true
                            },
                            onClose = { selectedId = null; expanded = true },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            } else if (selected != null) {
                DemoSessionDetail(
                    session = selected,
                    workspace = workspace,
                    prefs = prefs,
                    draft = draft,
                    pinned = pinned,
                    wide = false,
                    onDraft = { draft = it },
                    onPinned = { pinned = it },
                    onFontSize = { prefs = prefs.copy(fontSize = it.coerceIn(9, 24)) },
                    onToggleWidgets = { prefs = prefs.copy(widgets = !prefs.widgets) },
                    onPromptAction = { action ->
                        workspace = workspace.handlePromptAction(selected.id, action)
                        pinned = true
                    },
                    onSend = {
                        workspace = workspace.sendMessage(selected.id, draft)
                        draft = ""
                        pinned = true
                    },
                    onClose = { selectedId = null; expanded = true },
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                boardPane(Modifier.fillMaxWidth(), fullScreen = true)
            }

            if (viewOpen) {
                DemoViewPopover(
                    prefs = prefs,
                    onChange = { prefs = it },
                    onDismiss = { viewOpen = false },
                )
            }
        }
    }
}

@Composable private fun DemoModeFooter(
    mode: String,
    needsCount: Int,
    modifier: Modifier = Modifier,
    onSelect: (String) -> Unit,
) {
    Surface(
        modifier = modifier,
        color = Panel,
        shape = RoundedCornerShape(22.dp),
        shadowElevation = 12.dp,
        border = BorderStroke(1.dp, Muted.copy(alpha = .2f)),
    ) {
        Row(Modifier.padding(4.dp), horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
            listOf(
                Triple("list", "List", R.drawable.ic_list),
                Triple("prs", "PRs", R.drawable.ic_board),
                Triple("topline", "Topline", R.drawable.ic_topline),
            ).forEach { (id, label, iconRes) ->
                val selected = mode == id
                val tint = if (selected) Peach else Muted
                Row(
                    Modifier
                        .clip(RoundedCornerShape(18.dp))
                        .background(if (selected) Peach.copy(alpha = .18f) else Color.Transparent)
                        .clickable(role = Role.Tab) { onSelect(id) }
                        .semantics { semSelected = selected }
                        .padding(horizontal = 12.dp, vertical = 9.dp),
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(painterResource(iconRes), null, tint = tint, modifier = Modifier.size(16.dp))
                    Text(label, color = tint, fontSize = 12.sp, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium)
                    if (id == "topline" && needsCount > 0) {
                        Text(
                            "$needsCount",
                            color = Peach,
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier.background(Peach.copy(alpha = .22f), CircleShape).padding(horizontal = 5.dp, vertical = 1.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable private fun DemoSessionDetail(
    session: Session,
    workspace: SampleWorkspaceState,
    prefs: UiPreferences,
    draft: String,
    pinned: Boolean,
    wide: Boolean,
    onDraft: (String) -> Unit,
    onPinned: (Boolean) -> Unit,
    onFontSize: (Int) -> Unit,
    onToggleWidgets: () -> Unit,
    onPromptAction: (PromptActions.Action) -> Unit,
    onSend: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val details = workspace.details[session.id].orEmpty()
    val modules = remember(details, session) { SessionModuleData(session, details) }
    val prs = remember(workspace.prs, session.id) { workspace.prsFor(session.id) }
    val screen = workspace.screens[session.id].orEmpty()
    val prompt = workspace.prompts[session.id]
    val keyboardVisible = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val focus = LocalFocusManager.current
    Column(modifier.fillMaxHeight().background(Ink)) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (wide) {
                Control(R.drawable.ic_close, "Close session", onClick = onClose)
            }
            Column(Modifier.weight(1f).padding(horizontal = 6.dp)) {
                Text(session.title, color = CrabColors.Title, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    "${session.machine} · ${session.platform.replaceFirstChar { it.uppercase() }} · ${if (session.active) "Sample" else "Ended"}",
                    color = if (session.active) Mint else Muted,
                    fontSize = 11.sp,
                    maxLines = 1,
                )
            }
            TextButton(onClick = { onFontSize(prefs.fontSize - 1) }) { Text("A−") }
            TextButton(onClick = { onFontSize(prefs.fontSize + 1) }) { Text("A+") }
            Control(R.drawable.ic_follow_output, if (pinned) "Stop following output" else "Follow latest output", selected = pinned) {
                onPinned(!pinned)
            }
        }
        HorizontalDivider(color = Hairline)
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val contentHeight = (maxHeight - 44.dp).coerceAtLeast(0.dp)
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.weight(1f).fillMaxWidth().background(Color(0xFF0B0F14))) {
                    key(session.id) { TerminalViewport("", screen, prefs, pinned, onPinned) }
                }
                AnimatedVisibility(
                    prefs.widgets,
                    enter = expandVertically(spring(dampingRatio = .86f, stiffness = 400f), expandFrom = Alignment.Bottom),
                    exit = shrinkVertically(tween(220, easing = FastOutSlowInEasing), shrinkTowards = Alignment.Bottom),
                ) {
                    SessionModules(session, modules, prefs, prs, Modifier.heightIn(max = contentHeight * .42f), revealScope = this)
                }
                SessionSummaryBar(session, modules.stats, prefs, prefs.widgets, modules, prs, onToggleWidgets)
            }
        }
        if (prompt != null && !keyboardVisible) {
            key(session.id) {
                PromptTransition(prompt, disabled = false, send = onPromptAction)
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(10.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedTextField(
                value = draft,
                onValueChange = onDraft,
                label = { Text("Try a sample message") },
                maxLines = 4,
                modifier = Modifier.weight(1f),
            )
            TextButton(
                enabled = draft.isNotBlank(),
                onClick = { onSend(); focus.clearFocus() },
            ) { Text("Send") }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable private fun DemoViewPopover(
    prefs: UiPreferences,
    onChange: (UiPreferences) -> Unit,
    onDismiss: () -> Unit,
) {
    fun toggleItem(key: String) {
        if (key == "flow") {
            val next = prefs.listFlow == false
            onChange(prefs.copy(listFlow = next, boardFlow = next))
            return
        }
        val current = prefs.listRowItems
        val enable = key !in current
        val nextList = if (enable) prefs.listRowItems - "flow" + key else prefs.listRowItems - "flow" - key
        val nextBoard = if (enable) prefs.boardRowItems - "flow" + key else prefs.boardRowItems - "flow" - key
        val nextStats = if (key == "context") {
            if (enable) prefs.sessionStatItems + "context" else prefs.sessionStatItems - "context"
        } else prefs.sessionStatItems
        onChange(prefs.copy(boardRecaps = if (key == "recap") enable else prefs.boardRecaps, listRow = nextList, boardRow = nextBoard, sessionStats = nextStats))
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Panel,
        title = { Text("View demo") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("Row items", color = MutedText, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("recap" to "Recap", "flow" to "Flow scenes", "context" to "Context", "git" to "Git").forEach { (key, label) ->
                        FilterChip(
                            selected = key in prefs.listRowItems,
                            onClick = { toggleItem(key) },
                            label = { Text(label) },
                        )
                    }
                    FilterChip(
                        selected = prefs.showEnded,
                        onClick = { onChange(prefs.copy(showEnded = !prefs.showEnded)) },
                        label = { Text("Ended sessions") },
                    )
                }
                Text("Row spacing", color = MutedText, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("compact" to "Compact", "comfortable" to "Normal", "relaxed" to "Relaxed").forEach { (id, label) ->
                        FilterChip(
                            selected = prefs.density == id,
                            onClick = { onChange(prefs.copy(density = id)) },
                            label = { Text(label, maxLines = 1) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                Text("Changes apply only to this offline demo and do not overwrite saved preferences.", color = MutedText, fontSize = 11.sp)
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Done", color = CrabColors.Cyan) }
        },
    )
}
