package com.crabigator.app

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The board filters shared by the quick bar chips and the View panel. */
internal object BoardFilters {
    data class ProjectOption(val key: String, val label: String)
    /** Saved activity windows in hours; 0 means every age. */
    val hours = listOf(1, 3, 6, 9, 12, 24, 0)
    fun short(hours: Int) = if (hours == 0) "All" else "${hours}h"
    fun long(hours: Int) = if (hours == 0) "All ages" else if (hours == 1) "Last hour" else "Last $hours hours"
    /** Each window takes the colour of the board's time band that it reaches. */
    fun color(hours: Int) = TerminalText.palette(BoardAge.entries[BoardFilters.hours.indexOf(hours).coerceAtLeast(0)].palette)
    fun computers(sessions: List<Session>, selected: String) = (sessions.map { it.machineGroup } + selected).filter { it.isNotBlank() }.distinct().sorted()
    fun shortProjectName(key: String) = key.trim().substringAfterLast('/')
    fun normalizeProjects(keys: Iterable<String>): List<String> {
        val seen = linkedSetOf<String>()
        val out = mutableListOf<String>()
        for (raw in keys) {
            val clean = raw.trim()
            val lower = clean.lowercase()
            if (clean.isNotEmpty() && seen.add(lower)) out.add(clean)
        }
        return out
    }
    /** Two owner/repo keys must match both owner and repo; a bare name matches any key with the same short name. */
    fun projectKeyMatches(candidate: String, selectedKey: String): Boolean {
        val a = candidate.trim().lowercase()
        val b = selectedKey.trim().lowercase()
        if (a.isEmpty() || b.isEmpty()) return false
        if (a == b) return true
        if (('/' in a) != ('/' in b)) return shortProjectName(a) == shortProjectName(b)
        return false
    }
    /** Folds bare names into their unique owner/repo, then uses short names unless distinct repos collide. */
    fun projectOptions(keys: List<String>, selected: Set<String>, allKeys: List<String> = keys): List<ProjectOption> {
        val ownedByLower = linkedMapOf<String, String>()
        val ownedByShort = linkedMapOf<String, MutableList<String>>()
        for (raw in keys + allKeys + selected) {
            val clean = raw.trim()
            if ('/' !in clean) continue
            val lower = clean.lowercase()
            if (lower in ownedByLower) continue
            ownedByLower[lower] = clean
            ownedByShort.getOrPut(shortProjectName(clean).lowercase()) { mutableListOf() }.add(clean)
        }
        fun canonical(raw: String): String {
            val clean = raw.trim()
            if (clean.isEmpty()) return ""
            val lower = clean.lowercase()
            if ('/' in clean) return ownedByLower[lower] ?: clean
            val owners = ownedByShort[lower]
            return if (owners != null && owners.size == 1) owners[0] else clean
        }
        val unique = normalizeProjects((keys + selected).map(::canonical))
        val counts = unique.groupingBy { shortProjectName(it).lowercase() }.eachCount()
        return unique.map { key ->
            val short = shortProjectName(key)
            ProjectOption(key, if ((counts[short.lowercase()] ?: 0) > 1) key else short)
        }.sortedWith(compareBy<ProjectOption> { it.label.lowercase() }.thenBy { it.key.lowercase() })
    }
    /** Projects present under the active age, computer and ended filters (plus saved selections). */
    fun projects(sessions: List<Session>, prs: List<PullRequest>, prefs: UiPreferences, list: Boolean, now: Long): List<ProjectOption> {
        val allKeys = sessions.map { it.projectKey } + prs.map { it.projectKey }
        val bySession = prs.flatMap { pr -> pr.sessions.map { it.id to pr } }.groupBy({ it.first }, { it.second })
        val visibleKeys = mutableListOf<String>()
        for (session in sessions) {
            if (!prefs.showEnded && !session.active) continue
            if (prefs.boardComputer.isNotBlank() && prefs.boardComputer != session.machineGroup) continue
            val local = bySession[session.id].orEmpty().distinctBy { it.key }
            val working = session.active && session.state in listOf("thinking", "question", "permission")
            val activity = if (working) now else session.stats.promptAt.takeIf { it > 0 }
                ?: local.maxOfOrNull { maxOf(it.updatedAt, it.closedAt, it.lastMentionedAt) } ?: 0
            if (!prefs.includesActivity(activity, now)) continue
            val key = session.projectKey
            if (list) {
                visibleKeys.add(key)
            } else {
                val boardPrs = local.filter { it.visibleOnBoard(session.id) }
                if (key.isNotEmpty() && ('/' in key || boardPrs.isEmpty())) visibleKeys.add(key)
                boardPrs.forEach { visibleKeys.add(it.projectKey) }
            }
        }
        if (!list) {
            for (pr in prs) {
                if (!pr.isOpenForBoard) continue
                val matching = pr.sessions.filter { (prefs.showEnded || it.active) && (prefs.boardComputer.isBlank() || prefs.boardComputer == it.machineGroup) }
                if (pr.watched && pr.sessions.isEmpty()) {
                    if (prefs.includesActivity(maxOf(pr.updatedAt, pr.closedAt, pr.lastMentionedAt), now)) visibleKeys.add(pr.projectKey)
                } else if (matching.isNotEmpty() && (pr.primary || pr.watched)) {
                    val prompted = matching.maxOfOrNull {
                        if (it.active && it.state in listOf("thinking", "question", "permission")) now else it.stats.promptAt
                    } ?: 0
                    val activity = prompted.takeIf { it > 0 } ?: maxOf(pr.updatedAt, pr.closedAt, pr.lastMentionedAt)
                    if (prefs.includesActivity(activity, now)) visibleKeys.add(pr.projectKey)
                }
            }
        }
        return projectOptions(visibleKeys, prefs.boardProjects, allKeys)
    }
    fun projectLabel(selected: Set<String>, options: List<ProjectOption>): String {
        val list = normalizeProjects(selected)
        if (list.isEmpty()) return "All projects"
        val seen = linkedSetOf<String>()
        val labels = mutableListOf<String>()
        for (item in list) {
            val found = options.firstOrNull { projectKeyMatches(it.key, item) }
            val id = (found?.key ?: item).lowercase()
            if (seen.add(id)) labels.add(found?.label ?: shortProjectName(item))
        }
        if (labels.isEmpty()) return "All projects"
        return if (labels.size == 1) labels[0] else "${labels.size} projects"
    }
    /** Short repo or folder name for headings and rows; keeps owner/repo only when another visible project shares it. */
    fun projectDisplayLabel(key: String, options: List<ProjectOption> = emptyList()): String {
        val clean = key.trim()
        if (clean.isEmpty()) return ""
        val lower = clean.lowercase()
        options.firstOrNull { it.key.trim().lowercase() == lower }?.let { return it.label }
        if ('/' !in clean) return clean
        val short = shortProjectName(clean)
        val shortLower = short.lowercase()
        val collides = options.any { opt ->
            val optKey = opt.key.trim()
            optKey.lowercase() != lower && shortProjectName(optKey).lowercase() == shortLower
        }
        return if (collides) clean else short
    }
}

