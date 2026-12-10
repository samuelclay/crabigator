package com.crabigator.app

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay

@Composable internal fun SessionDetail(s: AppState, model: SessionModel, wide: Boolean, close: () -> Unit, swipe: Modifier = Modifier, active: Boolean = true, viewOpen: Boolean = false, view: (Rect) -> Unit) {
    val session = s.selected ?: return
    val p by model.preferences.collectAsStateWithLifecycle()
    var viewAnchor by remember { mutableStateOf(Rect.Zero) }
    val moduleState = rememberSaveableStateHolder()
    var pinned by rememberSaveable(session.id) { mutableStateOf(true) }
    var loadingSlowly by remember(session.id) { mutableStateOf(false) }
    LaunchedEffect(session.id) { delay(8000); loadingSlowly = true }
    val modules = remember(s.details, session) { SessionModuleData(session, s.details) }
    val prs = remember(s.details["prs"], s.prs, session.id) { sessionPullRequests(s) }
    val hasOutput = s.history.isNotEmpty() || s.screen.isNotEmpty()
    val loaded = s.historyLoaded && s.screenLoaded
    Column(Modifier.fillMaxSize().imePadding()) {
        Box(Modifier.fillMaxWidth()) {
            Row(Modifier.fillMaxWidth().padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Control(if (wide) R.drawable.ic_close else R.drawable.ic_back, if (wide) "Close session" else "Back to list", onClick = close)
                Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(session.title, modifier = Modifier.weight(1f, fill = false), color = CrabColors.Title, maxLines = 2, overflow = TextOverflow.Ellipsis, fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium)
                        SessionInfoButton(session.shortId)
                    }
                    Text(if (s.connected) "${session.machine} · Live" else if (!session.active) "${session.machine} · Ended" else if (s.desktopStatusKnown) "${session.machine} · Disconnected" else "Connecting…", fontSize = 11.sp, lineHeight = 15.sp, color = if (s.connected) Mint else Muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Control(R.drawable.ic_follow_output, if (pinned) "Stop following output" else "Follow latest output", selected = pinned) { pinned = !pinned }
                ViewButton(viewOpen, Modifier.padding(horizontal = 4.dp).onGloballyPositioned { viewAnchor = it.boundsInRoot() }) { view(viewAnchor) }
            }
        }
        HorizontalDivider(color = Color(0xFF303A46))
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val contentHeight = (maxHeight - 44.dp).coerceAtLeast(0.dp)
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    Box(Modifier.then(if (p.terminalHeight == 0) Modifier.fillMaxHeight() else Modifier.height(p.terminalHeight.dp)).fillMaxWidth().then(swipe).background(Color(0xFF0B0F14))) {
                        if (!hasOutput) {
                            TerminalPlaceholder(session.active, loaded, loadingSlowly, model::reconnectSession, Modifier.align(Alignment.Center), disconnected = s.desktopStatusKnown && !s.connected)
                        } else key(session.id) { TerminalViewport(s.history, s.screen, p, pinned) { pinned = it } }
                    }
                }
                AnimatedVisibility(p.widgets,
                    enter = expandVertically(spring(dampingRatio = .86f, stiffness = 400f), expandFrom = Alignment.Bottom),
                    exit = shrinkVertically(tween(240, easing = FastOutSlowInEasing), shrinkTowards = Alignment.Bottom)) {
                    val reveal = this
                    moduleState.SaveableStateProvider(session.id) {
                        SessionModules(session, modules, p, prs, Modifier.heightIn(max = contentHeight * .45f), revealScope = reveal)
                    }
                }
                SessionSummaryBar(session, modules.stats, p, p.widgets, modules, prs) { model.style { it.copy(widgets = !it.widgets) } }
            }
        }
        key(session.id) {
            PromptTransition(s.prompt, s.sending || !s.connected || s.revision == null) { action ->
                model.send(action.route, action.body, guarded = true, expectedRevision = s.revision)
            }
        }
        key(session.id) { SessionComposer(s, model, active) }
    }
}

@Composable private fun SessionInfoButton(id: String) {
    val clipboard = LocalClipboardManager.current
    var showingInfo by remember(id) { mutableStateOf(false) }
    Box {
        IconButton(onClick = { showingInfo = true }, modifier = Modifier.size(28.dp)) {
            Icon(painterResource(R.drawable.ic_info), "Session info", Modifier.size(16.dp), tint = Muted)
        }
        DropdownMenu(expanded = showingInfo, onDismissRequest = { showingInfo = false }) {
            DropdownMenuItem(
                text = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Session ID", color = Muted)
                        Text(id, fontFamily = FontFamily.Monospace, color = CrabColors.Cyan)
                    }
                },
                trailingIcon = { Icon(painterResource(R.drawable.ic_copy), "Copy session ID", Modifier.size(16.dp), tint = CrabColors.Cyan) },
                onClick = {
                    clipboard.setText(AnnotatedString(id))
                    showingInfo = false
                },
            )
        }
    }
}

@Composable internal fun PromptTransition(prompt: org.json.JSONObject?, disabled: Boolean, send: (PromptActions.Action) -> Unit) {
    val slide = with(androidx.compose.ui.platform.LocalDensity.current) { 8.dp.roundToPx() }
    var retained by remember { mutableStateOf(prompt) }
    val displayed = prompt ?: retained
    LaunchedEffect(prompt) {
        // The server consumes an answer before the desktop paints the next page.
        if (prompt == null) delay(300)
        retained = prompt
    }
    AnimatedContent(displayed, contentKey = { it?.let(PromptActions::pageId) },
        transitionSpec = {
            (fadeIn(tween(220)) + slideInVertically(tween(220)) { slide }) togetherWith
                (fadeOut(tween(160)) + slideOutVertically(tween(160)) { -slide })
        }, label = "Question page") { page ->
        if (page != null) PromptPanel(page, disabled || page !== prompt, send)
    }
}
@Composable internal fun TerminalPlaceholder(active: Boolean, loaded: Boolean, loadingSlowly: Boolean, reconnect: () -> Unit, modifier: Modifier = Modifier, disconnected: Boolean = false) {
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        when {
            loaded -> Text("No terminal output", color = Muted, fontSize = 13.sp)
            !active -> Text("Terminal unavailable for this ended session", color = Muted, fontSize = 13.sp)
            disconnected -> Text("Desktop disconnected. Terminal output will resume when it reconnects.", color = Muted, fontSize = 13.sp)
            else -> {
                CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                if (loadingSlowly) {
                    Text("Waiting for terminal output…", color = Muted, fontSize = 13.sp)
                    TextButton(reconnect) { Text("Reconnect") }
                }
            }
        }
    }
}
internal fun sessionPullRequests(s: AppState): List<PullRequest> {
    val session = s.selected ?: return emptyList()
    val live = s.details["prs"]
    return (if (live != null) live.array("prs").filterNot { it.optBoolean("dismissed") }.map(PullRequest::parse)
        else s.prs.filter { pr -> pr.sessions.any { it.id == session.id } })
        .distinctBy { it.key }
}
