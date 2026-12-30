package com.leaktechnologies.eternal.playback

import android.app.PendingIntent
import android.content.Context
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaNotification
import androidx.media3.session.MediaSession
import com.google.common.collect.ImmutableList

/**
 * Keeps the phone media panel and notification tappable while the MediaSession
 * session activity remains unset for Android Auto. System UI's media controls
 * read the notification content intent for opening the app.
 */
@androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)
internal class PhoneMediaNotificationProvider(
  context: Context,
  private val openApp: PendingIntent,
) : MediaNotification.Provider {
  private val delegate = DefaultMediaNotificationProvider(context)

  override fun createNotification(
    session: MediaSession,
    mediaButtonPreferences: ImmutableList<CommandButton>,
    actionFactory: MediaNotification.ActionFactory,
    callback: MediaNotification.Provider.Callback,
  ): MediaNotification {
    val result = delegate.createNotification(
      session,
      mediaButtonPreferences,
      actionFactory,
      callback,
    )
    result.notification.contentIntent = openApp
    return result
  }

  override fun handleCustomCommand(
    session: MediaSession,
    command: String,
    extras: android.os.Bundle,
  ): Boolean = delegate.handleCustomCommand(session, command, extras)
}
