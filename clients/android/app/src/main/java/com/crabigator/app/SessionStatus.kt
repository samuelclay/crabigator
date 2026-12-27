package com.crabigator.app

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay

/** The named xterm colors in src/terminal/escape.rs. */
internal object CrabColors {
    val Green = TerminalText.palette(83)
    val Yellow = TerminalText.palette(220)
    val Orange = TerminalText.palette(179)
    val DarkOrange = TerminalText.palette(208)
    val Red = TerminalText.palette(203)
    val Cyan = TerminalText.palette(45)
    val Recap = TerminalText.palette(69)
    // Keep this name hash and palette in sync with iOS, web and the terminal board.
    fun computer(name: String) = TerminalText.palette(computerPalette(name))
    fun computerPalette(name: String): Int {
        val normalized = name.trim().lowercase(java.util.Locale.ROOT).replace(' ', '-').removeSuffix(".local")
        val hash = normalized.toByteArray(Charsets.UTF_8).fold(2166136261u) { value, byte ->
            (value xor (byte.toUInt() and 255u)) * 16777619u
        }
        return intArrayOf(69, 208, 83, 141, 45, 220, 203, 115, 213, 179, 75, 147)[(hash % 12u).toInt()]
    }
    val Blue = TerminalText.palette(39)
    val Title = TerminalText.palette(75)
    val Purple = TerminalText.palette(141)
    val Pink = TerminalText.palette(213)
    val Gray = TerminalText.palette(245)
}

internal val Session.attentionColor: Color? get() = if (!active) null else when (state) {
    "question" -> TerminalText.palette(208)
    "permission" -> CrabColors.Yellow
    else -> null
}

@Composable internal fun SessionStatus(session: Session, showTaskLabel: Boolean = false) {
    if (session.waitingOnTasks) {
        Row(
            Modifier.clearAndSetSemantics { contentDescription = session.statusLabel },
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Canvas(Modifier.size(with(LocalDensity.current) { 14.sp.toDp() })) {
                val u = size.width / 16f
                val layers = Path().apply {
                    moveTo(u, 5 * u)
                    lineTo(8 * u, 1.5f * u)
                    lineTo(15 * u, 5 * u)
                    lineTo(8 * u, 8.5f * u)
                    close()
                    for (y in 8..11 step 3) {
                        moveTo(u, y * u)
                        lineTo(8 * u, (y + 3.5f) * u)
                        lineTo(15 * u, y * u)
                    }
                }
                drawPath(layers, CrabColors.Cyan, style = Stroke(width = 1.5f * u))
            }
            if (showTaskLabel) Text(session.statusLabel, color = CrabColors.Cyan, fontSize = 11.sp, maxLines = 1)
        }
        return
    }
    // Same frames and 100ms clock as src/ui/stats.rs; rows stay in sync.
    val frames = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"
    var frame by remember { mutableIntStateOf(0) }
    val thinking = session.active && session.state == "thinking"
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(thinking, lifecycle) {
        if (thinking) lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                val now = System.currentTimeMillis()
                frame = ((now / 100) % frames.length).toInt()
                delay(100 - now % 100)
            }
        }
    }
    if (thinking) {
        val width = with(LocalDensity.current) { 12.sp.toDp() }
        val height = with(LocalDensity.current) { 19.sp.toDp() }
        Canvas(Modifier.size(width, height).clearAndSetSemantics { contentDescription = "Working" }) {
            // Draw the braille cells on one fixed grid. Font fallback can give
            // different glyphs different bounds and make the row appear to jump.
            val bits = frames[frame].code - 0x2800
            for (column in 0..1) for (row in 0..2) {
                if (bits and (1 shl (column * 3 + row)) != 0) {
                    drawCircle(CrabColors.Green, radius = size.width * .105f,
                        center = Offset(size.width * (if (column == 0) .3f else .7f), size.height * (.25f + row * .25f)))
                }
            }
        }
        return
    }
    val (symbol, label, color) = if (!session.active) Triple("○", "Ended", CrabColors.Gray) else when (session.state) {
        "permission" -> Triple("!", "Permission needed", CrabColors.Yellow)
        "question" -> Triple("?", "Question", CrabColors.Orange)
        "complete" -> Triple("✓", "Complete", CrabColors.Purple)
        "interrupted" -> Triple("⊘", "Interrupted", CrabColors.Red)
        else -> Triple("○", "Ready", CrabColors.Gray)
    }
    val attention = session.attentionColor
    Text(symbol, color = if (attention != null) TerminalText.palette(16) else color, fontWeight = if (attention != null) FontWeight.Bold else FontWeight.Normal, fontFamily = FontFamily.Monospace, fontSize = 14.sp, lineHeight = 19.sp, textAlign = TextAlign.Center,
        modifier = Modifier.width(with(LocalDensity.current) { 12.sp.toDp() }).background(attention ?: Color.Transparent, RoundedCornerShape(3.dp)).clearAndSetSemantics { contentDescription = label })
}
