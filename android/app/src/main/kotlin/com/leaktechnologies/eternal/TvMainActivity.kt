package com.leaktechnologies.eternal

import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.perf.PerfAudit
import com.leaktechnologies.eternal.playback.PlaybackService
import com.leaktechnologies.eternal.tv.TvRoot
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice

/**
 * The Android TV launcher surface. This is intentionally a separate activity:
 * the phone navigation, gestures and touch affordances stay out of the
 * ten-foot focus model.
 */
class TvMainActivity : ComponentActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    PerfAudit.onIntent(this, intent)
    PerfAudit.mark("activity-oncreate")
    // The TV ambient screensaver can take audio focus and leave a music
    // stream paused. The TV surface is a now-playing surface; keep it awake
    // while the app is visible so an idle timeout cannot stop playback.
    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

    if (Build.VERSION.SDK_INT >= 36 &&
      checkSelfPermission("android.permission.ACCESS_LOCAL_NETWORK") != PackageManager.PERMISSION_GRANTED
    ) {
      requestPermissions(arrayOf("android.permission.ACCESS_LOCAL_NETWORK"), 1)
    }
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    setContent {
      val store = remember { ConnectionStore(applicationContext) }
      var fontChoice by remember { mutableStateOf(FontChoice.from(store.fontChoice())) }
      var themeChoice by remember { mutableStateOf(ThemeChoice.from(store.themeChoice())) }
      LaunchedEffect(themeChoice.isDark) {
        if (themeChoice.isDark) {
          enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
          )
        } else {
          enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT),
          )
        }
      }
      EternalTheme(fontChoice = fontChoice, theme = themeChoice) {
        Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
          TvRoot(
            fontChoice = fontChoice,
            themeChoice = themeChoice,
            onFontChoiceChange = {
              store.setFontChoice(it.id)
              fontChoice = it
            },
            onThemeChoiceChange = {
              store.setThemeChoice(it.id)
              themeChoice = it
            },
          )
        }
      }
    }
    PerfAudit.mark("content-set")
  }

  override fun onNewIntent(intent: android.content.Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    PerfAudit.onIntent(this, intent)
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    // Switching TV inputs or opening another full-screen source can leave the
    // activity resumed but without window focus. Eternal must stop speaking
    // over whatever the user chose to watch. An Eternal-owned Dialog (for
    // example a context menu) also takes window focus from the main window;
    // that is an in-app overlay, so it must not pause playback.
    if (shouldPauseOnWindowFocusLoss(hasFocus, TvDialogWindowState.openCount())) {
      PlaybackService.pauseIfPlaying()
    }
  }
}

/**
 * Tracks Compose Dialog windows owned by the TV activity so main-window focus
 * loss caused by opening an in-app menu is not mistaken for leaving the app.
 */
internal object TvDialogWindowState {
  private var openCount = 0

  fun opened() {
    openCount++
  }

  fun closed() {
    openCount = (openCount - 1).coerceAtLeast(0)
  }

  fun openCount(): Int = openCount
}

internal fun shouldPauseOnWindowFocusLoss(hasFocus: Boolean, openDialogWindows: Int): Boolean =
  !hasFocus && openDialogWindows <= 0
