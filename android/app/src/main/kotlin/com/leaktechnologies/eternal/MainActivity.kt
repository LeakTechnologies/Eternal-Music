package com.leaktechnologies.eternal

import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.perf.PerfAudit
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice

class MainActivity : ComponentActivity() {
  companion object {
    const val ACTION_OPEN_PLAYER = "com.leaktechnologies.eternal.OPEN_PLAYER"
    const val EXTRA_OPEN_PLAYER = "eternal.open_player"
  }

  private var openPlayerRequest by mutableIntStateOf(0)

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    // An update installed from the TV can make Android's installer launch the
    // touch launcher activity. A television must never show the phone shell, so
    // forward any television launch to the focus-driven TV surface.
    val television =
      (resources.configuration.uiMode and Configuration.UI_MODE_TYPE_MASK) ==
        Configuration.UI_MODE_TYPE_TELEVISION ||
        packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
    if (television) {
      startActivity(Intent(this, TvMainActivity::class.java).putExtras(intent))
      finish()
      return
    }
    consumeOpenPlayerIntent(intent)
    PerfAudit.onIntent(this, intent)

    // The mobile surfaces are dark: use light system icons over transparent bars.
    if (Build.VERSION.SDK_INT >= 36 &&
      checkSelfPermission("android.permission.ACCESS_LOCAL_NETWORK") != PackageManager.PERMISSION_GRANTED
    ) {
      requestPermissions(arrayOf("android.permission.ACCESS_LOCAL_NETWORK"), 1)
    }
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    val initialHost = intent.getStringExtra("eternal.host").orEmpty()
    val initialCode = intent.getStringExtra("eternal.code").orEmpty()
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
          MainNavigation(
            initialHost = initialHost,
            initialCode = initialCode,
            fontChoice = fontChoice,
            themeChoice = themeChoice,
            openPlayerRequest = openPlayerRequest,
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
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    consumeOpenPlayerIntent(intent)
    PerfAudit.onIntent(this, intent)
  }

  private fun consumeOpenPlayerIntent(intent: Intent?) {
    if (intent?.getBooleanExtra(EXTRA_OPEN_PLAYER, false) == true) {
      openPlayerRequest += 1
      intent.removeExtra(EXTRA_OPEN_PLAYER)
    }
  }
}


