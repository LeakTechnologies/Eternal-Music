package com.leaktechnologies.eternal.playback

import android.service.notification.NotificationListenerService

/**
 * The only purpose of this listener is to grant Eternal access to the active
 * media sessions when the owner enables notification access. It does not read
 * or process notification content.
 */
class MediaControlListenerService : NotificationListenerService()
