package com.leaktechnologies.eternal.playback

import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import android.util.Log
import android.support.v4.media.session.MediaSessionCompat
import androidx.car.app.CarContext
import androidx.car.app.media.MediaPlaybackManager
import androidx.core.content.ContextCompat
import androidx.core.os.BundleCompat
import androidx.media3.common.MediaItem
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken

/** Owns the car-side controller and exposes the Media3 session token to the host. */
internal class CarPlayback(private val context: Context) {
  private val mainExecutor = ContextCompat.getMainExecutor(context)
  private val controller =
    MediaController.Builder(
      context,
      SessionToken(context, ComponentName(context, PlaybackService::class.java)),
    ).buildAsync()

  fun play(items: List<MediaItem>, startIndex: Int = 0) {
    if (items.isEmpty()) return
    controller.addListener(
      {
        val active = runCatching { controller.get() }.getOrNull() ?: return@addListener
        active.setMediaItems(items, startIndex.coerceIn(0, items.lastIndex), 0L)
        active.prepare()
        active.play()
      },
      mainExecutor,
    )
  }

  fun registerPlaybackToken(carContext: CarContext) {
    controller.addListener(
      {
        val active = runCatching { controller.get() }.getOrNull() ?: return@addListener
        val command = active.sendCustomCommand(PlaybackService.GET_PLATFORM_TOKEN, Bundle.EMPTY)
        command.addListener(
          {
            val result = runCatching { command.get() }.getOrNull()
              ?: return@addListener
            val token = BundleCompat.getParcelable(
              result.extras,
              PlaybackService.PLATFORM_TOKEN_KEY,
              android.media.session.MediaSession.Token::class.java,
            ) ?: return@addListener
            val manager =
              carContext.getCarService(CarContext.MEDIA_PLAYBACK_SERVICE) as? MediaPlaybackManager
                ?: return@addListener
            runCatching {
              manager.registerMediaPlaybackToken(MediaSessionCompat.Token.fromToken(token))
            }.onFailure {
              Log.w("EternalCar", "Could not register car playback token", it)
            }
          },
          mainExecutor,
        )
      },
      mainExecutor,
    )
  }

  fun close() {
    runCatching { MediaController.releaseFuture(controller) }
  }
}
