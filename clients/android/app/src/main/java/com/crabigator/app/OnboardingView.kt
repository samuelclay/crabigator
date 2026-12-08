package com.crabigator.app

import android.content.Intent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

private val OnboardingTile = Color(0xFF151B22)
private val OnboardingWell = Color(0xFF0B0F14)

/** Centered pre-pairing onboarding card (Option C) for Android phones and tablets. */
@Composable internal fun OnboardingView(s: AppState, model: SessionModel) {
    var demo by rememberSaveable { mutableStateOf(false) }
    var agentName by rememberSaveable { mutableStateOf(CliAgent.Claude.name) }
    val agent = remember(agentName) { CliAgent.entries.firstOrNull { it.name == agentName } ?: CliAgent.Claude }
    var code by rememberSaveable { mutableStateOf("") }
    var extractedHint by rememberSaveable { mutableStateOf(false) }
    var server by rememberSaveable { mutableStateOf(model.credentials.origin) }
    var serverOpen by rememberSaveable { mutableStateOf(false) }
    var copiedKey by remember { mutableStateOf("") }
    var requestFocusAfterDemo by remember { mutableStateOf(false) }
    val codeFocus = remember { FocusRequester() }
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    val uriHandler = LocalUriHandler.current

    LaunchedEffect(copiedKey) {
        if (copiedKey.isNotEmpty()) {
            delay(1500)
            copiedKey = ""
        }
    }
    LaunchedEffect(demo, requestFocusAfterDemo) {
        if (!demo && requestFocusAfterDemo) {
            requestFocusAfterDemo = false
            delay(100)
            runCatching { codeFocus.requestFocus() }
        }
    }

    if (demo) {
        DemoView(onPair = { requestFocusAfterDemo = true }) { demo = false }
        return
    }

    fun applyInput(raw: String) {
        val formatted = formatPairingInput(raw)
        code = formatted.text
        extractedHint = formatted.extractedFromUrl
    }

    fun copy(text: String, key: String) {
        clipboard.setText(AnnotatedString(text))
        copiedKey = key
    }

    fun shareSetup() {
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, agent.shareCommandsBlock)
        }
        runCatching { context.startActivity(Intent.createChooser(intent, "Share setup commands")) }
    }

    fun submit() {
        if (code.isBlank() || s.loading) return
        val target = server.trim().ifEmpty { model.credentials.origin }
        model.pair(code, target)
    }

    Box(
        Modifier
            .fillMaxSize()
            .background(Ink)
            .safeDrawingPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 22.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            modifier = Modifier.widthIn(max = 500.dp).fillMaxWidth(),
            color = OnboardingTile,
            shape = RoundedCornerShape(20.dp),
            border = BorderStroke(1.dp, Hairline),
        ) {
            Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Row(
                    Modifier.semantics(mergeDescendants = true) { heading() },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Image(painterResource(R.drawable.ic_crabigator), contentDescription = "Crabigator", modifier = Modifier.size(34.dp))
                    Image(painterResource(R.drawable.ic_wordmark), contentDescription = null, modifier = Modifier.height(17.dp).aspectRatio(220f / 23f))
                }

                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        "Take your CLI agents with you.",
                        color = PrimaryText,
                        fontSize = 21.sp,
                        lineHeight = 26.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        "Run your coding agent in your computer’s terminal. Follow live screens, track pull requests, and answer prompts here.",
                        color = SecondaryText,
                        fontSize = 13.5.sp,
                        lineHeight = 19.sp,
                    )
                }

                LivePreviewStrip(agent) { demo = true }

                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    AgentChipRow(agent) { agentName = it.name }
                    SetupStepRow(
                        number = 1,
                        title = "Install the CLI on your computer",
                        command = CliAgent.INSTALL_COMMAND,
                        copied = copiedKey == "install",
                        note = "Node 18+ · macOS, Linux, Windows",
                        onCopy = { copy(CliAgent.INSTALL_COMMAND, "install") },
                    )
                    SetupStepRow(
                        number = 2,
                        title = "Start ${agent.displayName} in a project",
                        command = agent.command,
                        copied = copiedKey == "run",
                        note = "Keys and scrollback stay unchanged.",
                        onCopy = { copy(agent.command, "run") },
                    )
                    SetupStepRow(
                        number = 3,
                        title = "Get a pairing code",
                        command = CliAgent.PAIR_COMMAND,
                        copied = copiedKey == "pair",
                        note = null,
                        onCopy = { copy(CliAgent.PAIR_COMMAND, "pair") },
                    )
                    TextButton(
                        onClick = ::shareSetup,
                        contentPadding = PaddingValues(horizontal = 4.dp, vertical = 2.dp),
                        modifier = Modifier.padding(start = 22.dp),
                    ) {
                        Text("↗ Share setup commands to computer", color = CrabColors.Cyan, fontSize = 12.5.sp)
                    }
                }

                HorizontalDivider(color = Hairline)

                Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
                    OutlinedTextField(
                        value = code,
                        onValueChange = ::applyInput,
                        label = { Text("Pairing code") },
                        placeholder = { Text("ABC-DEF-GHI") },
                        singleLine = true,
                        textStyle = LocalTextStyle.current.copy(fontFamily = FontFamily.Monospace),
                        keyboardOptions = KeyboardOptions(
                            capitalization = KeyboardCapitalization.Characters,
                            autoCorrectEnabled = false,
                            imeAction = ImeAction.Done,
                        ),
                        keyboardActions = KeyboardActions(onDone = { submit() }),
                        trailingIcon = {
                            TextButton(
                                onClick = {
                                    clipboard.getText()?.text?.takeIf { it.isNotBlank() }?.let(::applyInput)
                                },
                                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            ) {
                                Text("Paste", color = CrabColors.Cyan, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                            }
                        },
                        modifier = Modifier.fillMaxWidth().focusRequester(codeFocus),
                        shape = RoundedCornerShape(14.dp),
                    )
                    if (s.error != null) {
                        Text(s.error, color = MaterialTheme.colorScheme.error, fontSize = 12.sp)
                    } else if (extractedHint) {
                        Text("Extracted pairing code from pasted link.", color = Mint, fontSize = 12.sp)
                    } else {
                        Text(
                            "You can paste a pairing link, or get a code in Account → Pair another device.",
                            color = MutedText,
                            fontSize = 11.5.sp,
                            lineHeight = 16.sp,
                        )
                    }
                    Button(
                        onClick = ::submit,
                        enabled = code.isNotBlank() && !s.loading,
                        modifier = Modifier.fillMaxWidth().height(50.dp),
                        shape = RoundedCornerShape(14.dp),
                    ) {
                        Text(if (s.loading) "Connecting…" else "Pair", fontWeight = FontWeight.SemiBold)
                    }
                    if (serverOpen) {
                        OutlinedTextField(
                            value = server,
                            onValueChange = { server = it },
                            label = { Text("HTTPS server address") },
                            singleLine = true,
                            textStyle = LocalTextStyle.current.copy(fontFamily = FontFamily.Monospace, fontSize = 13.sp),
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(12.dp),
                        )
                    }
                }

                OutlinedButton(
                    onClick = { demo = true },
                    modifier = Modifier.fillMaxWidth().height(46.dp),
                    shape = RoundedCornerShape(12.dp),
                    border = BorderStroke(1.dp, Hairline),
                    colors = ButtonDefaults.outlinedButtonColors(containerColor = Panel, contentColor = PrimaryText),
                ) {
                    Text("Explore interactive demo", fontWeight = FontWeight.SemiBold)
                }

                Row(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TextButton(onClick = { uriHandler.openUri("https://drinkcrabigator.com/privacy") }) {
                        Text("Privacy policy", color = MutedText, fontSize = 12.sp)
                    }
                    Text("·", color = MutedText, fontSize = 12.sp)
                    TextButton(onClick = { serverOpen = !serverOpen }) {
                        Text(if (serverOpen) "Hide server" else "Server", color = MutedText, fontSize = 12.sp)
                    }
                    Text("·", color = MutedText, fontSize = 12.sp)
                    TextButton(onClick = { uriHandler.openUri("https://drinkcrabigator.com") }) {
                        Text("Website", color = MutedText, fontSize = 12.sp)
                    }
                }
            }
        }
    }
}

