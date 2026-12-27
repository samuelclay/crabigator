package com.crabigator.app

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.Icon
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlinx.coroutines.delay

internal data class ModuleChange(val name: String, val kind: String, val additions: Int, val deletions: Int)
internal data class TitleTimelineEntry(val isTopline: Boolean, val text: String, val timestamp: Long)
internal class SessionModuleData(session: Session, details: Map<String, JSONObject>) {
    val history = details["recap_history"]?.array("history").orEmpty().filter { recapHeadline(it.text("headline")).isNotBlank() }
    private val latest = details["recap"]?.optJSONObject("latest")?.takeIf { recapHeadline(it.text("headline")).isNotBlank() } ?: history.lastOrNull()
    val recap = recapHeadline(latest?.text("headline", session.recap) ?: session.recap)
    val bullets = latest?.optJSONArray("bullets")?.let { a -> (0 until a.length()).map { a.getString(it) } }.orEmpty()
    val recapAt = latest?.let { it.optLong("generated_at") / 1000 } ?: session.recapAt
    private val git = details["git"]
    val gitLoaded = git?.has("files") == true && git.optBoolean("is_repo", true)
    val branch = git?.text("branch", session.branch) ?: session.branch
    val files = git?.array("files").orEmpty().map { ModuleChange(it.text("path"), it.text("status"), it.optInt("additions"), it.optInt("deletions")) }
    val changes = details["changes"]?.array("by_language").orEmpty().flatMap { it.array("changes") }.map { ModuleChange(it.text("name"), it.text("kind"), it.optInt("additions"), it.optInt("deletions")) }
    val commits = details["commit_history"]?.array("history")?.reversed() ?: git?.array("recent_commits").orEmpty()
    val titleTimeline: List<TitleTimelineEntry>
    val titleCount: Int
    val toplineCount: Int
    init {
        val titlesJson = details["title_history"]?.optJSONArray("history")
        val titleTimesJson = details["title_history"]?.optJSONArray("timestamps")
        val toplinesJson = details["topline_history"]?.array("history").orEmpty()
        val merged = mutableListOf<Pair<TitleTimelineEntry, Int>>()
        var titlesSeen = 0
        val titleTotal = titlesJson?.length() ?: 0
        for (i in 0 until titleTotal) {
            val text = titlesJson?.optString(i, "").orEmpty().trim()
            if (text.isBlank()) continue
            val ts = titleTimesJson?.optLong(i, 0L)?.coerceAtLeast(0L) ?: 0L
            merged.add(TitleTimelineEntry(isTopline = false, text = text, timestamp = ts) to i)
            titlesSeen++
        }
        var toplinesSeen = 0
        toplinesJson.forEachIndexed { idx, obj ->
            val text = obj.text("text").trim()
            if (text.isBlank()) return@forEachIndexed
            val ts = obj.optLong("updated_at", 0L).coerceAtLeast(0L)
            merged.add(TitleTimelineEntry(isTopline = true, text = text, timestamp = ts) to (titleTotal + idx))
            toplinesSeen++
        }
        merged.sortWith(compareByDescending<Pair<TitleTimelineEntry, Int>> { it.first.timestamp }.thenByDescending { it.second })
        titleTimeline = merged.map { it.first }
        titleCount = titlesSeen
        toplineCount = toplinesSeen
    }
    val stats = details["stats"] ?: JSONObject()
    /** The desktop's flow scene and dials ("flow" event); null until it sends one. */
    val flow = details["flow"]?.takeIf { it.optString("scene").isNotBlank() }
}

internal class ModuleSummary(data: SessionModuleData, prs: List<PullRequest>, prefs: UiPreferences) {
    val prLabel = if (prefs.visible("prs")) (prs.firstOrNull { it.primary } ?: prs.firstOrNull())?.let {
        "PR #${it.number}" + if (prs.size > 1) " +${prs.size - 1}" else ""
    } else null
    val fileCount = if (prefs.visible("git") && data.gitLoaded) data.files.size else null
    val additions = if (fileCount != null && fileCount > 0) data.files.sumOf { it.additions } else null
    val deletions = if (fileCount != null && fileCount > 0) data.files.sumOf { it.deletions } else null
    val isEmpty get() = prLabel == null && fileCount == null
}

