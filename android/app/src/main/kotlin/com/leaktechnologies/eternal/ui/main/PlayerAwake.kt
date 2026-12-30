package com.leaktechnologies.eternal.ui.main

import android.view.WindowManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.DialogWindowProvider
import androidx.lifecycle.compose.LifecycleResumeEffect

/**
 * Keep the phone awake only for the narrow case the owner asked for: the full
 * player is actually visible in landscape and audio is playing. Pause,
 * portrait, minimize/close and background all release the hold. This never
 * touches orientation or the keyguard, and the power button still locks.
 */
internal fun shouldKeepPlayerAwake(
  fullPlayerVisible: Boolean,
  landscape: Boolean,
  playing: Boolean,
  activityResumed: Boolean,
): Boolean = fullPlayerVisible && landscape && playing && activityResumed

/**
 * Apply [shouldKeepPlayerAwake] to the full-player dialog window.
 *
 * The flag is cleared in onDispose whenever the condition turns false. If the
 * window already had FLAG_KEEP_SCREEN_ON before this effect applied it, that
 * pre-existing flag is left alone.
 */
@Composable
internal fun KeepPlayerAwake(
  fullPlayerVisible: Boolean,
  landscape: Boolean,
  playing: Boolean,
) {
  var activityResumed by remember { mutableStateOf(false) }
  LifecycleResumeEffect(Unit) {
    activityResumed = true
    onPauseOrDispose { activityResumed = false }
  }
  val view = LocalView.current
  val window = (view.parent as? DialogWindowProvider)?.window
  val keepAwake = shouldKeepPlayerAwake(
    fullPlayerVisible = fullPlayerVisible,
    landscape = landscape,
    playing = playing,
    activityResumed = activityResumed,
  )
  DisposableEffect(window, keepAwake) {
    if (window == null || !keepAwake) return@DisposableEffect onDispose {}
    val ownsFlag =
      (window.attributes.flags and WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) == 0
    if (ownsFlag) {
      window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }
    onDispose {
      if (ownsFlag) {
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      }
    }
  }
}
