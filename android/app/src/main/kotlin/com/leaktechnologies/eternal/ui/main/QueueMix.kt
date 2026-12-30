package com.leaktechnologies.eternal.ui.main

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.playback.PlaybackUi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Whether the live queue is close enough to its end to request another local mix batch. */
internal fun shouldExtendMix(
  enabled: Boolean,
  repeatMode: Int,
  mediaItemCount: Int,
  currentIndex: Int,
  inFlight: Boolean,
  queueReady: Boolean = true,
): Boolean {
  if (!enabled || !queueReady || inFlight) return false
  if (repeatMode != Player.REPEAT_MODE_OFF) return false
  if (mediaItemCount <= 0 || currentIndex !in 0 until mediaItemCount) return false
  return mediaItemCount - currentIndex - 1 <= 2
}

/**
 * Shared phone/TV mix continuation. While the opt-in preference is on and
 * repeat is Off, it asks the host for local candidates near the queue end and
 * appends them without replacing the current item or saving a playlist.
 */
@Composable
internal fun MixContinuationEffect(
  controller: MediaController?,
  playback: PlaybackUi,
  state: ClientUiState.Connected,
  client: SyncClient,
  mixEnabled: Boolean,
  queueReady: Boolean = true,
  toMediaItem: (CatalogTrack) -> MediaItem,
  onNotice: (String) -> Unit,
) {
  val seen = remember(controller, mixEnabled) { mutableSetOf<String>() }
  var inFlight by remember(controller) { mutableStateOf(false) }
  val mediaId = playback.mediaId
  LaunchedEffect(mediaId) {
    if (mediaId != null) seen.add(mediaId)
  }
  LaunchedEffect(
    mediaId,
    playback.mediaItemCount,
    playback.currentIndex,
    playback.repeatMode,
    mixEnabled,
    queueReady,
    state.connection,
    state.host,
  ) {
    if (mediaId != null) seen.add(mediaId)
    if (!shouldExtendMix(
        enabled = mixEnabled,
        repeatMode = playback.repeatMode,
        mediaItemCount = playback.mediaItemCount,
        currentIndex = playback.currentIndex,
        inFlight = inFlight,
        queueReady = queueReady,
      )
    ) return@LaunchedEffect
    if (state.connection != HostConnection.Online || controller == null) return@LaunchedEffect
    inFlight = true
    try {
      val exclude = seen.toList()
      val ids = withContext(Dispatchers.IO) {
        runCatching {
          client.mixNext(
            state.host,
            state.token,
            seedTrackIds = listOfNotNull(mediaId),
            excludeTrackIds = exclude,
            count = 5,
          )
        }.getOrDefault(emptyList())
      }
      if (ids.isEmpty() || !mixEnabled) return@LaunchedEffect
      val byId = state.catalog.tracks.associateBy { it.id }
      val tracks = ids.mapNotNull { byId[it] }
      if (tracks.isNotEmpty()) {
        controller.addMediaItems(tracks.map(toMediaItem))
        seen.addAll(tracks.map { it.id })
        onNotice("Mix added ${tracks.size} songs to queue.")
      }
    } finally {
      inFlight = false
    }
  }
}
