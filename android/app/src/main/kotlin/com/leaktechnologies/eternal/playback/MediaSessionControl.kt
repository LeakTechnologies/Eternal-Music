package com.leaktechnologies.eternal.playback

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.provider.Settings
import android.view.KeyEvent
import android.media.AudioManager

/**
 * Media focus is cooperative. When Android denies focus during a call, this
 * optional control lets Eternal pause the other active media session instead
 * of leaving two audible outputs. Notification access is granted explicitly by
 * the owner; Eternal only uses it for media transport control.
 */
internal object MediaSessionControl {
  private val listenerClass = MediaControlListenerService::class.java

  fun isEnabled(context: Context): Boolean {
    val listeners =
      Settings.Secure.getString(context.contentResolver, "enabled_notification_listeners").orEmpty()
    return listeners.split(':').any { flattened ->
      ComponentName.unflattenFromString(flattened)?.let {
        it.packageName == context.packageName && it.className == listenerClass.name
      } == true
    }
  }

  fun otherSessionPlaying(context: Context): Boolean {
    if (!isEnabled(context)) return false
    val manager = context.getSystemService(MediaSessionManager::class.java) ?: return false
    val component = ComponentName(context, listenerClass)
    return runCatching {
      manager.getActiveSessions(component).any {
        it.packageName != context.packageName &&
          it.playbackState?.state == PlaybackState.STATE_PLAYING
      }
    }.getOrDefault(false)
  }

  fun pauseOtherSessions(context: Context): Boolean {
    if (!isEnabled(context)) return false
    val manager = context.getSystemService(MediaSessionManager::class.java) ?: return false
    val component = ComponentName(context, listenerClass)
    return runCatching {
      manager.getActiveSessions(component).fold(false) { paused, controller ->
        if (controller.packageName == context.packageName) {
          paused
        } else {
          controller.transportControls.pause()
          true
        }
      }
    }.getOrDefault(false)
  }

  fun pauseWithMediaKey(context: Context): Boolean {
    val manager = context.getSystemService(AudioManager::class.java) ?: return false
    return runCatching {
      manager.dispatchMediaKeyEvent(
        KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_MEDIA_PAUSE),
      )
      manager.dispatchMediaKeyEvent(
        KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_MEDIA_PAUSE),
      )
      true
    }.getOrDefault(false)
  }

  fun openSettings(context: Context) {
    runCatching {
      context.startActivity(
        Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)
          .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
      )
    }
  }
}
