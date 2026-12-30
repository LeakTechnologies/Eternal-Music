package com.leaktechnologies.eternal

import android.app.Application
import android.content.ComponentName
import android.content.pm.PackageManager
import android.content.res.Configuration
import com.leaktechnologies.eternal.ui.main.ARTWORK_DISK_LIMIT_BYTES
import com.leaktechnologies.eternal.ui.main.trimArtworkDiskDirectory
import java.io.File

/**
 * The phone launcher alias and the TV leanback activity share one APK. The
 * launcher alias cannot use a configuration-qualified manifest resource
 * because the manifest is not re-resolved for UI mode changes, so disable the
 * phone alias at runtime on television devices instead.
 */
class EternalApplication : Application() {
  override fun onCreate() {
    super.onCreate()
    val isTelevision =
      resources.configuration.uiMode and Configuration.UI_MODE_TYPE_MASK ==
        Configuration.UI_MODE_TYPE_TELEVISION
    val state = if (isTelevision) {
      PackageManager.COMPONENT_ENABLED_STATE_DISABLED
    } else {
      PackageManager.COMPONENT_ENABLED_STATE_ENABLED
    }
    runCatching {
      packageManager.setComponentEnabledSetting(
        ComponentName(packageName, "$packageName.MobileLauncher"),
        state,
        PackageManager.DONT_KILL_APP,
      )
    }
    Thread {
      runCatching {
        trimArtworkDiskDirectory(
          File(noBackupFilesDir, "eternal-artwork-v4"),
          ARTWORK_DISK_LIMIT_BYTES,
        )
      }
    }.apply { isDaemon = true }.start()
  }
}