@Composable internal fun SessionModules(session: Session, data: SessionModuleData, prefs: UiPreferences, prs: List<PullRequest>, modifier: Modifier = Modifier, revealScope: AnimatedVisibilityScope? = null) {
    var expanded by rememberSaveable(session.id) { mutableStateOf(emptyList<String>()) }
    fun toggle(key: String) { expanded = if (key in expanded) expanded - key else expanded + key }
    val uri = LocalUriHandler.current
    // The session's flow scene sits at the right of the modules, as in the terminal.
    val flow = data.flow.takeIf { prefs.visible("flow") }
    Column(modifier.fillMaxWidth().background(Panel)) {
      BoxWithConstraints(Modifier.weight(1f, fill = false)) {
        val flowWidth = minOf(220.dp, maxWidth * .20f)
        Column(Modifier.heightIn(min = if (flow != null) 44.dp else 0.dp).padding(end = if (flow != null) flowWidth else 0.dp).verticalScroll(rememberScrollState())) {
            if (prefs.visible("recap") && data.recap.isNotBlank()) {
                ModuleSection("Recap", data.recap, updatedAt = data.recapAt, color = CrabColors.Cyan, expanded = "recap" in expanded, toggle = { toggle("recap") }, modifier = revealScope.moduleEntrance(0)) {
                    Column(Modifier.padding(horizontal = 12.dp).padding(bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(data.recap, color = Color(0xFFE2E7ED), fontSize = 13.sp, lineHeight = 18.sp)
                        data.bullets.forEach { bullet ->
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { Text("·", color = CrabColors.Cyan); Text(bullet, color = Muted, fontSize = 12.sp, lineHeight = 17.sp) }
                        }
                        data.history.dropLast(1).reversed().forEach { previous ->
                            ModuleDivider()
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Top) {
                                Text(previous.text("headline"), color = Muted, fontSize = 12.sp, lineHeight = 17.sp, modifier = Modifier.weight(1f))
                                ModuleAge(previous.optLong("generated_at") / 1000)
                            }
                        }
                    }
                }
            }
            if (prefs.visible("prs") && prs.isNotEmpty()) {
                val open = prs.count { it.state == "OPEN" }; val merged = prs.count { it.state == "MERGED" }
                val summary = listOfNotNull(if (open > 0) "$open open" else null, if (merged > 0) "$merged merged" else null).joinToString(" · ")
                ModuleSection("Pull requests", listOf("${prs.size} PR${if (prs.size == 1) "" else "s"}", summary).filter { it.isNotBlank() }.joinToString(" · "), "", CrabColors.Purple, "prs" in expanded, { toggle("prs") }, modifier = revealScope.moduleEntrance(1), updatedAt = prs.maxOf { it.updatedAt }) {
                    Column(Modifier.padding(horizontal = 10.dp).padding(bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        prs.forEach { pr -> ModulePrRow(pr) { if (pr.url.startsWith("https://")) uri.openUri(pr.url) } }
                    }
                }
            }
            if (prefs.visible("git") && (data.branch.isNotBlank() || data.files.isNotEmpty())) {
                ModuleSection("Git", data.branch, if (data.files.isEmpty()) "Clean" else "${data.files.size} file${if (data.files.size == 1) "" else "s"}", CrabColors.Green, "git" in expanded, { toggle("git") }, modifier = revealScope.moduleEntrance(2)) {
                    if (data.files.isEmpty()) Text("Working tree clean", color = Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 12.dp).padding(bottom = 10.dp))
                    else ModuleChanges(data.files)
                }
            }
            if (prefs.visible("changes") && data.changes.isNotEmpty()) {
                ModuleSection("Changes", "${data.changes.size} symbol${if (data.changes.size == 1) "" else "s"}", color = CrabColors.Orange, expanded = "changes" in expanded, toggle = { toggle("changes") }, modifier = revealScope.moduleEntrance(3)) { ModuleChanges(data.changes) }
            }
            if (prefs.visible("commits") && data.commits.isNotEmpty()) {
                ModuleSection("Commits", data.commits.first().text("subject"), "${data.commits.size}", Muted, "commits" in expanded, { toggle("commits") }, modifier = revealScope.moduleEntrance(4), updatedAt = data.commits.maxOf { it.optLong("timestamp") }) {
                    Column(Modifier.padding(horizontal = 12.dp).padding(bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        data.commits.forEach { commit ->
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Text(commit.text("short_hash"), color = CrabColors.Orange, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
                                Text(commit.text("subject"), color = Muted, fontSize = 11.sp, lineHeight = 16.sp, fontFamily = FontFamily.Monospace, modifier = Modifier.weight(1f))
                                ModuleAge(commit.optLong("timestamp"))
                            }
                        }
                    }
                }
            }
            if (prefs.visible("titles") && (data.toplineCount > 0 || data.titleCount > 1)) {
                val newest = data.titleTimeline.firstOrNull()
                val suffix = when {
                    data.titleCount > 0 && data.toplineCount > 0 -> "${data.titleCount}t · ${data.toplineCount}tl"
                    data.titleCount > 0 -> "${data.titleCount}"
                    data.toplineCount > 0 -> "${data.toplineCount}"
                    else -> ""
                }
                ModuleSection("Titles", newest?.text.orEmpty(), suffix, CrabColors.Title, "titles" in expanded, { toggle("titles") }, modifier = revealScope.moduleEntrance(5), updatedAt = newest?.timestamp ?: 0L) {
                    Column(Modifier.padding(horizontal = 12.dp).padding(bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(7.dp)) {
                        if (data.titleCount > 0 && data.toplineCount > 0) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text("${data.titleCount} ${if (data.titleCount == 1) "title" else "titles"}", color = CrabColors.Title, fontSize = 10.sp, fontWeight = FontWeight.Medium)
                                Text("·", color = Muted, fontSize = 10.sp)
                                Text("${data.toplineCount} ${if (data.toplineCount == 1) "topline" else "toplines"}", color = CrabColors.Yellow, fontSize = 10.sp, fontWeight = FontWeight.Medium)
                            }
                        }
                        data.titleTimeline.take(40).forEach { item ->
                            val color = if (item.isTopline) CrabColors.Yellow else CrabColors.Title
                            Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.Top) {
                                Text(if (item.isTopline) "✦" else "·", color = color, fontSize = 12.sp)
                                Text(item.text, color = color, fontSize = 12.sp, lineHeight = 17.sp, modifier = Modifier.weight(1f))
                                ModuleAge(item.timestamp)
                            }
                        }
                    }
                }
            }
        }
        // Outside the scroll: the scene fills the drawer as it shows and never scrolls.
        if (flow != null) Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterEnd) {
            Row(Modifier.width(flowWidth).fillMaxHeight()) {
                Box(Modifier.width(.5.dp).fillMaxHeight().background(Color.White.copy(alpha = .07f)))
                FlowScene(flow, Modifier.weight(1f).fillMaxHeight())
            }
        }
      }
    }
}

