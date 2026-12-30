package com.leaktechnologies.eternal.playback

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.delay

/** A snapshot of what the player UI needs; the controller itself is not state. */
data class PlaybackUi(
  val isPlaying: Boolean = false,
  val isBuffering: Boolean = false,
  val positionMs: Long = 0,
  val durationMs: Long = 0,
  val shuffle: Boolean = false,
  val repeatMode: Int = Player.REPEAT_MODE_OFF,
  val volume: Float = 1f,
  val mediaId: String? = null,
  val currentIndex: Int = -1,
  val mediaItemCount: Int = 0,
  val hasPrevious: Boolean = false,
  val hasNext: Boolean = false,
  val error: String? = null,
)

/**
 * Translate the session's full playback-order array into the Up Next list:
 * the current item first, then the items that will actually follow. Repeat-all
 * wraps the cycle; repeat-one has no next item; repeat-off stops at the end.
 */
internal fun upcomingQueueOrder(
  order: IntArray?,
  count: Int,
  currentIndex: Int,
  repeatMode: Int,
): List<Int> {
  if (count <= 0) return emptyList()
  val valid =
    order != null &&
      order.size == count &&
      order.toSet().size == count &&
      order.all { it in 0 until count }
  val base = if (valid) order!!.toList() else (0 until count).toList()
  if (repeatMode == Player.REPEAT_MODE_ONE) {
    return if (currentIndex in 0 until count) listOf(currentIndex) else emptyList()
  }
  if (currentIndex !in 0 until count) return base
  val position = base.indexOf(currentIndex)
  if (position < 0) return listOf(currentIndex) + base.filter { it != currentIndex }
  val upcoming = mutableListOf(currentIndex)
  upcoming.addAll(base.drop(position + 1))
  if (repeatMode == Player.REPEAT_MODE_ALL) {
    upcoming.addAll(base.take(position))
  }
  return upcoming
}

private fun snapshot(player: Player): PlaybackUi =
  PlaybackUi(
    isPlaying = player.isPlaying,
    isBuffering = player.playbackState == Player.STATE_BUFFERING,
    positionMs = player.currentPosition.coerceAtLeast(0),
    durationMs = player.duration.takeIf { it > 0 } ?: 0,
    shuffle = player.shuffleModeEnabled,
    repeatMode = player.repeatMode,
    volume = player.volume.coerceIn(0f, 1f),
    mediaId = player.currentMediaItem?.mediaId,
    currentIndex = player.currentMediaItemIndex,
    mediaItemCount = player.mediaItemCount,
    hasPrevious = player.hasPreviousMediaItem(),
    hasNext = player.hasNextMediaItem(),
    error = player.playerError?.let {
      if (player.currentMediaItem?.localConfiguration?.uri?.scheme in setOf("file", "content"))
        "Playback failed. The on-device file could not be read."
      else "Playback failed. Check the desktop connection, then retry the song."
    },
  )

@Composable
fun rememberPlaybackUiState(controller: MediaController?): State<PlaybackUi> {
  val state = remember(controller) {
    mutableStateOf(controller?.let(::snapshot) ?: PlaybackUi())
  }

  DisposableEffect(controller) {
    if (controller == null) return@DisposableEffect onDispose {}
    val listener =
      object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
          state.value = snapshot(player)
        }
      }
    controller.addListener(listener)
    onDispose { controller.removeListener(listener) }
  }

  // Poll only while audio is moving; a paused player does not need a wakeup
  // every half second, and idle recomposition blocks UI automation. TV callers
  // read this State only inside the now-playing/seek surfaces.
  LaunchedEffect(controller) {
    if (controller == null) return@LaunchedEffect
    while (true) {
      if (state.value.isPlaying) {
        state.value = snapshot(controller)
        delay(1000)
      } else {
        delay(1000)
      }
    }
  }

  return state
}

@Composable
fun rememberPlaybackUi(controller: MediaController?): PlaybackUi =
  rememberPlaybackUiState(controller).value
