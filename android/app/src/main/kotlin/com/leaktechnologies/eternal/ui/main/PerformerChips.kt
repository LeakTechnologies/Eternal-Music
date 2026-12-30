package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** One compact pill per credited artist/group, with semicolons normalized. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PerformerChipRow(
  names: List<String>,
  onOpenArtist: ((String) -> Unit)? = null,
  modifier: Modifier = Modifier,
) {
  val shown = names
    .map(::displayCreditText)
    .map(String::trim)
    .filter { it.isNotEmpty() }
    .distinctBy(::catalogName)
  if (shown.isEmpty()) return
  FlowRow(
    modifier = modifier.fillMaxWidth(),
    horizontalArrangement = Arrangement.spacedBy(8.dp),
    verticalArrangement = Arrangement.spacedBy(6.dp),
  ) {
    shown.forEach { name ->
      Surface(
        shape = RoundedCornerShape(50),
        color = MaterialTheme.colorScheme.primary.copy(alpha = 0.10f),
        contentColor = MaterialTheme.colorScheme.onSurface,
        border = BorderStroke(
          1.dp,
          MaterialTheme.colorScheme.primary.copy(alpha = 0.28f),
        ),
        modifier = if (onOpenArtist != null) {
          Modifier.clip(RoundedCornerShape(50)).clickable { onOpenArtist(name) }
        } else {
          Modifier
        },
      ) {
        Row(
          modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Box(
            Modifier
              .size(7.dp)
              .background(MaterialTheme.colorScheme.primary, CircleShape),
          )
          Spacer(Modifier.width(6.dp))
          Text(
            name,
            style = MaterialTheme.typography.labelLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
          )
        }
      }
    }
  }
}

/** Metadata row label aligned with `InfoRow`, with wrapping performer chips. */
@Composable
internal fun MetadataPerformerRow(
  label: String,
  names: List<String>,
  onOpenArtist: ((String) -> Unit)? = null,
) {
  if (names.isEmpty()) return
  Row(
    modifier = Modifier.fillMaxWidth().padding(vertical = 3.dp),
    verticalAlignment = Alignment.Top,
  ) {
    Text(
      label,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.labelMedium,
      modifier = Modifier.width(92.dp).padding(top = 6.dp),
    )
    PerformerChipRow(
      names = names,
      onOpenArtist = onOpenArtist,
      modifier = Modifier.weight(1f),
    )
  }
}
