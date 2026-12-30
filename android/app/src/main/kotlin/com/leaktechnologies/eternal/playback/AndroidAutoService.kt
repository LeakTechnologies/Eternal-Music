package com.leaktechnologies.eternal.playback

import android.content.Intent
import android.content.pm.ApplicationInfo
import android.util.Log
import androidx.car.app.CarAppService
import androidx.car.app.Screen
import androidx.car.app.ScreenManager
import androidx.car.app.Session
import androidx.car.app.SessionInfo
import androidx.car.app.validation.HostValidator
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner

/**
 * Car App Library entry point for phone-projected Android Auto.
 *
 * The host still owns the chrome and the driving-safe template rules. Eternal
 * supplies a small grid-first library, short track lists and the existing
 * Media3 session; it does not draw a custom TV surface inside the projection.
 */
class AndroidAutoService : CarAppService() {
  override fun createHostValidator(): HostValidator =
    if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) {
      HostValidator.ALLOW_ALL_HOSTS_VALIDATOR
    } else {
      HostValidator.Builder(applicationContext)
        .addAllowedHosts(androidx.car.app.R.array.hosts_allowlist_sample)
        .build()
    }

  override fun onCreateSession(sessionInfo: SessionInfo): Session = EternalCarSession()
}

private class EternalCarSession : Session() {
  private var playback: CarPlayback? = null
  private var artwork: CarArtworkLoader? = null

  init {
    lifecycle.addObserver(
      object : DefaultLifecycleObserver {
        override fun onDestroy(owner: LifecycleOwner) {
          artwork?.close()
          artwork = null
          playback?.close()
          playback = null
        }
      }
    )
  }

  override fun onCreateScreen(intent: Intent): Screen {
    Log.i("EternalCar", "Car App Library screen created: ${intent.action}")
    val library = CarMediaLibrary(carContext)
    val activePlayback = playback ?: CarPlayback(carContext).also {
      playback = it
      it.registerPlaybackToken(carContext)
    }
    val activeArtwork = artwork ?: CarArtworkLoader(library).also { artwork = it }
    return CarLibraryScreen(carContext, library, activePlayback, activeArtwork)
  }

  override fun onNewIntent(intent: Intent) {
    if (intent.action == SHOW_MEDIA_PLAYBACK) {
      carContext.getCarService(ScreenManager::class.java).push(CarPlaybackScreen(carContext))
    }
  }

  private companion object {
    const val SHOW_MEDIA_PLAYBACK = "androidx.car.app.media.action.SHOW_MEDIA_PLAYBACK"
  }
}
