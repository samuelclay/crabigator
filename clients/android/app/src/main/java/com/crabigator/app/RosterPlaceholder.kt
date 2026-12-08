package com.crabigator.app

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.*
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay
import kotlin.math.cos

@Composable internal fun RosterPlaceholder(status: RosterStatus, retry: () -> Unit, pairing: @Composable () -> Unit) {
    Crossfade(status, animationSpec = tween(180), label = "Session loading") { current ->
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 92.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
            when (current) {
                RosterStatus.Loading -> {
                    val animation = rememberInfiniteTransition(label = "Loading sessions")
                    val phase by animation.animateFloat(0f, 1f, infiniteRepeatable(tween(1100, easing = LinearEasing)), label = "Loading dots")
                    Canvas(Modifier.size(56.dp, 24.dp).clearAndSetSemantics {
                        contentDescription = "Loading sessions"
                        progressBarRangeInfo = ProgressBarRangeInfo.Indeterminate
                    }) {
                        for (dot in 0..2) {
                            val pulse = ((cos((phase - dot * .18f) * Math.PI * 2) + 1) / 2).toFloat()
                            drawCircle(CrabColors.Cyan.copy(alpha = .25f + .75f * pulse), 3.dp.toPx(),
                                Offset(size.width * (.2f + dot * .3f), size.height / 2 - 3.dp.toPx() * pulse))
                        }
                    }
                }
                RosterStatus.Failed -> {
                    Text("Couldn’t load sessions", color = Muted, fontSize = 16.sp)
                    OutlinedButton(onClick = retry) { Text("Retry") }
                }
                RosterStatus.Ready -> {
                    Text("No sessions", color = Muted, fontSize = 14.sp)
                    pairing()
                }
            }
        }
    }
}

@Composable internal fun EmptyPairing(model: SessionModel) {
    val state by model.state.collectAsStateWithLifecycle()
    val clipboard = LocalClipboardManager.current
    val desktopName = remember(state.paired) { model.credentials.desktopName }
    var agentName by rememberSaveable { mutableStateOf(CliAgent.Claude.name) }
    val agent = remember(agentName) { CliAgent.entries.firstOrNull { it.name == agentName } ?: CliAgent.Claude }
    var copied by remember { mutableStateOf(false) }
    var demo by rememberSaveable { mutableStateOf(false) }
    var showPairAnother by rememberSaveable { mutableStateOf(false) }
    var code by rememberSaveable { mutableStateOf("") }
    var extractedHint by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(copied) {
        if (copied) { delay(1500); copied = false }
    }

    if (demo) {
        Dialog(onDismissRequest = { demo = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize(), color = Ink) { DemoView { demo = false } }
        }
    }

    Surface(
        modifier = Modifier.widthIn(max = 460.dp).fillMaxWidth(),
        color = Color(0xFF151B22),
        shape = RoundedCornerShape(16.dp),
        border = BorderStroke(1.dp, Hairline),
    ) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Surface(
                color = Mint.copy(alpha = .09f),
                shape = CircleShape,
                border = BorderStroke(1.dp, Mint.copy(alpha = .26f)),
            ) {
                Row(
                    Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Box(Modifier.size(7.dp).background(Mint, CircleShape))
                    Text(
                        if (desktopName.isEmpty()) "Connected" else "Connected to $desktopName",
                        color = Mint,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }

            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Start your first session", color = PrimaryText, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                Text(
                    "Run Crabigator inside any project folder. Your terminal, recap, pull requests, and Flow scene will appear here live.",
                    color = SecondaryText,
                    fontSize = 13.sp,
                    lineHeight = 18.sp,
                )
            }

            AgentChipRow(agent) { agentName = it.name }

            Surface(
                color = Color(0xFF0B0F14),
                shape = RoundedCornerShape(10.dp),
                border = BorderStroke(1.dp, Hairline),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    Modifier.padding(start = 12.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    SelectionContainer(Modifier.weight(1f)) {
                        Text(agent.command, fontFamily = FontFamily.Monospace, color = Mint, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    TextButton(onClick = { clipboard.setText(AnnotatedString(agent.command)); copied = true }) {
                        Text(if (copied) "Copied" else "Copy", color = if (copied) Mint else SecondaryText, fontSize = 12.sp)
                    }
                }
            }

            Surface(
                onClick = { demo = true },
                color = Panel,
                shape = RoundedCornerShape(10.dp),
                border = BorderStroke(1.dp, Hairline),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    Modifier.padding(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(Modifier.size(width = 68.dp, height = 38.dp).clip(RoundedCornerShape(6.dp))) {
                        FlowScene(agent.previewFlow, Modifier.fillMaxSize())
                    }
                    Column(Modifier.weight(1f)) {
                        Text("Explore interactive demo", color = PrimaryText, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                        Text("Try Topline, PR board, and prompts offline", color = MutedText, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }

            HorizontalDivider(color = Hairline)

            Row(
                Modifier.fillMaxWidth().clickable { showPairAnother = !showPairAnother }.padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Pair another computer", color = CrabColors.Cyan, fontSize = 13.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                Text(if (showPairAnother) "⌄" else "›", color = CrabColors.Cyan, fontSize = 14.sp)
            }
            if (showPairAnother) {
                Text("Run crabigator pair on the other computer and paste its code or link.", color = MutedText, fontSize = 12.sp)
                OutlinedTextField(
                    value = code,
                    onValueChange = {
                        val formatted = formatPairingInput(it)
                        code = formatted.text
                        extractedHint = formatted.extractedFromUrl
                    },
                    label = { Text("Pairing code") },
                    placeholder = { Text("ABC-DEF-GHI") },
                    singleLine = true,
                    textStyle = LocalTextStyle.current.copy(fontFamily = FontFamily.Monospace),
                    trailingIcon = {
                        TextButton(onClick = {
                            clipboard.getText()?.text?.takeIf { it.isNotBlank() }?.let { raw ->
                                val formatted = formatPairingInput(raw)
                                code = formatted.text
                                extractedHint = formatted.extractedFromUrl
                            }
                        }) { Text("Paste", color = CrabColors.Cyan, fontSize = 12.sp) }
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
                if (extractedHint) {
                    Text("Extracted pairing code from pasted link.", color = Mint, fontSize = 11.5.sp)
                }
                Button(
                    onClick = { model.pair(code, model.credentials.origin) },
                    enabled = code.isNotBlank() && !state.loading,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(if (state.loading) "Connecting…" else "Pair computer")
                }
            }
        }
    }
}