@Composable internal fun LivePreviewStrip(agent: CliAgent, onClick: () -> Unit) {
    val fg = remember(agent.previewFg) { Color(android.graphics.Color.parseColor(agent.previewFg)) }
    val bg = remember(agent.previewBg) { Color(android.graphics.Color.parseColor(agent.previewBg)) }
    val shape = RoundedCornerShape(12.dp)
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = "Sample live session preview for ${agent.displayName}. Tap to open interactive demo." },
        color = OnboardingWell,
        shape = shape,
        border = BorderStroke(1.dp, Peach.copy(alpha = .38f)),
    ) {
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
            Column(
                Modifier.weight(1f).padding(horizontal = 11.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(
                        Modifier.background(bg, RoundedCornerShape(4.dp)).padding(horizontal = 5.dp, vertical = 2.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(agent.previewGlyph, color = fg, fontSize = 10.sp, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    }
                    Text(
                        "Webhook delivery retries",
                        color = CrabColors.Title,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Box(
                        Modifier.background(Color(0xFFFF8700), RoundedCornerShape(3.dp)).size(16.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text("?", color = Ink, fontSize = 10.5.sp, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold)
                    }
                }
                Text(
                    "Asking whether failed webhooks retry with backoff",
                    color = CrabColors.Recap,
                    fontSize = 11.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("ClayBook", color = Color(0xFFFFD700), fontSize = 10.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
                    Text("·", color = MutedText, fontSize = 10.sp)
                    Text(agent.displayName, color = SecondaryText, fontSize = 10.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
                    Text("·", color = MutedText, fontSize = 10.sp)
                    Text("#418", color = CrabColors.Purple, fontSize = 10.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
                    Text("+148", color = Mint, fontSize = 10.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
                    Text("−32", color = CrabColors.Red, fontSize = 10.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
                }
            }
            Box(Modifier.width(80.dp).fillMaxHeight()) {
                Box(Modifier.width(.5.dp).fillMaxHeight().background(Hairline).align(Alignment.CenterStart))
                FlowScene(agent.previewFlow, Modifier.fillMaxSize())
                Text(
                    "Sample",
                    color = Mint,
                    fontSize = 8.5.sp,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(4.dp)
                        .background(OnboardingWell.copy(alpha = .82f), RoundedCornerShape(3.dp))
                        .padding(horizontal = 4.dp, vertical = 1.dp),
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable internal fun AgentChipRow(selected: CliAgent, onSelect: (CliAgent) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        CliAgent.entries.forEach { item ->
            val active = item == selected
            FilterChip(
                selected = active,
                onClick = { onSelect(item) },
                label = { Text(item.displayName, fontSize = 12.sp) },
                border = FilterChipDefaults.filterChipBorder(
                    enabled = true,
                    selected = active,
                    borderColor = Hairline,
                    selectedBorderColor = Peach.copy(alpha = .7f),
                ),
            )
        }
    }
}

@Composable private fun SetupStepRow(
    number: Int,
    title: String,
    command: String,
    copied: Boolean,
    note: String?,
    onCopy: () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Box(
                Modifier.size(18.dp).background(Peach.copy(alpha = .18f), CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Text("$number", color = Peach, fontSize = 10.5.sp, fontWeight = FontWeight.Bold)
            }
            Text(title, color = PrimaryText, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
        }
        Surface(
            color = OnboardingWell,
            shape = RoundedCornerShape(9.dp),
            border = BorderStroke(1.dp, Hairline.copy(alpha = .85f)),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Row(
                Modifier.padding(start = 11.dp, end = 6.dp, top = 4.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SelectionContainer(Modifier.weight(1f)) {
                    Text(command, color = Mint, fontFamily = FontFamily.Monospace, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Surface(
                    onClick = onCopy,
                    color = if (copied) Mint.copy(alpha = .12f) else Panel,
                    shape = RoundedCornerShape(6.dp),
                    border = BorderStroke(1.dp, if (copied) Mint.copy(alpha = .45f) else Hairline),
                ) {
                    Text(
                        if (copied) "Copied" else "Copy",
                        color = if (copied) Mint else SecondaryText,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(horizontal = 9.dp, vertical = 5.dp),
                    )
                }
            }
        }
        if (note != null) {
            Text(note, color = MutedText, fontSize = 11.sp, modifier = Modifier.padding(start = 26.dp))
        }
    }
}
