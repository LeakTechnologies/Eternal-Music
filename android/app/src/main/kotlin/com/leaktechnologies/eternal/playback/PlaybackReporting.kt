package com.leaktechnologies.eternal.playback

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.rememberUpdatedState
import androidx.media3.session.MediaController
import com.leaktechnologies.eternal.data.CatalogTrack
import kotlinx.coroutines.delay

private const val RECENT_PLAY_MS = 5_000L
private const val OFFICIAL_PLAY_FRACTION = 0.8f
private const val PRESENCE_HEARTBEAT_MS = 10_000L

/**
 * Keep the two play signals separate: a deliberate start reaches Recently
 * Played after five seconds, while the shared play count moves only after 80%
 * of the track has been heard. Live presence is best-effort and never changes
 * the canonical completion signal.
 */
@Composable
internal fun ReportPlayback(
  controller: MediaController?,
  mediaId: String?,
  track: CatalogTrack?,
  onRecent: (CatalogTrack) -> Unit,
  onCompleted: (CatalogTrack, Long?) -> Unit,
  onPresenceStart: (CatalogTrack) -> Unit = {},
  onPresenceHeartbeat: (CatalogTrack, Boolean, Long, Long, Long?) -> Unit = { _, _, _, _, _ -> },
  onPresenceEnd: (CatalogTrack, String, Long, Long) -> Unit = { _, _, _, _ -> },
) {
  val recent = rememberUpdatedState(onRecent)
  val completed = rememberUpdatedState(onCompleted)
  val presenceStart = rememberUpdatedState(onPresenceStart)
  val presenceHeartbeat = rememberUpdatedState(onPresenceHeartbeat)
  val presenceEnd = rememberUpdatedState(onPresenceEnd)
  LaunchedEffect(controller, mediaId) {
    val player = controller ?: return@LaunchedEffect
    val itemId = mediaId ?: return@LaunchedEffect
    val current = track ?: return@LaunchedEffect
    var recentRecorded = false
    var completedRecorded = false
    var lastPosition = 0L
    var maxPosition = 0L
    var presenceStarted = false
    var lastPresenceAt = 0L
    var lastPresencePlaying = false
    var presencePosition = 0L
    var presenceMax = 0L
    try {
      while (player.currentMediaItem?.mediaId == itemId) {
        val position = player.currentPosition.coerceAtLeast(0L)
        val duration = player.duration
        val playing = player.isPlaying
        if (position > maxPosition) maxPosition = position
        // Repeat-one returns the position to the start without changing the
        // media id. Close the old live session and arm both signals again for
        // the next loop instead of recording only the first loop overnight.
        if (position + 2_000L < lastPosition) {
          if (presenceStarted) {
            presenceStarted = false
            presenceEnd.value(current, "stopped", presencePosition, presenceMax)
          }
          completedRecorded = false
          recentRecorded = false
        }
        if (!presenceStarted && playing) {
          presenceStarted = true
          presencePosition = position
          presenceMax = position
          lastPresenceAt = System.currentTimeMillis()
          lastPresencePlaying = true
          presenceStart.value(current)
          presenceHeartbeat.value(
            current,
            true,
            position,
            presenceMax,
            duration.takeIf { it > 0L },
          )
        } else if (presenceStarted) {
          presencePosition = position
          if (position > presenceMax) presenceMax = position
          val now = System.currentTimeMillis()
          if (playing != lastPresencePlaying || now - lastPresenceAt >= PRESENCE_HEARTBEAT_MS) {
            lastPresenceAt = now
            lastPresencePlaying = playing
            presenceHeartbeat.value(
              current,
              playing,
              position,
              presenceMax,
              duration.takeIf { it > 0L },
            )
          }
        }
        if (!recentRecorded && playing && position >= RECENT_PLAY_MS) {
          recentRecorded = true
          recent.value(current)
        }
        if (!completedRecorded && duration > 0 && position >= (duration * OFFICIAL_PLAY_FRACTION).toLong()) {
          completedRecorded = true
          val audible = when {
            maxPosition > 0L -> maxPosition
            position > 0L -> position
            else -> null
          }
          completed.value(current, audible)
        }
        lastPosition = position
        delay(500)
      }
    } finally {
      if (presenceStarted) {
        val reason = if (completedRecorded) "completed" else "stopped"
        presenceEnd.value(current, reason, presencePosition, presenceMax)
      }
    }
  }
}
