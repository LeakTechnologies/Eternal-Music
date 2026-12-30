package com.leaktechnologies.eternal.playback

import android.app.PendingIntent
import android.content.Intent
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.AudioPlaybackConfiguration
import android.annotation.SuppressLint
import android.os.Binder
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.widget.Toast
import android.util.Log
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DataSourceBitmapLoader
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.ShuffleOrder
import androidx.media3.session.CacheBitmapLoader
import androidx.media3.session.CommandButton
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionError
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.leaktechnologies.eternal.MainActivity
import com.leaktechnologies.eternal.data.ConnectionStore

/**
 * MediaItem.toBundle drops LocalConfiguration, so an item reconstructed from
 * the Play Next custom command has no URI. Rebuilding it with the separately
 * carried URI restores the local configuration ExoPlayer's media source
 * factory requires while preserving the queue metadata.
 */
internal fun playablePlayNextItem(item: MediaItem, uri: String): MediaItem =
  MediaItem.Builder()
    .setMediaId(item.mediaId)
    .setUri(uri)
    .setMediaMetadata(item.mediaMetadata)
    .build()

/**
 * Insert a newly appended media item (index [oldCount]) into the shuffle order
 * immediately after the current item. A malformed order is rebuilt so the
 * service never hands an invalid permutation to DefaultShuffleOrder.
 */
internal fun shuffleOrderAfterPlayNext(
  order: List<Int>,
  currentIndex: Int,
  oldCount: Int,
): List<Int> {
  val safeOrder =
    if (order.size != oldCount ||
      order.toSet().size != oldCount ||
      order.any { it !in 0 until oldCount }
    ) {
      (0 until oldCount).toList()
    } else {
      order
    }
  val insertAt =
    safeOrder.indexOf(currentIndex).let { if (it >= 0) it + 1 else safeOrder.size }
  return safeOrder.toMutableList().apply {
    add(insertAt.coerceIn(0, size), oldCount)
  }
}

internal const val PLAYBACK_QUEUE_ORDER_KEY = "eternal.playback.queue-order"

/**
 * The order the player will traverse the queue in. PlaybackService publishes
 * this through session extras so MediaController clients can render Up Next in
 * the real shuffle order instead of raw media-item indices.
 */
internal fun currentQueueOrder(
  shuffleEnabled: Boolean,
  count: Int,
  shuffleOrder: IntArray?,
): IntArray {
  if (count <= 0) return IntArray(0)
  if (!shuffleEnabled) return IntArray(count) { it }
  val valid =
    shuffleOrder != null &&
      shuffleOrder.size == count &&
      shuffleOrder.toSet().size == count &&
      shuffleOrder.all { it in 0 until count }
  return if (valid) shuffleOrder!!.copyOf() else IntArray(count) { it }
}

internal fun isAllowedMediaController(
  callerPackage: String,
  appPackage: String,
  isTrusted: Boolean,
  legacyBrowserAuthorized: Boolean,
  carPackages: Set<String>,
): Boolean {
  if (callerPackage == appPackage ||
    callerPackage == "$appPackage.test" ||
    isTrusted ||
    callerPackage in carPackages
  ) {
    return true
  }
  // Legacy MediaBrowser clients present a synthetic package name with uid -1.
  // The binder itself is gated by caller UID in onBind; remember that one
  // authorized legacy browser rather than trusting the synthetic name.
  if (callerPackage == "android.media.session.MediaController") {
    return legacyBrowserAuthorized
  }
  return false
}

/**
 * The one owner of playback. Keeping the player here lets the OS media session,
 * notification and lock-screen controls outlive the Compose screens, and lets
 * ExoPlayer request audio focus so another player pauses instead of mixing.
 */
@androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)
class PlaybackService : MediaLibraryService() {
  private var session: MediaLibraryService.MediaLibrarySession? = null
  private var player: ExoPlayer? = null
  private val carLibrary by lazy { CarMediaLibrary(this) }
  private var audioAttributes: AudioAttributes? = null
  private var callOverride = false
  private var callGraceUntil = 0L
  /** The playback order we installed for the current shuffle session. */
  private var shuffleIndices: IntArray? = null
  /** Suppress timeline callbacks while Play Next installs its own order. */
  private var insertingPlayNext = false
  private var focusAttempt = 0L
  private var callFocusRequest: AudioFocusRequest? = null
  private var playbackWatchRegistered = false
  private var legacyBrowserAuthorized = false
  private val audioManager by lazy { getSystemService(AudioManager::class.java) }
  private val handler = Handler(Looper.getMainLooper())
  private val playbackWatch =
    object : AudioManager.AudioPlaybackCallback() {
      override fun onPlaybackConfigChanged(configs: MutableList<AudioPlaybackConfiguration>) {
        if (!callOverride) return
        if (SystemClock.elapsedRealtime() < callGraceUntil) return
        handlePlaybackConfigs(configs)
      }
    }
  private val callFocusListener =
    AudioManager.OnAudioFocusChangeListener { change ->
      logCallFocus("change=$change")
      when (change) {
        AudioManager.AUDIOFOCUS_LOSS,
        AudioManager.AUDIOFOCUS_LOSS_TRANSIENT,
        AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
          // Music must not continue quietly underneath another player. Pausing
          // here keeps a single media output; the other app remains audible in
          // the call's shared audio.
          player?.pause()
          endCallOverride()
        }
        AudioManager.AUDIOFOCUS_GAIN -> Unit
      }
    }
  private val callMonitor =
    object : Runnable {
      override fun run() {
        if (!callOverride) return
        if (SystemClock.elapsedRealtime() < callGraceUntil) {
          handler.postDelayed(this, 1_000)
          return
        }
        if (!isCallActive()) {
          player?.pause()
          endCallOverride()
          return
        }
        val configs =
          runCatching { audioManager?.activePlaybackConfigurations.orEmpty() }
            .getOrDefault(emptyList())
        handlePlaybackConfigs(configs)
        if (callOverride) handler.postDelayed(this, 1_000)
      }
    }

  @androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)
  override fun onCreate() {
    super.onCreate()
    instance = this
    val store = ConnectionStore(this)

    // Each stream open resolves against the current route order. A failed route
    // closes that response; ExoPlayer retries at the current position and the
    // data source tries the next pinned route.
    val sources: DataSource.Factory =
      DefaultDataSource.Factory(this, RouteAwareDataSourceFactory(store))

    val mediaAudioAttributes =
      AudioAttributes.Builder()
        .setUsage(C.USAGE_MEDIA)
        .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
        .build()
    val player =
      ExoPlayer.Builder(this)
        .setMediaSourceFactory(DefaultMediaSourceFactory(sources))
        .setAudioAttributes(mediaAudioAttributes, true)
        .setHandleAudioBecomingNoisy(true)
        .build()
    this.player = player
    audioAttributes = mediaAudioAttributes

    val openApp =
      PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java)
          .setAction(MainActivity.ACTION_OPEN_PLAYER)
          .putExtra(MainActivity.EXTRA_OPEN_PLAYER, true)
          .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
      )
    // The phone media panel and notification launch the app through the
    // notification content intent. The MediaSession session activity stays
    // unset so Android Auto opens its own browse surface instead of refusing
    // the phone activity while driving.
    setMediaNotificationProvider(
      PhoneMediaNotificationProvider(this, openApp),
    )

    fun mediaButtons(): List<CommandButton> {
      val repeatIcon = when (player.repeatMode) {
        Player.REPEAT_MODE_ONE -> CommandButton.ICON_REPEAT_ONE
        Player.REPEAT_MODE_ALL -> CommandButton.ICON_REPEAT_ALL
        else -> CommandButton.ICON_REPEAT_OFF
      }
      return listOf(
        CommandButton.Builder(
          if (player.shuffleModeEnabled) CommandButton.ICON_SHUFFLE_ON else CommandButton.ICON_SHUFFLE_OFF,
        )
          .setSessionCommand(SHUFFLE_COMMAND)
          .setDisplayName(if (player.shuffleModeEnabled) "Shuffle on" else "Shuffle off")
          .setEnabled(true)
          .setSlots(CommandButton.SLOT_BACK_SECONDARY)
          .build(),
        CommandButton.Builder(repeatIcon)
          .setSessionCommand(REPEAT_COMMAND)
          .setDisplayName(
            when (player.repeatMode) {
              Player.REPEAT_MODE_ONE -> "Repeat one"
              Player.REPEAT_MODE_ALL -> "Repeat all"
              else -> "Repeat off"
            },
          )
          .setEnabled(true)
          .setSlots(CommandButton.SLOT_FORWARD_SECONDARY)
          .build(),
      )
    }

    val callback =
      object : MediaLibraryService.MediaLibrarySession.Callback {
        override fun onConnect(
          session: MediaSession,
          controller: MediaSession.ControllerInfo,
        ): MediaSession.ConnectionResult {
          val commands = MediaSession.ConnectionResult.DEFAULT_SESSION_AND_LIBRARY_COMMANDS
            .buildUpon()
            .add(SHUFFLE_COMMAND)
            .add(REPEAT_COMMAND)
            .add(PLAY_NEXT_COMMAND)
            .add(PLAY_DURING_CALL)
            .add(GET_PLATFORM_TOKEN)
            .build()
          return MediaSession.ConnectionResult.accept(
            commands,
            MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS,
          )
        }

        override fun onGetLibraryRoot(
          session: MediaLibraryService.MediaLibrarySession,
          controller: MediaSession.ControllerInfo,
          params: MediaLibraryService.LibraryParams?,
        ): ListenableFuture<LibraryResult<MediaItem>> =
          if (!isAllowedCarController(controller)) {
            Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED))
          } else {
            Futures.immediateFuture(LibraryResult.ofItem(carLibrary.rootItem(), params))
          }

        override fun onGetItem(
          session: MediaLibraryService.MediaLibrarySession,
          controller: MediaSession.ControllerInfo,
          mediaId: String,
        ): ListenableFuture<LibraryResult<MediaItem>> =
          if (!isAllowedCarController(controller)) {
            Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED))
          } else {
            carLibrary.item(mediaId)?.let { item ->
              Futures.immediateFuture(LibraryResult.ofItem(item, null))
            } ?: Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_BAD_VALUE))
          }

        override fun onGetChildren(
          session: MediaLibraryService.MediaLibrarySession,
          controller: MediaSession.ControllerInfo,
          parentId: String,
          page: Int,
          pageSize: Int,
          params: MediaLibraryService.LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
          if (!isAllowedCarController(controller)) {
            return Futures.immediateFuture(
              LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED)
            )
          }
          val pageItems = paginate(carLibrary.children(parentId), page, pageSize)
          return Futures.immediateFuture(
            LibraryResult.ofItemList(ImmutableList.copyOf(pageItems), params)
          )
        }

        override fun onSearch(
          session: MediaLibraryService.MediaLibrarySession,
          controller: MediaSession.ControllerInfo,
          query: String,
          params: MediaLibraryService.LibraryParams?,
        ): ListenableFuture<LibraryResult<Void>> =
          if (!isAllowedCarController(controller)) {
            Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED))
          } else {
            Futures.immediateFuture(LibraryResult.ofVoid(params))
          }

        override fun onGetSearchResult(
          session: MediaLibraryService.MediaLibrarySession,
          controller: MediaSession.ControllerInfo,
          query: String,
          page: Int,
          pageSize: Int,
          params: MediaLibraryService.LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
          if (!isAllowedCarController(controller)) {
            return Futures.immediateFuture(
              LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED)
            )
          }
          val result = paginate(carLibrary.search(query), page, pageSize)
          return Futures.immediateFuture(
            LibraryResult.ofItemList(ImmutableList.copyOf(result), params)
          )
        }

        override fun onAddMediaItems(
          session: MediaSession,
          controller: MediaSession.ControllerInfo,
          mediaItems: List<MediaItem>,
        ): ListenableFuture<List<MediaItem>> =
          Futures.immediateFuture(carLibrary.playableItems(mediaItems))

        override fun onSetMediaItems(
          session: MediaSession,
          controller: MediaSession.ControllerInfo,
          mediaItems: List<MediaItem>,
          startIndex: Int,
          startPositionMs: Long,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
          val resolved = carLibrary.playableItems(mediaItems)
          if (resolved.isEmpty()) {
            return Futures.immediateFuture(
              MediaSession.MediaItemsWithStartPosition(mediaItems, startIndex, startPositionMs)
            )
          }
          val start = if (mediaItems.size == 1 && resolved.size != 1) {
            0
          } else {
            startIndex.coerceIn(0, resolved.lastIndex)
          }
          return Futures.immediateFuture(
            MediaSession.MediaItemsWithStartPosition(resolved, start, startPositionMs)
          )
        }

        override fun onCustomCommand(
          session: MediaSession,
          controller: MediaSession.ControllerInfo,
          customCommand: SessionCommand,
          args: Bundle,
        ): ListenableFuture<SessionResult> {
          if (!isAllowedCarController(controller)) {
            return Futures.immediateFuture(SessionResult(SessionError.ERROR_PERMISSION_DENIED))
          }
          val currentPlayer = session.player
          when (customCommand.customAction) {
            SHUFFLE_COMMAND.customAction -> {
              currentPlayer.shuffleModeEnabled = !currentPlayer.shuffleModeEnabled
            }
            REPEAT_COMMAND.customAction -> {
              currentPlayer.repeatMode = when (currentPlayer.repeatMode) {
                Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
                Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
                else -> Player.REPEAT_MODE_OFF
              }
            }
            PLAY_NEXT_COMMAND.customAction -> {
              val item = args.getBundle(PLAY_NEXT_ITEM_KEY)?.let(MediaItem::fromBundle)
              val uri = args.getString(PLAY_NEXT_URI_KEY)
              val exo = player
              if (item == null || uri.isNullOrBlank() || exo == null) {
                return Futures.immediateFuture(SessionResult(SessionError.ERROR_BAD_VALUE))
              }
              val playable = playablePlayNextItem(item, uri)
              if (!insertPlayNext(exo, playable)) {
                return Futures.immediateFuture(SessionResult(SessionError.ERROR_UNKNOWN))
              }
            }
            PLAY_DURING_CALL.customAction -> playDuringCall()
            GET_PLATFORM_TOKEN.customAction -> {
              return Futures.immediateFuture(
                SessionResult(
                  SessionResult.RESULT_SUCCESS,
                  Bundle().apply { putParcelable(PLATFORM_TOKEN_KEY, session.platformToken) },
                )
              )
            }
          }
          return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }
      }

    val newSession =
      MediaLibraryService.MediaLibrarySession.Builder(this, player, callback)
        // Keep sessionActivity unset: Android Auto uses it when the media tile
        // is tapped, and a non-car activity is refused with "not available
        // while driving". The phone notification/media panel gets the open-app
        // intent from PhoneMediaNotificationProvider instead.
        .setCustomLayout(mediaButtons())
        .setMediaButtonPreferences(mediaButtons())
        // System media artwork uses the same authenticated source as playback.
        // Credentials stay in headers; no token is embedded in a public media URI.
        .setBitmapLoader(CacheBitmapLoader(DataSourceBitmapLoader(
          DataSourceBitmapLoader.DEFAULT_EXECUTOR_SERVICE.get(), sources, null, 512,
        )))
        .build()
    session = newSession
    publishQueueOrder(newSession)
    player.addListener(
      object : Player.Listener {
        override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) {
          if (shuffleModeEnabled) ensureShuffleOrder(player) else shuffleIndices = null
          newSession.setCustomLayout(mediaButtons())
          newSession.setMediaButtonPreferences(mediaButtons())
          publishQueueOrder(newSession)
        }

        override fun onTimelineChanged(timeline: androidx.media3.common.Timeline, reason: Int) {
          if (!insertingPlayNext) syncShuffleOrder(player)
          publishQueueOrder(newSession)
        }

        override fun onRepeatModeChanged(repeatMode: Int) {
          newSession.setCustomLayout(mediaButtons())
          newSession.setMediaButtonPreferences(mediaButtons())
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
          if (!playWhenReady && callOverride) endCallOverride()
        }
      },
    )
  }

  private fun isCallActive(): Boolean {
    val audio = getSystemService(AudioManager::class.java) ?: return false
    return audio.mode == AudioManager.MODE_IN_CALL ||
      audio.mode == AudioManager.MODE_IN_COMMUNICATION
  }

  /**
   * Explicit in-call playback. Automatic focus requests are suppressed for the
   * duration of the call, then restored, so ordinary interruption behavior is
   * unchanged outside this user-requested override.
   */
  private fun playDuringCall() {
    val current = player ?: return
    if (!isCallActive()) {
      current.play()
      return
    }
    val attributes = audioAttributes ?: return
    if (!callOverride) {
      callOverride = true
      // Give the newly requested focus a moment to make the previous player
      // pause before treating its still-active configuration as a conflict.
      callGraceUntil = SystemClock.elapsedRealtime() + 1_500
      // Playback configurations count players, not apps. This is a conservative
      // conflict guard, not proof of another application's identity or audibility.
      val otherMediaActive = runCatching {
        activeMediaCount(audioManager?.activePlaybackConfigurations.orEmpty()) >
          if (current.isPlaying) 1 else 0
      }.getOrDefault(true)
      current.setAudioAttributes(attributes, false)
      val result = requestCallFocus()
      val decision = callFocusDecision(result, otherMediaActive)
      logCallFocus("result=$result decision=$decision otherMedia=$otherMediaActive")
      when (decision) {
        CallFocusDecision.DELAYED -> {
          failCallPlayback(
            "Android delayed audio focus. Playback stayed paused; try Play again when ready.",
          )
          return
        }
        CallFocusDecision.CONFLICT -> {
          if (!pauseOtherMedia()) {
            failCallPlayback(
              "Enable Eternal's media control in Settings, or pause the other player, then try again.",
            )
            return
          }
          // Focus is unavailable during the call, but the other player has now
          // been paused. Start Eternal without waiting for a focus grant.
          startPlaybackWatch()
          handler.postDelayed(
            {
              if (!callOverride) return@postDelayed
              current.play()
              handler.removeCallbacks(callMonitor)
              handler.postDelayed(callMonitor, 1_000)
            },
            300,
          )
          return
        }
        CallFocusDecision.GRANTED, CallFocusDecision.CALL_ONLY -> Unit
      }
    }
    startPlaybackWatch()
    current.play()
    handler.removeCallbacks(callMonitor)
    handler.postDelayed(callMonitor, 1_000)
  }

  private fun pauseOtherMedia(): Boolean {
    if (MediaSessionControl.pauseOtherSessions(this)) {
      logCallFocus("pausedOtherMediaSession")
      return true
    }
    val dispatched = MediaSessionControl.pauseWithMediaKey(this)
    logCallFocus("pauseMediaKey=$dispatched")
    return dispatched
  }

  private fun failCallPlayback(message: String) {
    player?.pause()
    endCallOverride()
    Toast.makeText(this, message, Toast.LENGTH_LONG).show()
  }

  private fun activeMediaCount(configs: List<AudioPlaybackConfiguration>): Int =
    configs.count {
      it.audioAttributes.usage == android.media.AudioAttributes.USAGE_MEDIA
    }

  private fun handlePlaybackConfigs(configs: List<AudioPlaybackConfiguration>) {
    val conflict =
      if (MediaSessionControl.isEnabled(this)) {
        MediaSessionControl.otherSessionPlaying(this)
      } else {
        callMediaConflict(
          activeMediaCount(configs),
          SystemClock.elapsedRealtime(),
          callGraceUntil,
        )
      }
    if (conflict) {
      logCallFocus("watcher=overlap mediaCount=${activeMediaCount(configs)}")
      player?.pause()
      endCallOverride()
    }
  }

  private fun startPlaybackWatch() {
    if (playbackWatchRegistered) return
    val manager = audioManager ?: return
    playbackWatchRegistered = true
    runCatching {
      manager.registerAudioPlaybackCallback(playbackWatch, handler)
    }.onFailure {
      playbackWatchRegistered = false
    }
  }

  private fun stopPlaybackWatch() {
    if (!playbackWatchRegistered) return
    playbackWatchRegistered = false
    runCatching { audioManager?.unregisterAudioPlaybackCallback(playbackWatch) }
  }

  private fun requestCallFocus(): Int {
    val manager = audioManager ?: return AudioManager.AUDIOFOCUS_REQUEST_FAILED
    val attempt = ++focusAttempt
    val request =
      AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_EXCLUSIVE)
        .setAudioAttributes(
          android.media.AudioAttributes.Builder()
            .setUsage(android.media.AudioAttributes.USAGE_MEDIA)
            .setContentType(android.media.AudioAttributes.CONTENT_TYPE_MUSIC)
            .build(),
        )
        .setOnAudioFocusChangeListener({ change ->
          // Queued callbacks from an abandoned request must not pause a later song.
          if (callOverride && attempt == focusAttempt) {
            callFocusListener.onAudioFocusChange(change)
          }
        }, handler)
        .build()
    callFocusRequest = request
    // Delayed gain is deliberately not enabled: no hidden playback may start
    // later when a call ends. Unexpected delayed results are cancelled by caller.
    return runCatching { manager.requestAudioFocus(request) }
      .getOrElse {
        logCallFocus("requestException=${it.javaClass.simpleName}")
        AudioManager.AUDIOFOCUS_REQUEST_FAILED
      }
  }

  private fun logCallFocus(event: String) {
    val current = player
    Log.i("EternalFocus", "attempt=$focusAttempt $event mode=${audioManager?.mode} " +
      "override=$callOverride ready=${current?.playWhenReady} " +
      "state=${current?.playbackState} suppression=${current?.playbackSuppressionReason}")
  }

  private fun endCallOverride() {
    if (!callOverride) return
    callOverride = false
    focusAttempt++
    handler.removeCallbacks(callMonitor)
    stopPlaybackWatch()
    callFocusRequest?.let { request ->
      audioManager?.abandonAudioFocusRequest(request)
    }
    callFocusRequest = null
    val current = player ?: return
    audioAttributes?.let { current.setAudioAttributes(it, true) }
  }

  @SuppressLint("BinderGetCallingInMainThread")
  override fun onBind(intent: Intent?): android.os.IBinder? {
    // Android Auto's legacy browser reaches us through the generic
    // android.media.browse.MediaBrowserService action and later presents the
    // synthetic package name android.media.session.MediaController with uid -1.
    // Gate the binder by the real caller UID here, then let the one authorized
    // legacy browser through the session/library callbacks.
    if (intent?.action == "android.media.browse.MediaBrowserService") {
      val uid = Binder.getCallingUid()
      val packages = packageManager.getPackagesForUid(uid).orEmpty()
      val allowed = uid == Process.myUid() || packages.any { it in CAR_CONTROLLER_PACKAGES }
      if (!allowed) return null
      legacyBrowserAuthorized = true
    }
    return super.onBind(intent)
  }

  override fun onGetSession(
    controllerInfo: MediaSession.ControllerInfo,
  ): MediaLibraryService.MediaLibrarySession? {
    // The playback data source attaches the host bearer token to outgoing media
    // requests. Only the app itself, system-trusted media controllers and the
    // Android Auto browser may supply media items; an arbitrary installed app
    // must not be able to point playback at its own URL and receive the credential.
    return if (isAllowedCarController(controllerInfo)) session else null
  }

  private fun isAllowedCarController(controller: MediaSession.ControllerInfo): Boolean =
    isAllowedMediaController(
      callerPackage = controller.packageName,
      appPackage = packageName,
      isTrusted = controller.isTrusted,
      legacyBrowserAuthorized = legacyBrowserAuthorized,
      carPackages = CAR_CONTROLLER_PACKAGES,
    )

  private fun publishQueueOrder(target: MediaSession) {
    val exo = player ?: return
    val order =
      currentQueueOrder(
        shuffleEnabled = exo.shuffleModeEnabled,
        count = exo.mediaItemCount,
        shuffleOrder = shuffleIndices,
      )
    target.setSessionExtras(
      Bundle().apply { putIntArray(PLAYBACK_QUEUE_ORDER_KEY, order) },
    )
  }

  private fun paginate(items: List<MediaItem>, page: Int, pageSize: Int): List<MediaItem> {
    if (pageSize <= 0 || items.isEmpty()) return items
    val from = page.coerceAtLeast(0).toLong() * pageSize.toLong()
    if (from >= items.size) return emptyList()
    val start = from.toInt()
    val end = minOf(items.size.toLong(), from + pageSize.toLong()).toInt()
    return items.subList(start, end)
  }

  /**
   * Insert an item directly after the current item in playback order.
   *
   * MediaController indices are unshuffled. Simply adding at
   * currentMediaItemIndex + 1 works only with shuffle off; with shuffle on,
   * the next item is chosen by the ShuffleOrder instead. Rebuild that order
   * with the new item immediately after the current one.
   */
  private fun insertPlayNext(player: ExoPlayer, item: MediaItem): Boolean {
    if (player.repeatMode == Player.REPEAT_MODE_ONE) {
      player.repeatMode = Player.REPEAT_MODE_ALL
    }
    val current = player.currentMediaItemIndex
    if (current == C.INDEX_UNSET) {
      player.addMediaItem(item)
      player.prepare()
      return true
    }
    if (!player.shuffleModeEnabled) {
      player.addMediaItem(current + 1, item)
      return true
    }
    insertingPlayNext = true
    try {
      val oldCount = player.mediaItemCount
      val nextOrder =
        shuffleOrderAfterPlayNext(
          ensureShuffleOrder(player).toList(),
          current,
          oldCount,
        )
      player.addMediaItem(item)
      shuffleIndices = nextOrder.toIntArray()
      player.setShuffleOrder(
        ShuffleOrder.DefaultShuffleOrder(shuffleIndices!!, System.nanoTime()),
      )
      session?.let(::publishQueueOrder)
      return true
    } catch (error: Exception) {
      Log.e("EternalPlayback", "Could not insert Play Next into shuffle order", error)
      shuffleIndices = null
      runCatching { syncShuffleOrder(player) }
      session?.let(::publishQueueOrder)
      return false
    } finally {
      insertingPlayNext = false
    }
  }

  private fun ensureShuffleOrder(player: ExoPlayer): IntArray {
    val count = player.mediaItemCount
    val existing = shuffleIndices
    if (existing != null && existing.size == count) return existing
    val order = (0 until count).shuffled().toIntArray()
    shuffleIndices = order
    if (count > 0) {
      player.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(order, System.nanoTime()))
    }
    return order
  }

  private fun syncShuffleOrder(player: ExoPlayer) {
    if (!player.shuffleModeEnabled) {
      shuffleIndices = null
      return
    }
    val count = player.mediaItemCount
    if (count == 0) {
      shuffleIndices = null
      return
    }
    val existing = shuffleIndices
    if (existing == null) {
      ensureShuffleOrder(player)
      return
    }
    if (existing.size == count) return
    if (count > existing.size) {
      // Preserve an existing session order and append new items to its tail.
      val grown = existing.toMutableList()
      for (index in existing.size until count) grown.add(index)
      shuffleIndices = grown.toIntArray()
      player.setShuffleOrder(
        ShuffleOrder.DefaultShuffleOrder(shuffleIndices!!, System.nanoTime()),
      )
    } else {
      // A shrink through a middle removal can renumber indices; rebuild safely.
      shuffleIndices = null
      ensureShuffleOrder(player)
    }
  }

  override fun onTaskRemoved(rootIntent: Intent?) {
    val player = session?.player ?: return
    if (!player.playWhenReady || player.mediaItemCount == 0) {
      endCallOverride()
      stopSelf()
    }
  }

  override fun onDestroy() {
    endCallOverride()
    session?.run {
      player.release()
      release()
    }
    session = null
    this.player = null
    if (instance === this) instance = null
    super.onDestroy()
  }

  internal companion object {
    @Volatile
    private var instance: PlaybackService? = null

    // Android Auto's phone-side browser and the Automotive OS media stacks.
    // Other packages may browse only when Media3 marks them trusted.
    private val CAR_CONTROLLER_PACKAGES = setOf(
      "com.google.android.projection.gearhead",
      "com.google.android.gms.car",
      "com.google.android.apps.automotive",
      "com.android.car",
    )

    /** Pause only the live service; used when a TV leaves the app surface. */
    fun pauseIfPlaying() {
      val current = instance ?: return
      val player = current.player ?: return
      if (player.isPlaying || player.playWhenReady) player.pause()
    }

    val PLAY_DURING_CALL = SessionCommand(
      "com.leaktechnologies.eternal.playback.PLAY_DURING_CALL",
      Bundle.EMPTY,
    )

    val GET_PLATFORM_TOKEN = SessionCommand(
      "com.leaktechnologies.eternal.playback.GET_PLATFORM_TOKEN",
      Bundle.EMPTY,
    )

    val PLAY_NEXT_COMMAND = SessionCommand(
      "com.leaktechnologies.eternal.playback.PLAY_NEXT",
      Bundle.EMPTY,
    )

    const val PLATFORM_TOKEN_KEY = "platform-token"
    const val PLAY_NEXT_ITEM_KEY = "media-item"
    const val PLAY_NEXT_URI_KEY = "media-uri"

    private val SHUFFLE_COMMAND = SessionCommand(
      "com.leaktechnologies.eternal.playback.SHUFFLE",
      Bundle.EMPTY,
    )
    private val REPEAT_COMMAND = SessionCommand(
      "com.leaktechnologies.eternal.playback.REPEAT",
      Bundle.EMPTY,
    )
  }
}
