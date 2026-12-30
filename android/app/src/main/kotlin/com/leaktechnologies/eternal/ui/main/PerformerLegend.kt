package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.data.LyricsDocument
import com.leaktechnologies.eternal.data.LyricsPerformer
import com.leaktechnologies.eternal.data.activeGroupIds
import com.leaktechnologies.eternal.data.orderedPerformerGroups
import com.leaktechnologies.eternal.ui.theme.PerformerColor
import com.leaktechnologies.eternal.ui.theme.PerformerPalette

@Composable
internal fun rememberPerformerColors(
  document: LyricsDocument,
): Map<String, PerformerColor> {
  val darkTheme = MaterialTheme.colorScheme.background.luminance() < 0.5f
  return androidx.compose.runtime.remember(document.performers, darkTheme) {
    PerformerPalette.assign(
      ids = document.performers.map { it.id },
      names = document.performers.associate { it.id to it.name },
      darkTheme = darkTheme,
    )
  }
}

/**
 * Compact act-grouped legend. The active member chips follow the current line
 * or word; colour is always paired with the performer's name/initials.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PerformerLegend(
  document: LyricsDocument,
  colors: Map<String, PerformerColor>,
  activePerformerIds: Collection<String>,
  modifier: Modifier = Modifier,
) {
  val groups = document.orderedPerformerGroups(activePerformerIds)
  val active = activePerformerIds.toSet()
  val activeGroups = document.activeGroupIds(activePerformerIds)
  if (groups.isEmpty()) return
  val showGroupCredits = groups.count { it.id.isNotBlank() } > 1

  val groupLevelMembers = groups
    .filter { it.id.isNotBlank() && it.id in active }
    .flatMap { group -> group.performers.map { it.id } }
    .toSet()
  val allMembers = groups.flatMap { it.performers }
  val members = allMembers.filter {
    it.id in active || it.id in groupLevelMembers
  } + allMembers.filterNot {
    it.id in active || it.id in groupLevelMembers
  }

  Column(
    modifier = modifier.fillMaxWidth().padding(top = 8.dp, bottom = 2.dp),
    verticalArrangement = Arrangement.spacedBy(2.dp),
  ) {
    if (showGroupCredits) {
      FlowRow(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
      ) {
        groups.forEach { group ->
          val groupActive = group.id in activeGroups ||
            group.performers.any { it.id in active }
          GroupCreditPill(group.name, groupActive)
        }
      }
    }
    FlowRow(
      modifier = Modifier.fillMaxWidth().padding(top = if (showGroupCredits) 4.dp else 0.dp),
      horizontalArrangement = Arrangement.spacedBy(6.dp),
      verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
      members.forEach { performer ->
        val isActive = performer.id in active || performer.id in groupLevelMembers
        val performerColor = colors[performer.id]
        PerformerChip(
          performer = performer,
          color = performerColor?.let { if (isActive) it.activeColor else it.color }
            ?: MaterialTheme.colorScheme.primary,
          initials = performerColor?.initials ?: performer.name.take(2).uppercase(),
          active = isActive,
        )
      }
    }
  }
}

@Composable
private fun GroupCreditPill(
  name: String,
  active: Boolean,
) {
  Surface(
    color = if (active) MaterialTheme.colorScheme.primary.copy(alpha = 0.18f)
    else Color.Transparent,
    contentColor = if (active) MaterialTheme.colorScheme.onSurface
    else MaterialTheme.colorScheme.onSurfaceVariant,
    shape = RoundedCornerShape(50),
    border = if (active) BorderStroke(
      1.dp,
      MaterialTheme.colorScheme.primary.copy(alpha = 0.85f),
    ) else null,
  ) {
    Row(
      modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Box(Modifier.size(7.dp).background(MaterialTheme.colorScheme.primary, CircleShape))
      Spacer(Modifier.width(5.dp))
      Text(
        text = name,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
        maxLines = 1,
      )
    }
  }
}

@Composable
private fun PerformerChip(
  performer: LyricsPerformer,
  color: Color,
  initials: String,
  active: Boolean,
) {
  Surface(
    color = if (active) color.copy(alpha = 0.18f) else Color.Transparent,
    contentColor = if (active) MaterialTheme.colorScheme.onSurface
    else MaterialTheme.colorScheme.onSurfaceVariant,
    shape = RoundedCornerShape(50),
    border = if (active) BorderStroke(1.dp, color.copy(alpha = 0.85f)) else null,
  ) {
    Row(
      modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Box(Modifier.size(8.dp).background(color, CircleShape))
      Spacer(Modifier.width(5.dp))
      Text(
        text = performer.name.ifBlank { initials },
        style = MaterialTheme.typography.labelMedium,
        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
      )
    }
  }
}
