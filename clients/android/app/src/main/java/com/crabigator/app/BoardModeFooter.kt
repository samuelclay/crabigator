package com.crabigator.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected as semSelected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable internal fun BoardModeFooter(
    list: Boolean,
    mode: (Boolean) -> Unit,
    expanded: Boolean?,
    modifier: Modifier = Modifier,
    conductor: Boolean = false,
    onConductor: () -> Unit = {},
    topline: Boolean = false,
    onTopline: () -> Unit = {},
    needsCount: Int = 0,
) {
    Surface(
        modifier.widthIn(max = 460.dp),
        color = Panel,
        shape = RoundedCornerShape(22.dp),
        shadowElevation = 12.dp,
        border = BorderStroke(1.dp, Muted.copy(alpha = .2f)),
    ) {
        Row(
            Modifier.padding(4.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val items = listOf(
                Triple("List", R.drawable.ic_list, 0),
                Triple("PRs", R.drawable.ic_board, 1),
                Triple("Topline", R.drawable.ic_topline, 2),
                Triple("Conductor", R.drawable.ic_terminal, 3),
            )
            val activeIndex = when {
                conductor -> 3
                topline -> 2
                list -> 0
                else -> 1
            }
            items.forEach { (label, iconRes, index) ->
                val isSelected = activeIndex == index
                val shape = RoundedCornerShape(18.dp)
                val onClick: () -> Unit = when (index) {
                    0 -> ({ mode(true) })
                    1 -> ({ mode(false) })
                    2 -> onTopline
                    else -> onConductor
                }
                Row(
                    Modifier
                        .clip(shape)
                        .background(if (isSelected) Peach.copy(alpha = .18f) else Color.Transparent)
                        .clickable(role = Role.Tab, onClick = onClick)
                        .semantics {
                            semSelected = isSelected
                            if (isSelected && index != 3 && expanded != null) {
                                stateDescription = if (expanded) "Full width; tap for sidebar" else "Sidebar; tap for full width"
                            }
                        }
                        .padding(horizontal = 8.dp, vertical = 9.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val tint = if (isSelected) Peach else Muted
                    Icon(painterResource(iconRes), null, tint = tint, modifier = Modifier.size(16.dp))
                    Text(
                        label,
                        color = tint,
                        fontSize = 11.sp,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        fontFamily = if (conductor) FontFamily.Monospace else null,
                    )
                    if (index == 2 && needsCount > 0) {
                        Text(
                            "$needsCount",
                            color = Peach,
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier
                                .background(Peach.copy(alpha = .22f), CircleShape)
                                .padding(horizontal = 5.dp, vertical = 1.dp),
                        )
                    }
                    if (isSelected && index != 3 && expanded != null) {
                        Icon(
                            painterResource(if (expanded) R.drawable.ic_collapse else R.drawable.ic_expand),
                            if (expanded) "Show sidebar" else "Show full width",
                            tint = tint,
                            modifier = Modifier.size(14.dp),
                        )
                    }
                }
            }
        }
    }
}