@Composable private fun ModuleSection(title: String, summary: String, suffix: String = "", color: Color, expanded: Boolean, toggle: () -> Unit, modifier: Modifier = Modifier, updatedAt: Long = 0, content: @Composable () -> Unit) {
    val angle by animateFloatAsState(if (expanded) 90f else 0f, spring(dampingRatio = .8f), label = "Section chevron")
    Column(modifier) {
        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clickable(role = Role.Button, onClick = toggle).semantics { contentDescription = title; stateDescription = if (expanded) "Expanded" else "Collapsed" }.padding(horizontal = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_chevron_down), contentDescription = null, tint = color, modifier = Modifier.size(10.dp).rotate(angle - 90f))
            Text(title, color = color, fontSize = 11.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            Text(summary, color = Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (suffix.isNotBlank()) Text(suffix, color = Muted, fontSize = 10.sp, maxLines = 1)
            ModuleAge(updatedAt)
        }
        AnimatedVisibility(expanded, enter = expandVertically(spring(dampingRatio = .85f, stiffness = 500f)) + fadeIn(tween(150)), exit = shrinkVertically(tween(180)) + fadeOut(tween(120))) { content() }
        ModuleDivider()
    }
}
// Rise from the summary bar, nearest row first. Collapse is a shorter sweep.
@Composable private fun AnimatedVisibilityScope?.moduleEntrance(index: Int): Modifier {
    val offset = with(LocalDensity.current) { 18.dp.roundToPx() }
    return this?.run {
        val delay = (5 - index) * 35
        val lift = tween<IntOffset>(320, delay, CubicBezierEasing(.18f, 1.25f, .36f, 1f))
        Modifier.animateEnterExit(
            enter = fadeIn(tween(180, delay)) + slideInVertically(lift) { offset } +
                scaleIn(tween(320, delay, CubicBezierEasing(.18f, 1.25f, .36f, 1f)), initialScale = .96f, transformOrigin = TransformOrigin(.5f, 1f)),
            exit = fadeOut(tween(100, index * 16)) + slideOutVertically(tween(150, index * 16)) { offset } +
                scaleOut(tween(150, index * 16), targetScale = .96f, transformOrigin = TransformOrigin(.5f, 1f)))
    } ?: Modifier
}