/** Sits under the board header. The chips scroll sideways when they do not fit; View stays at the trailing edge. */
@Composable internal fun BoardFilterBar(p: UiPreferences, projects: List<BoardFilters.ProjectOption>, computers: List<String>, update: ((UiPreferences) -> UiPreferences) -> Unit, viewOpen: Boolean, modifier: Modifier = Modifier, centerGap: Dp = 0.dp, view: (Rect) -> Unit) {
    var viewAnchor by remember { mutableStateOf(Rect.Zero) }
    Row(modifier.fillMaxWidth().padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilterMenuChip(BoardFilters.short(p.boardAgeHours), "Activity", BoardFilters.hours.map(BoardFilters::long), BoardFilters.hours.indexOf(p.boardAgeHours), dot = BoardFilters.color(p.boardAgeHours)) { n -> update { it.copy(boardAgeHours = BoardFilters.hours[n]) } }
            ProjectFilterMenuChip(p, projects, update)
            FilterMenuChip(p.boardComputer.ifBlank { "All computers" }, "Computer", listOf("All computers") + computers, computers.indexOf(p.boardComputer) + 1,
                color = if (p.boardComputer.isBlank()) PrimaryText else CrabColors.computer(p.boardComputer), optionColors = listOf(null) + computers.map(CrabColors::computer), dividerAfterFirst = computers.isNotEmpty(),
                topToggle = "Group by computer" to p.groupByComputer, onTopToggle = { update { it.toggleGroupByComputer() } }) { n -> update { it.copy(boardComputer = if (n == 0) "" else computers[n - 1]) } }
        }
        // A floating toolbar sits in the middle of this row on a full-width tablet board.
        if (centerGap > 0.dp) Spacer(Modifier.width(centerGap))
        Box(if (centerGap > 0.dp) Modifier.weight(1f) else Modifier, contentAlignment = Alignment.CenterEnd) {
            ViewButton(viewOpen, Modifier.onGloballyPositioned { viewAnchor = it.boundsInRoot() }) { view(viewAnchor) }
        }
    }
}

