package com.leaktechnologies.eternal.playback

import androidx.media3.session.MediaController

/**
 * Previous restarts the current item once playback has moved into it. Near the
 * beginning, or before playback has started, it moves to the previous item.
 */
internal fun MediaController?.previousOrRestart(thresholdMs: Long = 3_000L) {
  val controller = this ?: return
  if (controller.currentPosition > thresholdMs) {
    controller.seekTo(0L)
  } else {
    controller.seekToPreviousMediaItem()
  }
}
