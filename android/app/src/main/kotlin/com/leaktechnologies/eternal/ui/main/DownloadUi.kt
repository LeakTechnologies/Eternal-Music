package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CloudSync
import androidx.compose.material.icons.filled.Downloading
import androidx.compose.material.icons.filled.OfflinePin
import androidx.compose.material.icons.outlined.OfflinePin
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.data.CatalogTrack

internal val LocalAutoDownloadPlaylists = compositionLocalOf { emptySet<String>() }
internal val LocalSetAutoDownload = compositionLocalOf<(String, Boolean) -> Unit> { { _, _ -> } }
internal val LocalActiveDownloadTrack = compositionLocalOf<String?> { null }
internal val LocalPreviouslyDownloaded = compositionLocalOf { emptySet<String>() }

internal enum class CollectionDownloadState { None, Partial, Downloading, Downloaded, AutoDownload }

internal fun collectionDownloadState(
  trackIds: List<String>,
  localIds: Set<String>,
  activeDownloadId: String?,
  autoDownload: Boolean = false,
): CollectionDownloadState {
  if (trackIds.isEmpty()) return CollectionDownloadState.None
  if (autoDownload) return CollectionDownloadState.AutoDownload
  if (trackIds.all { it in localIds }) return CollectionDownloadState.Downloaded
  if (trackIds.any { it == activeDownloadId }) return CollectionDownloadState.Downloading
  if (trackIds.any { it in localIds }) return CollectionDownloadState.Partial
  return CollectionDownloadState.None
}

internal fun collectionDownloadDescription(
  state: CollectionDownloadState,
  allDownloaded: Boolean = false,
): String = when (state) {
  CollectionDownloadState.Downloaded -> "Downloaded on this device"
  CollectionDownloadState.Partial -> "Partially downloaded; tap to download the rest"
  CollectionDownloadState.Downloading -> "Downloading"
  CollectionDownloadState.AutoDownload ->
    if (allDownloaded) "Auto-download on; all tracks are on this phone"
    else "Auto-download on; missing tracks download automatically"
  CollectionDownloadState.None -> ""
}

/** Host reports cannot resolve phone-only imports, so omit their synthetic ids. */
internal fun reportableDownloadIds(remembered: Set<String>): List<String> =
  remembered.filterNot { it.startsWith("local:") }.sorted()

internal fun downloadedListText(
  onDevice: List<CatalogTrack>,
  previouslyDownloaded: List<CatalogTrack>,
): String = buildString {
  if (onDevice.isNotEmpty()) {
    appendLine("On this phone")
    onDevice.forEach { track ->
      append("- ")
      append(track.title)
      val artist = displayArtist(track)
      if (artist.isNotBlank()) append(" - ").append(artist)
      appendLine()
    }
  }
  if (previouslyDownloaded.isNotEmpty()) {
    if (isNotEmpty()) appendLine()
    appendLine("Previously downloaded - not on this phone")
    previouslyDownloaded.forEach { track ->
      append("- ")
      append(track.title)
      val artist = displayArtist(track)
      if (artist.isNotBlank()) append(" - ").append(artist)
      appendLine()
    }
  }
}.trimEnd()

/**
 * Coherent Material download indicators: the offline pin means complete, its
 * outlined form means partially downloaded, the downloading glyph means a
 * transfer is in flight, and cloud sync marks automatic downloads. The state
 * description carries the precise meaning for accessibility.
 */
@Composable
internal fun CollectionDownloadIcon(
  state: CollectionDownloadState,
  modifier: Modifier = Modifier,
  size: Dp = 18.dp,
  allDownloaded: Boolean = false,
) {
  DownloadStateIcon(
    state = state,
    modifier = modifier,
    size = size,
    allDownloaded = allDownloaded,
  )
}

@Composable
internal fun DownloadStateIcon(
  state: CollectionDownloadState,
  modifier: Modifier = Modifier,
  size: Dp = 18.dp,
  allDownloaded: Boolean = false,
  tint: Color = MaterialTheme.colorScheme.primary,
  description: String? = null,
) {
  if (state == CollectionDownloadState.None) return
  val resolvedDescription = description ?: collectionDownloadDescription(state, allDownloaded)
  val resolvedTint = when (state) {
    CollectionDownloadState.Partial -> tint.copy(alpha = 0.78f)
    else -> tint
  }
  val icon = when (state) {
    CollectionDownloadState.Downloaded -> Icons.Filled.OfflinePin
    CollectionDownloadState.Partial -> Icons.Outlined.OfflinePin
    CollectionDownloadState.Downloading -> Icons.Filled.Downloading
    CollectionDownloadState.AutoDownload ->
      if (allDownloaded) Icons.Filled.OfflinePin else Icons.Filled.CloudSync
    CollectionDownloadState.None -> return
  }
  Icon(
    imageVector = icon,
    contentDescription = resolvedDescription,
    tint = resolvedTint,
    modifier = modifier.size(size),
  )
}