@Composable private fun ModuleAge(timestamp: Long) {
    if (timestamp <= 0) return
    val now by produceState(System.currentTimeMillis() / 1000) {
        while (true) { value = System.currentTimeMillis() / 1000; delay(30_000) }
    }
    Text(sessionAge(timestamp, now), color = Muted, fontSize = 10.sp, maxLines = 1, softWrap = false)
}

@Composable private fun ModuleDivider() { Box(Modifier.fillMaxWidth().height(.5.dp).background(Color.White.copy(alpha = .07f))) }
@Composable private fun ModuleChanges(rows: List<ModuleChange>) {
    Column(Modifier.padding(horizontal = 12.dp).padding(bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        rows.forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Top) {
                Text(row.kind, color = if (row.kind == "D") CrabColors.Red else CrabColors.Orange, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
                Text(row.name, color = Muted, fontSize = 11.sp, lineHeight = 16.sp, fontFamily = FontFamily.Monospace, modifier = Modifier.weight(1f))
                ModuleDiff(row.additions, row.deletions)
            }
        }
    }
}
@Composable private fun ModuleDiff(additions: Int?, deletions: Int?) {
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        if (additions != null) Text("+$additions", color = CrabColors.Green, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
        if (deletions != null) Text("−$deletions", color = CrabColors.Red, fontSize = 10.sp, fontFamily = FontFamily.Monospace)
    }
}
@Composable private fun ModulePrRow(pr: PullRequest, open: () -> Unit) {
    val stateColor = when { pr.state == "MERGED" -> CrabColors.Purple; pr.state == "CLOSED" -> CrabColors.Red; pr.draft -> Muted; else -> CrabColors.Green }
    Box(Modifier.fillMaxWidth().background(Color.White.copy(alpha = .025f), RoundedCornerShape(5.dp)).border(.5.dp, Color.White.copy(alpha = .08f), RoundedCornerShape(5.dp)).clickable(enabled = pr.url.startsWith("https://"), role = Role.Button, onClick = open).semantics { contentDescription = "Open ${pr.repo}#${pr.number} on GitHub: ${pr.title}, ${pr.state.lowercase()}" }) {
        Box(Modifier.matchParentSize()) { Box(Modifier.width(2.dp).fillMaxHeight().background(CrabColors.Purple.copy(alpha = .6f))) }
        Column(Modifier.padding(horizontal = 10.dp, vertical = 9.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text((if (pr.primary) "★ " else "") + pr.repo.substringAfterLast('/') + " #${pr.number}", color = CrabColors.Purple, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text(if (pr.draft) "draft" else pr.state.lowercase(), color = stateColor, fontSize = 10.sp, lineHeight = 14.sp, modifier = Modifier.background(stateColor.copy(alpha = .08f), RoundedCornerShape(3.dp)).border(.5.dp, stateColor.copy(alpha = .5f), RoundedCornerShape(3.dp)).padding(horizontal = 5.dp, vertical = 2.dp))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Top) {
                Text(pr.title, color = Muted, fontSize = 12.sp, lineHeight = 17.sp, modifier = Modifier.weight(1f))
                ModuleAge(pr.updatedAt)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(if (pr.branch.isNotBlank()) "⑂ ${pr.branch}" else "", color = Muted, fontSize = 10.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                ModuleDiff(pr.additions, pr.deletions)
                if (pr.checks.isNotBlank()) Text(pr.checks, color = if (pr.checksFailed > 0) CrabColors.Red else if (pr.checksPending > 0) CrabColors.Yellow else CrabColors.Green, fontSize = 10.sp, maxLines = 1)
            }
        }
    }
}
@Composable internal fun SessionSummaryBar(session: Session, stats: JSONObject, prefs: UiPreferences, expanded: Boolean,
    data: SessionModuleData? = null, prs: List<PullRequest> = emptyList(), toggle: () -> Unit) {
    val summary = remember(data, prs, prefs) { data?.let { ModuleSummary(it, prs, prefs) } }
    val angle by animateFloatAsState(if (expanded) 0f else 180f, spring(dampingRatio = .75f, stiffness = 500f), label = "Modules chevron")
    Column(Modifier.fillMaxWidth().background(Panel)) {
        ModuleDivider()
        Row(Modifier.fillMaxWidth().height(44.dp).clickable(role = Role.Button, onClick = toggle)
            .semantics { contentDescription = "Session summary"; stateDescription = if (expanded) "Expanded" else "Collapsed" }, verticalAlignment = Alignment.CenterVertically) {
            val foreground = remember(session.color) { runCatching { Color(android.graphics.Color.parseColor(session.color)) }.getOrDefault(CrabColors.Title) }
            val background = remember(session.background) { runCatching { Color(android.graphics.Color.parseColor(session.background)) }.getOrDefault(Panel) }
            Box(Modifier.padding(start = 6.dp).width(38.dp).height(25.dp).background(background, RoundedCornerShape(5.dp)), contentAlignment = Alignment.Center) {
                Text(session.glyph, color = foreground, fontSize = 13.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
            }
            ModuleStats(session, stats, prefs, Modifier.weight(1f), summary)
            Box(Modifier.size(44.dp).background(CrabColors.Orange.copy(alpha = if (expanded) .08f else .03f)), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_chevron_down), contentDescription = null, tint = CrabColors.Orange, modifier = Modifier.size(16.dp).rotate(angle))
            }
        }
    }
}
@Composable private fun ModuleStats(session: Session, stats: JSONObject, prefs: UiPreferences, modifier: Modifier, summary: ModuleSummary?) {
    val now by produceState(System.currentTimeMillis() / 1000) {
        while (true) { value = System.currentTimeMillis() / 1000; delay(1000) }
    }
    val recent = listOf(
        "completions" to stats.optLong("completions_changed_at", session.stats.completionAt),
        "prompts" to stats.optLong("prompts_changed_at", session.stats.promptAt)
    ).filter { (key, timestamp) -> key in prefs.sessionStatItems && timestamp > 0 && sessionAge(timestamp, now).endsWith(" ago") }
        .maxByOrNull { it.second }?.first
    SubcomposeLayout(modifier.height(44.dp)) { constraints ->
        fun width(slot: String, agoKeys: Set<String>): Int = subcompose(slot) {
            ModuleStatsRow(session, stats, prefs, now, agoKeys, Modifier.clearAndSetSemantics {})
        }.single().measure(constraints.copy(minWidth = 0, maxWidth = Constraints.Infinity)).width
        val all = setOf("prompts", "completions")
        val newest = setOfNotNull(recent)
        val fullWidth = width("full", all)
        val preview = summary?.takeUnless { it.isEmpty }?.let {
            subcompose("module-preview") { ModulePreview(it) }.single()
                .measure(constraints.copy(minWidth = 0, maxWidth = Constraints.Infinity))
        }
        val gap = 12.dp.roundToPx()
        val showPreview = preview != null && fullWidth + gap + preview.width <= constraints.maxWidth
        val statsWidth = if (showPreview) constraints.maxWidth - gap - preview!!.width else constraints.maxWidth
        // Keep both labels, then the more recent one, before dropping both.
        val agoKeys = when {
            fullWidth <= statsWidth -> all
            width("recent", newest) <= statsWidth -> newest
            else -> emptySet()
        }
        val row = subcompose("visible") {
            ModuleStatsRow(session, stats, prefs, now, agoKeys, Modifier.horizontalScroll(rememberScrollState()))
        }.single().measure(constraints.copy(minWidth = 0, maxWidth = statsWidth))
        layout(constraints.maxWidth, constraints.maxHeight) {
            row.placeRelative(0, 0)
            if (showPreview) preview!!.placeRelative(constraints.maxWidth - preview.width, 0)
        }
    }
}
@Composable private fun ModulePreview(summary: ModuleSummary) {
    Row(Modifier.height(44.dp).padding(end = 8.dp).semantics(mergeDescendants = true) { contentDescription = "Module summary" },
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        summary.prLabel?.let { Text(it, color = CrabColors.Purple, fontSize = 11.sp, fontFamily = FontFamily.Monospace, maxLines = 1) }
        summary.fileCount?.let { count ->
            if (summary.prLabel != null) Text("·", color = Muted, fontSize = 11.sp)
            Text("$count file${if (count == 1) "" else "s"}", color = Muted, fontSize = 11.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
            if (summary.additions != null) {
                Text("·", color = Muted, fontSize = 11.sp)
                ModuleDiff(summary.additions, summary.deletions)
            }
        }
    }
}
/** The stats strip. It shows the session's saved set of stats; context only once the desktop has sent token counts. */
@Composable internal fun ModuleStatsRow(session: Session, stats: JSONObject, prefs: UiPreferences, now: Long, agoKeys: Set<String>, modifier: Modifier = Modifier) {
    val shown = prefs.sessionStatItems
    fun age(key: String, fallback: Long): String {
        val timestamp = stats.optLong(key, fallback)
        return if (timestamp > 0) sessionAge(timestamp, now) else "—"
    }
    Row(modifier.height(44.dp).padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        SessionStatus(session, showTaskLabel = true)
        if ("sessionTime" in shown) ModuleStat("◉", sessionDuration(if (stats.has("work_seconds")) stats.optLong("work_seconds") else session.stats.workSeconds), "Session time", CrabColors.Blue)
        if ("thinkingTime" in shown) ModuleStat("◐", sessionDuration(if (stats.has("thinking_seconds")) stats.optLong("thinking_seconds") else session.stats.thinkingSeconds), "Thinking time", CrabColors.Green)
        if ("prompts" in shown) ModuleStat("⟩", stats.opt("prompts")?.toString() ?: session.stats.prompts?.toString() ?: "—", "Prompts", CrabColors.Orange, age("prompts_changed_at", session.stats.promptAt), "prompts" !in agoKeys)
        if ("completions" in shown) ModuleStat("⋖", stats.opt("completions")?.toString() ?: session.stats.completions?.toString() ?: "—", "Completions", CrabColors.DarkOrange, age("completions_changed_at", session.stats.completionAt), "completions" !in agoKeys)
        if ("tools" in shown) ModuleStat("⚒", stats.opt("tools")?.toString() ?: session.stats.tools?.toString() ?: "—", "Tools", CrabColors.Orange)
        if ("compactions" in shown) ModuleStat("⊜", stats.opt("compressions")?.toString() ?: session.stats.compactions?.toString() ?: "—", "Compactions", CrabColors.Purple)
        if ("context" in shown) (ContextUsage.parse(stats) ?: session.stats.context)?.let { ModuleStat("◔", it.label, "Context", TerminalText.palette(it.palette)) }
    }
}
@Composable private fun ModuleStat(symbol: String, value: String, label: String, color: Color, age: String = "", compact: Boolean = false) {
    Row(Modifier.clearAndSetSemantics { contentDescription = "$label: $value" + if (age.isBlank()) "" else ", $age" }, horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(symbol, color = color, fontSize = 11.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
        Text(value, color = if (age.isBlank()) color else CrabColors.Title, fontSize = 11.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
        if (age.isNotBlank()) Text(if (compact) age.removeSuffix(" ago") else age, color = color, fontSize = 11.sp, fontFamily = FontFamily.Monospace, maxLines = 1)
    }
}
