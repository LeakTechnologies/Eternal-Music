package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.data.CatalogTrack

/** Compact album-level NEW / NEW RELEASE tags for album cards and headers. */
@Composable
internal fun AlbumFreshnessTags(
  tracks: List<CatalogTrack>,
  modifier: Modifier = Modifier,
) {
  val badges = remember(tracks) { albumFreshnessBadges(tracks) }
  if (badges.isEmpty()) return
  Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
    badges.forEach { badge ->
      Surface(
        shape = RoundedCornerShape(4.dp),
        color = MaterialTheme.colorScheme.primary.copy(alpha = 0.18f),
      ) {
        Text(
          badge,
          color = MaterialTheme.colorScheme.primary,
          style = MaterialTheme.typography.labelSmall,
          maxLines = 1,
          softWrap = false,
          modifier = Modifier.padding(horizontal = 5.dp, vertical = 1.dp),
        )
      }
    }
  }
}