/** Multi-select chip for projects. Picking a project keeps the menu open so several can be checked. */
@Composable private fun ProjectFilterMenuChip(p: UiPreferences, projects: List<BoardFilters.ProjectOption>, update: ((UiPreferences) -> UiPreferences) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    val active = p.boardProjects.isNotEmpty()
    val label = BoardFilters.projectLabel(p.boardProjects, projects)
    Box {
        Row(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(22.dp)).background(Panel).border(1.dp, Hairline, RoundedCornerShape(22.dp))
            .clickable(onClickLabel = "Change Projects", role = Role.DropdownList) { expanded = true }.semantics { stateDescription = "Projects" }.padding(horizontal = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(label, color = if (active) CrabColors.Yellow else PrimaryText, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 180.dp))
            Icon(painterResource(R.drawable.ic_chevron_down), null, tint = MutedText, modifier = Modifier.size(12.dp))
        }
        DropdownMenu(expanded, { expanded = false }) {
            val grouped = p.grouping == "project"
            DropdownMenuItem(
                text = { Text("Group by project", color = PrimaryText, fontWeight = if (grouped) FontWeight.SemiBold else FontWeight.Normal) },
                trailingIcon = { if (grouped) Icon(painterResource(R.drawable.ic_check), null, tint = CrabColors.Cyan, modifier = Modifier.size(18.dp)) },
                modifier = Modifier.semantics { selected = grouped },
                onClick = { update { it.toggleGroupByProject() }; expanded = false },
            )
            HorizontalDivider(color = Hairline)
            DropdownMenuItem(
                text = { Text("All projects", color = PrimaryText, fontWeight = if (!active) FontWeight.SemiBold else FontWeight.Normal) },
                trailingIcon = { if (!active) Icon(painterResource(R.drawable.ic_check), null, tint = CrabColors.Cyan, modifier = Modifier.size(18.dp)) },
                modifier = Modifier.semantics { selected = !active },
                onClick = { update { it.clearProjects() }; expanded = false },
            )
            if (projects.isNotEmpty()) HorizontalDivider(color = Hairline)
            projects.forEach { project ->
                val checked = p.isProjectSelected(project.key)
                DropdownMenuItem(
                    leadingIcon = {
                        Box(Modifier.size(14.dp).background(if (checked) CrabColors.Cyan else Color.Transparent, RoundedCornerShape(4.dp))
                            .border(2.dp, if (checked) CrabColors.Cyan else Color(0xFF6B7684), RoundedCornerShape(4.dp)))
                    },
                    text = { Text(project.label, color = PrimaryText, fontWeight = if (checked) FontWeight.SemiBold else FontWeight.Normal) },
                    modifier = Modifier.semantics { selected = checked },
                    onClick = { update { it.toggleProject(project.key) } },
                )
            }
        }
    }
}

/** A chip that names the filter's value and opens its choices. */
@Composable private fun FilterMenuChip(label: String, filter: String, options: List<String>, selected: Int, dot: Color? = null, color: Color = PrimaryText, optionColors: List<Color?> = emptyList(), dividerAfterFirst: Boolean = false, topToggle: Pair<String, Boolean>? = null, onTopToggle: (() -> Unit)? = null, choose: (Int) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        Row(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(22.dp)).background(Panel).border(1.dp, Hairline, RoundedCornerShape(22.dp))
            .clickable(onClickLabel = "Change $filter", role = Role.DropdownList) { expanded = true }.semantics { stateDescription = filter }.padding(horizontal = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            if (dot != null) Box(Modifier.size(8.dp).background(dot, CircleShape))
            Text(label, color = color, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 180.dp))
            Icon(painterResource(R.drawable.ic_chevron_down), null, tint = MutedText, modifier = Modifier.size(12.dp))
        }
        DropdownMenu(expanded, { expanded = false }) {
            if (topToggle != null && onTopToggle != null) {
                DropdownMenuItem(
                    text = { Text(topToggle.first, color = PrimaryText, fontWeight = if (topToggle.second) FontWeight.SemiBold else FontWeight.Normal) },
                    trailingIcon = { if (topToggle.second) Icon(painterResource(R.drawable.ic_check), null, tint = CrabColors.Cyan, modifier = Modifier.size(18.dp)) },
                    modifier = Modifier.semantics { this.selected = topToggle.second },
                    onClick = { onTopToggle(); expanded = false },
                )
                HorizontalDivider(color = Hairline)
            }
            options.forEachIndexed { index, option ->
                DropdownMenuItem(text = { Text(option, color = optionColors.getOrNull(index) ?: PrimaryText, fontWeight = if (index == selected) FontWeight.SemiBold else FontWeight.Normal) },
                    trailingIcon = { if (index == selected) Icon(painterResource(R.drawable.ic_check), null, tint = CrabColors.Cyan, modifier = Modifier.size(18.dp)) },
                    modifier = Modifier.semantics { this.selected = index == selected },
                    onClick = { choose(index); expanded = false })
                if (dividerAfterFirst && index == 0) HorizontalDivider(color = Hairline)
            }
        }
    }
}

/** Opens the View panel for the screen it sits on. Filled with the accent while that panel is open. */
@Composable internal fun ViewButton(open: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Row(modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(22.dp)).background(if (open) CrabColors.Cyan else Panel)
        .then(if (open) Modifier else Modifier.border(1.dp, Hairline, RoundedCornerShape(22.dp)))
        .clickable(role = Role.Button, onClick = onClick).semantics { stateDescription = if (open) "Open" else "Closed" }.padding(horizontal = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        val content = if (open) Ink else PrimaryText
        Icon(painterResource(R.drawable.ic_view), null, tint = content, modifier = Modifier.size(14.dp))
        Text("View", color = content, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1)
    }
}
