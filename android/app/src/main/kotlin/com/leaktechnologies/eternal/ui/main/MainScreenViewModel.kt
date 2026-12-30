package com.leaktechnologies.eternal.ui.main

import android.app.Application
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import android.net.Uri
import android.util.Log
import com.leaktechnologies.eternal.data.AppUpdater
import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.UpdateResult
import com.leaktechnologies.eternal.data.CatalogCache
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.OfflineLibraryStore
import com.leaktechnologies.eternal.data.mergedPlayCount
import com.leaktechnologies.eternal.data.PendingPlayStore
import com.leaktechnologies.eternal.data.PendingRating
import com.leaktechnologies.eternal.data.PendingRatingStore
import com.leaktechnologies.eternal.data.PlayEvent
import com.leaktechnologies.eternal.data.ResolvedRating
import com.leaktechnologies.eternal.data.applyPendingRating
import com.leaktechnologies.eternal.data.resolveTrackRating
import com.leaktechnologies.eternal.data.currentLocalOffsetMinutes
import com.leaktechnologies.eternal.data.listeningPlatform
import com.leaktechnologies.eternal.data.listeningSourceDetail
import com.leaktechnologies.eternal.data.syncScope
import com.leaktechnologies.eternal.data.PlayHistoryStore
import com.leaktechnologies.eternal.data.RecentListeningStore
import com.leaktechnologies.eternal.data.RecentCollection
import com.leaktechnologies.eternal.data.RecentCollectionStore
import com.leaktechnologies.eternal.data.RecentPlay
import com.leaktechnologies.eternal.data.RecentPlayStore
import java.io.File
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.DownloadSubscriptions
import com.leaktechnologies.eternal.data.Discovery
import com.leaktechnologies.eternal.data.HostRouteKind
import com.leaktechnologies.eternal.data.HostUnauthorized
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.data.SyncTls
import com.leaktechnologies.eternal.perf.PerfAudit
import com.leaktechnologies.eternal.data.firstReachable
import com.leaktechnologies.eternal.data.isTrustedRoute
import com.leaktechnologies.eternal.data.routeKind
import com.leaktechnologies.eternal.data.routeKindLabel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.IOException
import java.util.UUID

enum class HostConnection { Checking, Online, Offline }

data class DownloadStatus(
  val label: String,
  val percent: Int? = null,
  /** The track whose bytes are currently being written. */
  val trackId: String? = null,
  /** Completed tracks in a batch, before the current track. */
  val completed: Int = 0,
  /** Total tracks in a batch; 0 or 1 is a single-track download. */
  val total: Int = 0,
  /** Human label for the collection being downloaded. */
  val batchLabel: String = "",
)

/** A byte-progress update never changes the collection's track total. */
internal fun withDownloadPercent(status: DownloadStatus, percent: Int): DownloadStatus =
  status.copy(percent = percent.coerceIn(0, 100))
internal fun reconnectDelayMs(attempt: Int): Long = when {
  attempt <= 0 -> 5_000L
  attempt == 1 -> 3_000L
  attempt == 2 -> 6_000L
  else -> 60_000L
}

/**
 * A healthy status poll that reuses the current catalog reference has nothing
 * to re-merge. Rebuilding the catalog on the main thread every poll stalled TV
 * playback for over a second even when no host data changed.
 */
internal fun shouldMergeResolvedCatalog(
  current: ClientUiState?,
  resolved: Catalog,
): Boolean = current !is ClientUiState.Connected || resolved !== current.catalog
internal fun reconnectMessage(attempt: Int): String = if (attempt < 5)
  "Reconnecting - attempt ${attempt.coerceAtLeast(1)} of 5."
else "Desktop offline. Retrying every 60 seconds."

/**
 * A short activity round trip (image picker, permission prompt) must not flash
 * the connection dot to Checking while the last successful check is fresh.
 */
internal fun shouldAnnounceChecking(
  connection: HostConnection?,
  lastSuccessfulCheckAt: Long,
  now: Long,
): Boolean = connection != HostConnection.Online ||
  now - lastSuccessfulCheckAt >= 30_000L

/** The independent stores read during cold start, loaded concurrently. */
private data class BootSnapshot(
  val localTracks: List<CatalogTrack>,
  val recent: List<RecentPlay>,
  val recentCollections: List<RecentCollection>,
  val plays: List<PlayEvent>,
  val session: ConnectionStore.Saved?,
  val pendingRatings: List<PendingRating>,
)

sealed interface ClientUiState {
  data object Disconnected : ClientUiState

  /** A saved session is being restored; the pairing form must stay hidden. */
  data class Restoring(val host: String) : ClientUiState

  /** An explicit pairing attempt. */
  data class Connecting(val host: String) : ClientUiState

  data class Connected(val host: String, val token: String, val catalog: Catalog,
    val connection: HostConnection = HostConnection.Online, val retryAttempt: Int = 0,
    val identity: String = host) : ClientUiState

  /** The saved desktop is currently unreachable; keep the session. */
  data class Offline(val host: String, val message: String, val retryAttempt: Int = 0) : ClientUiState

  /** The desktop rejected the saved token, so the phone must pair again. */
  data class NeedsPairing(val host: String, val message: String) : ClientUiState

  data class Failed(val message: String) : ClientUiState
}

sealed interface UpdateUiState {
  data object Idle : UpdateUiState
  data object Working : UpdateUiState
  data object UpToDate : UpdateUiState
  data class Ready(val uri: Uri) : UpdateUiState
  data class Failed(val message: String) : UpdateUiState
}

private data class ResolvedRoute(
  val host: String,
  val catalog: Catalog,
  val status: com.leaktechnologies.eternal.data.HostStatus? = null,
)

private data class ActivePlaybackPresence(
  val sessionId: String,
  val trackId: String,
  val host: String,
  val identity: String,
  val startedAt: Long,
)

class MainScreenViewModel(application: Application) : AndroidViewModel(application) {
  private val client = SyncClient()
  private val store = ConnectionStore(application)
  private val updater = AppUpdater(application)
  private val saved: ConnectionStore.Saved? = store.load()
  private var lastSuccessfulCheckAt = 0L
  private val offline = OfflineLibraryStore(application)
  private val recentStore = RecentPlayStore(File(application.noBackupFilesDir, "recent-plays.json"))
  private val recentCollectionStore = RecentCollectionStore(
    File(application.noBackupFilesDir, "recent-collections.json"),
  )
  private val playHistoryStore = PlayHistoryStore(File(application.noBackupFilesDir, "play-history.json"))
  private val recentListeningStore = RecentListeningStore(File(application.noBackupFilesDir, "recent-listening.json"))
  private val pendingPlayStore = PendingPlayStore(File(application.noBackupFilesDir, "pending-plays.json"))
  private val pendingRatingStore = PendingRatingStore(File(application.noBackupFilesDir, "pending-ratings.json"))
  private val deviceId: String by lazy { store.deviceId() }
  private var pendingRatings: List<PendingRating> = emptyList()
  private var flushingPendingPlays = false
  private var flushingPendingRatings = false
  private var activePresence: ActivePlaybackPresence? = null
  private val homePreferences =
    application.getSharedPreferences("eternal.home", Context.MODE_PRIVATE)
  private val catalogCache = CatalogCache(File(application.noBackupFilesDir, "last-catalog.json"))
  private var localTracks = emptyList<CatalogTrack>()
  private var remoteCatalog: Catalog? = null
  private var recentEntries: List<RecentPlay> = emptyList()
  private var recentCollectionEntries: List<RecentCollection> = emptyList()
  private var playEvents: List<PlayEvent> = emptyList()
  private val cacheMutationLock = Any()
  private val _offlineNotice = MutableStateFlow("")
  val offlineNotice: StateFlow<String> = _offlineNotice.asStateFlow()
  private val _mixContinue = MutableStateFlow(false)
  val mixContinue: StateFlow<Boolean> = _mixContinue.asStateFlow()

  fun toggleMixContinue() {
    _mixContinue.value = !_mixContinue.value
  }
  private val _downloadStatus = MutableStateFlow<DownloadStatus?>(null)
  val downloadStatus: StateFlow<DownloadStatus?> = _downloadStatus.asStateFlow()
  private var noticeJob: Job? = null

  /** Progress messages stay until replaced; completed actions clear themselves. */
  private fun showNotice(message: String, transient: Boolean = false) {
    noticeJob?.cancel()
    _offlineNotice.value = message
    if (transient) {
      noticeJob = viewModelScope.launch {
        delay(5_000)
        if (_offlineNotice.value == message) _offlineNotice.value = ""
      }
    }
  }

  fun dismissOfflineNotice() {
    noticeJob?.cancel()
    _offlineNotice.value = ""
  }

  fun notifyDownloadListCopied() {
    showNotice("Downloaded music list copied.", transient = true)
  }
  private val _recent = MutableStateFlow<List<CatalogTrack>>(emptyList())
  val recent: StateFlow<List<CatalogTrack>> = _recent.asStateFlow()
  private val _recentPlayTimes = MutableStateFlow<Map<String, Long>>(emptyMap())
  val recentPlayTimes: StateFlow<Map<String, Long>> = _recentPlayTimes.asStateFlow()
  private val _recentCollections = MutableStateFlow<List<RecentCollection>>(emptyList())
  val recentCollections: StateFlow<List<RecentCollection>> = _recentCollections.asStateFlow()
  private val _playHistory = MutableStateFlow<List<PlayEvent>>(emptyList())
  val playHistory: StateFlow<List<PlayEvent>> = _playHistory.asStateFlow()
  private val _recentTrackPlays = MutableStateFlow<Map<String, Int>>(emptyMap())
  val recentTrackPlays: StateFlow<Map<String, Int>> = _recentTrackPlays.asStateFlow()
  private var recentTrackPlaysKey = ""
  private var recentTrackPlaysJob: Job? = null
  private var lastRecentTrackPlaysFetchAt = 0L
  private val _artistPlayWindow = MutableStateFlow(
    ArtistPlayWindow.fromKey(homePreferences.getString("artist_play_window", null)),
  )
  val artistPlayWindow: StateFlow<ArtistPlayWindow> = _artistPlayWindow.asStateFlow()
  private val _hiddenArtists = MutableStateFlow(store.hiddenArtists())
  val hiddenArtists: StateFlow<Set<String>> = _hiddenArtists.asStateFlow()
  private val subscriptionStore = DownloadSubscriptions(application)
  private val _autoDownloadPlaylists = MutableStateFlow<Set<String>>(emptySet())
  val autoDownloadPlaylists: StateFlow<Set<String>> = _autoDownloadPlaylists.asStateFlow()
  /** Remembered from the backed-up index but no longer present on this phone. */
  private val _previouslyDownloaded = MutableStateFlow<Set<String>>(emptySet())
  val previouslyDownloaded: StateFlow<Set<String>> = _previouslyDownloaded.asStateFlow()
  private var subscriptionsHost = ""
  private var lastReconcileKey = ""
  private var lastReportKey = ""

  init {
    client.trust(saved?.tlsPin)
  }

  fun trustedPin(): String? = client.trustedPin()

  fun setArtistPlayWindow(window: ArtistPlayWindow) {
    homePreferences.edit().putString("artist_play_window", window.key).apply()
    _artistPlayWindow.value = window
    recentTrackPlaysJob?.cancel()
    recentTrackPlaysJob = null
    recentTrackPlaysKey = ""
    lastRecentTrackPlaysFetchAt = 0L
    val current = _state.value as? ClientUiState.Connected
    if (current != null) {
      applyCachedRecentTrackPlays(current, window)
      refreshRecentTrackPlays(force = true)
    } else if (window == ArtistPlayWindow.AllTime) {
      _recentTrackPlays.value = emptyMap()
    }
  }

  private fun recentListeningCacheKey(
    current: ClientUiState.Connected,
    window: ArtistPlayWindow,
  ): String = "${current.identity}|${window.key}"

  private fun applyCachedRecentTrackPlays(
    current: ClientUiState.Connected,
    window: ArtistPlayWindow,
  ): String {
    val key = recentListeningCacheKey(current, window)
    if (key != recentTrackPlaysKey) {
      recentTrackPlaysKey = key
      _recentTrackPlays.value =
        if (window == ArtistPlayWindow.AllTime) emptyMap()
        else recentListeningStore.load(key) ?: emptyMap()
    }
    return key
  }

  /** Refresh the cross-device recent play counts used by Home rankings. */
  fun refreshRecentTrackPlays(force: Boolean = false) {
    val current = _state.value as? ClientUiState.Connected ?: return
    val window = _artistPlayWindow.value
    val days = window.days ?: run {
      recentTrackPlaysKey = ""
      _recentTrackPlays.value = emptyMap()
      return
    }
    val key = applyCachedRecentTrackPlays(current, window)
    if (current.connection != HostConnection.Online) return
    val now = System.currentTimeMillis()
    if (!force && now - lastRecentTrackPlaysFetchAt < 15_000L) return
    if (recentTrackPlaysJob?.isActive == true) return
    lastRecentTrackPlaysFetchAt = now
    recentTrackPlaysJob = viewModelScope.launch {
      val reply = withContext(Dispatchers.IO) {
        runCatching { client.recentListening(current.host, current.token, days.toInt()) }.getOrNull()
      }
      if (reply == null || reply.status != "ok") return@launch
      val latest = _state.value as? ClientUiState.Connected ?: return@launch
      if (latest.identity != current.identity || _artistPlayWindow.value != window) return@launch
      val counts = reply.tracks.filter { it.plays > 0 }.associate { it.id to it.plays }
      recentTrackPlaysKey = key
      lastRecentTrackPlaysFetchAt = System.currentTimeMillis()
      _recentTrackPlays.value = counts
      withContext(Dispatchers.IO) { recentListeningStore.save(key, counts) }
    }
  }

  fun setArtistHidden(name: String, hidden: Boolean) {
    if (store.setArtistHidden(name, hidden)) {
      _hiddenArtists.value = store.hiddenArtists()
    }
  }

  /** Identity of the paired desktop and library, used to scope local outboxes. */
  private fun scopeFor(catalog: Catalog? = null): String {
    val current = _state.value as? ClientUiState.Connected
    val host = current?.host?.takeIf { it.isNotBlank() } ?: store.host()
    val hostId = store.hostId()
    if (host.isBlank() && hostId.isBlank()) return ""
    val library = catalog?.library ?: current?.catalog?.library.orEmpty()
    return syncScope(hostId, host, library)
  }

  private fun combined(catalog: Catalog?): Catalog =
    (catalog ?: Catalog("Eternal", SyncClient.PROTOCOL, "1", 0, "On this device", emptyList()))
      .let { current ->
        val scope = scopeFor(current)
        val pendingByTrack = if (scope.isBlank()) emptyMap() else pendingRatings
          .filter { it.scope == scope }
          .associateBy { it.trackId }
        val localIds = localTracks.mapTo(mutableSetOf()) { it.id }
        val localContent = localTracks.mapTo(mutableSetOf(), ::trackContentKey)
        val remoteById = current.tracks.filter { it.localUri == null }.associateBy { it.id }
        val remoteByContent = current.tracks.filter { it.localUri == null }.associateBy(::trackContentKey)
        fun looseTrackKey(track: CatalogTrack): String = listOf(
          catalogName(track.title),
          catalogName(primaryArtistName(track)),
          catalogName(track.album),
          (track.trackNumber ?: 0).toString(),
        ).joinToString("\u001f")
        val remoteByLoose = current.tracks.filter { it.localUri == null }.associateBy(::looseTrackKey)
        val playCountUpdates = LinkedHashMap<String, Int>()
        val mergedLocal = localTracks.map { local ->
          val remote = remoteById[local.id] ?: remoteByContent[trackContentKey(local)] ?: remoteByLoose[looseTrackKey(local)]
          val mergedPlayCount = mergedPlayCount(remote?.playCount, local.playCount)
          if (mergedPlayCount != null && mergedPlayCount > (local.playCount ?: 0)) {
            playCountUpdates[local.id] = mergedPlayCount
          }
          val baseRating = if (remote == null) {
            ResolvedRating(local.rating, local.ratingUpdatedAt)
          } else {
            resolveTrackRating(
              local.rating, local.ratingUpdatedAt, remote.rating, remote.ratingUpdatedAt,
            )
          }
          val rating = applyPendingRating(baseRating, pendingByTrack[local.id])
          if (remote == null) {
            local.copy(rating = rating.rating, ratingUpdatedAt = rating.updatedAt)
          } else {
            local.copy(
              // Server is source of truth for metadata/credits; keep local file identity.
              title = remote.title.ifBlank { local.title },
              artist = remote.artist.ifBlank { local.artist },
              displayArtist = remote.displayArtist.ifBlank { local.displayArtist },
              artistCredits = if (remote.artistCredits.credits.isNotEmpty()) remote.artistCredits else local.artistCredits,
              albumArtist = remote.albumArtist.ifBlank { local.albumArtist },
              displayAlbumArtist = remote.displayAlbumArtist.ifBlank { local.displayAlbumArtist },
              albumArtistCredits = if (remote.albumArtistCredits.credits.isNotEmpty()) remote.albumArtistCredits else local.albumArtistCredits,
              album = remote.album.ifBlank { local.album },
              albumRating = remote.albumRating,
              genre = remote.genre?.ifBlank { local.genre } ?: local.genre,
              year = remote.year ?: local.year,
              trackNumber = remote.trackNumber ?: local.trackNumber,
              discNumber = remote.discNumber ?: local.discNumber,
              // A play completed while offline is optimistic until the outbox
              // reaches the host. Never let a stale catalog response lower it.
              playCount = mergedPlayCount,
              rating = rating.rating,
              ratingUpdatedAt = rating.updatedAt,
            ).also { merged ->
              if (merged.artist != local.artist || merged.displayArtist != local.displayArtist || merged.artistCredits != local.artistCredits ||
                merged.albumArtist != local.albumArtist || merged.displayAlbumArtist != local.displayAlbumArtist || merged.albumArtistCredits != local.albumArtistCredits) {
                viewModelScope.launch(Dispatchers.IO) { runCatching { offline.updateMetadata(merged) } }
              }
            }
          }
        }
        if (playCountUpdates.isNotEmpty()) {
          localTracks = localTracks.map { track ->
            playCountUpdates[track.id]?.let { count ->
              track.copy(playCount = maxOf(count, track.playCount ?: 0))
            } ?: track
          }
          val updates = playCountUpdates.toMap()
          viewModelScope.launch(Dispatchers.IO) {
            runCatching { offline.updatePlayCounts(updates) }
          }
        }
        val mergedRemote = current.tracks
          // A host catalog rebuild can give the same recording a new id. Drop a
          // remote row when a local copy of the same content already exists, so
          // the album does not contain one downloaded and one remote track.
          .filter {
            it.localUri == null &&
              it.id !in localIds &&
              trackContentKey(it) !in localContent
          }
          .map { remote ->
            val pending = pendingByTrack[remote.id]
            if (pending == null) remote else {
              val rating = applyPendingRating(
                ResolvedRating(remote.rating, remote.ratingUpdatedAt), pending,
              )
              remote.copy(rating = rating.rating, ratingUpdatedAt = rating.updatedAt)
            }
          }
        current.copy(tracks = mergedRemote + mergedLocal)
      }

  private fun republishCombinedCatalog() {
    val latest = _state.value as? ClientUiState.Connected ?: return
    _state.value = latest.copy(catalog = combined(remoteCatalog ?: latest.catalog))
  }

  private fun applyAcknowledgedRating(trackId: String, rating: Int?, updatedAt: Long) {
    remoteCatalog = remoteCatalog?.let { catalog ->
      catalog.copy(
        tracks = catalog.tracks.map { candidate ->
          if (candidate.id == trackId) {
            candidate.copy(rating = rating, ratingUpdatedAt = updatedAt)
          } else candidate
        },
      )
    }
  }

  /**
   * Resolve history against the current catalog and keep only tracks that still
   * exist there. A stale entry is hidden rather than shown as an unplayable row.
   */
  private fun publishRecent(catalog: Catalog? = null) {
    val current = _state.value as? ClientUiState.Connected ?: run {
      _recent.value = emptyList()
      _recentPlayTimes.value = emptyMap()
      _recentCollections.value = emptyList()
      return
    }
    val byId = (catalog ?: current.catalog).tracks.associateBy { it.id }
    val host = current.identity
    val visibleEntries = recentEntries.asSequence()
      .filter { it.host == RecentPlayStore.LOCAL_HOST || (host.isNotBlank() && it.host == host) }
      .sortedByDescending { it.playedAt }
      .mapNotNull { entry -> byId[entry.track.id]?.let { entry to it } }
      .distinctBy { it.second.id }
      .toList()
    _recent.value = visibleEntries.take(12).map { it.second }
    _recentPlayTimes.value = visibleEntries.take(12).associate { it.second.id to it.first.playedAt }
    _recentCollections.value = recentCollectionEntries
      .filter { it.host == RecentPlayStore.LOCAL_HOST || (host.isNotBlank() && it.host == host) }
      .sortedByDescending { it.playedAt }
      .take(RecentCollectionStore.LIMIT)
  }

  /** Record a played album or playlist for the Home Recently played row. */
  fun recordRecentCollection(host: String, entry: RecentCollection) {
    val key = host.ifBlank { RecentPlayStore.LOCAL_HOST }
    val stored = entry.copy(host = key, playedAt = System.currentTimeMillis())
    recentCollectionEntries = (listOf(stored) + recentCollectionEntries.filterNot {
      it.host == key && it.kind == stored.kind && it.id == stored.id
    }).sortedByDescending { it.playedAt }.take(RecentCollectionStore.LIMIT)
    publishRecent()
    viewModelScope.launch {
      runCatching { withContext(Dispatchers.IO) { recentCollectionStore.record(stored) } }
        .onSuccess { saved ->
          recentCollectionEntries = saved
          publishRecent()
        }
    }
  }

  /**
   * Called after a track has actually played for a few seconds. Local files
   * stay in a host-independent slot; remote plays belong to the current host.
   */
  fun recordPlay(host: String, track: CatalogTrack) {
    val key = when {
      track.localUri != null -> RecentPlayStore.LOCAL_HOST
      host.isNotBlank() -> host
      else -> return
    }
    val current = _state.value as? ClientUiState.Connected
    val resolved = current?.catalog?.tracks?.firstOrNull { it.id == track.id } ?: track
    val playedAt = System.currentTimeMillis()
    recentEntries = (listOf(RecentPlay(key, resolved.copy(localUri = null, localArtworkUri = null), playedAt)) +
      recentEntries.filterNot { it.host == key && it.track.id == track.id })
      .sortedByDescending { it.playedAt }
      .take(RecentPlayStore.LIMIT)
    playEvents = (listOf(PlayEvent(key, track.id, playedAt)) + playEvents)
      .sortedByDescending { it.playedAt }
      .take(PlayHistoryStore.LIMIT)
    _playHistory.value = playEvents
    publishRecent()
    viewModelScope.launch {
      runCatching { withContext(Dispatchers.IO) { recentStore.record(key, resolved, playedAt) } }
        .onSuccess { stored ->
          recentEntries = stored
          publishRecent()
        }
      runCatching { withContext(Dispatchers.IO) {
        playHistoryStore.record(key, track.id, playedAt)
      } }.onSuccess { stored ->
        playEvents = stored
        _playHistory.value = stored
      }
    }
  }

  /** Reaching the official-listen threshold is the only event that moves the
   * desktop play count. Downloaded tracks still carry the host track id, so
   * local playback must report the same event as a stream. A listen completed
   * during an outage is queued rather than discarded. */
  fun recordCompletedPlay(host: String, track: CatalogTrack) {
    recordCompletedPlay(host, track, null)
  }

  fun recordCompletedPlay(host: String, track: CatalogTrack, audibleMs: Long?) {
    if (host.isBlank()) return
    val current = _state.value as? ClientUiState.Connected ?: return
    // The event identity is created once when the listen completes and is
    // reused by every retry, so an acknowledged or retried play counts once.
    val eventId = UUID.randomUUID().toString()
    val playedAt = System.currentTimeMillis()
    val scope = scopeFor(current.catalog)
    val device = deviceId
    val app = getApplication<Application>()
    val platform = listeningPlatform(app)
    val localOffsetMinutes = currentLocalOffsetMinutes(playedAt)
    val sourceDetail = listeningSourceDetail(track.localUri)
    val audible = audibleMs ?: track.durationMs
    val version = appVersion()
    val playbackSessionId = activePresence?.takeIf { it.trackId == track.id }?.sessionId
    // Queue first so the listen survives process death/network loss; server
    // dedupes by event_id when we flush.
    incrementPlayCount(track.id)
    viewModelScope.launch {
      withContext(Dispatchers.IO) {
        runCatching {
          pendingPlayStore.record(
            track.id, playedAt, eventId, scope, device,
            platform, localOffsetMinutes, audible, track.durationMs, sourceDetail, version,
            playbackSessionId,
          )
        }
      }
      val latest = _state.value as? ClientUiState.Connected ?: return@launch
      if (latest.connection != HostConnection.Online || latest.host != host) return@launch
      flushPendingPlays(latest.host, latest.token)
      delay(1_500)
      refreshRecentTrackPlays(force = true)
    }
  }
  private fun appVersion(): String? = runCatching {
    val app = getApplication<Application>()
    app.packageManager.getPackageInfo(app.packageName, 0).versionName
  }.getOrNull()

  /**
   * Report a live playback session as best-effort presence. The canonical
   * completion event and its offline outbox stay independent, so a lost
   * heartbeat can never create or erase a counted listen.
   */
  fun startPlaybackPresence(host: String, track: CatalogTrack) {
    val current = _state.value as? ClientUiState.Connected ?: return
    val startedAt = System.currentTimeMillis()
    val sessionId = UUID.randomUUID().toString()
    val active = ActivePlaybackPresence(sessionId, track.id, host, current.identity, startedAt)
    activePresence = active
    if (current.connection != HostConnection.Online || current.host != host) return
    val token = current.token
    val app = getApplication<Application>()
    val platform = listeningPlatform(app)
    val offset = currentLocalOffsetMinutes(startedAt)
    val sourceDetail = listeningSourceDetail(track.localUri)
    val libraryId = current.catalog.library
    val version = appVersion()
    viewModelScope.launch {
      withContext(Dispatchers.IO) {
        runCatching {
          client.playbackStarted(
            host,
            token,
            sessionId,
            track.id,
            startedAt,
            deviceId,
            libraryId,
            platform,
            offset,
            track.durationMs,
            sourceDetail,
            version,
          )
        }
      }
    }
  }

  fun heartbeatPlaybackPresence(
    host: String,
    track: CatalogTrack,
    playing: Boolean,
    positionMs: Long,
    audibleMs: Long,
  ) {
    val active = activePresence ?: return
    if (active.trackId != track.id) return
    val current = _state.value as? ClientUiState.Connected ?: return
    if (current.connection != HostConnection.Online || current.host != host) return
    val token = current.token
    viewModelScope.launch {
      val accepted = withContext(Dispatchers.IO) {
        runCatching {
          client.playbackHeartbeat(
            host,
            token,
            active.sessionId,
            playing,
            positionMs,
            audibleMs,
          )
        }.getOrNull()
      }
      // The host may have restarted or expired an old session. Re-establish
      // presence once while the controller is still on this track.
      if (accepted == false && activePresence?.sessionId == active.sessionId) {
        startPlaybackPresence(host, track)
      }
    }
  }

  fun endPlaybackPresence(
    host: String,
    track: CatalogTrack,
    endReason: String,
    positionMs: Long,
    audibleMs: Long,
  ) {
    val active = activePresence ?: return
    if (active.trackId != track.id) return
    activePresence = null
    val current = _state.value as? ClientUiState.Connected ?: return
    if (current.connection != HostConnection.Online || current.host != host) return
    val token = current.token
    val endedAt = System.currentTimeMillis()
    viewModelScope.launch {
      withContext(Dispatchers.IO) {
        runCatching {
          client.playbackEnded(
            host,
            token,
            active.sessionId,
            endedAt,
            positionMs,
            audibleMs,
            endReason,
          )
        }
      }
    }
  }

  /** Apply a completed listen immediately so an offline or delayed host
   * response never leaves the visible count unchanged. */
  private fun incrementPlayCount(trackId: String) {
    val latest = _state.value as? ClientUiState.Connected ?: return
    remoteCatalog = remoteCatalog?.let { catalog ->
      catalog.copy(
        tracks = catalog.tracks.map { candidate ->
          if (candidate.id == trackId) {
            candidate.copy(playCount = (candidate.playCount ?: 0) + 1)
          } else {
            candidate
          }
        },
      )
    }
    localTracks = localTracks.map { candidate ->
      if (candidate.id == trackId) {
        candidate.copy(playCount = (candidate.playCount ?: 0) + 1)
      } else {
        candidate
      }
    }
    localTracks.firstOrNull { it.id == trackId }?.playCount?.let { count ->
      // Persist immediately: a restart/offline fallback before the host catalog
      // arrives must not restore the downloaded copy's old count.
      viewModelScope.launch(Dispatchers.IO) {
        runCatching { offline.updatePlayCount(trackId, count) }
      }
    }
    _state.value = latest.copy(catalog = combined(remoteCatalog))
  }

  /** Flush completed listens once a verified route is available again. */
  private suspend fun flushPendingPlays(host: String, token: String) {
    if (flushingPendingPlays || host.isBlank() || token.isBlank()) return
    flushingPendingPlays = true
    try {
      val scope = scopeFor((_state.value as? ClientUiState.Connected)?.catalog)
      if (scope.isBlank()) return
      val events = withContext(Dispatchers.IO) { pendingPlayStore.loadForScope(scope) }
      for (event in events) {
        val current = _state.value as? ClientUiState.Connected ?: return
        if (current.connection != HostConnection.Online || current.host != host) return
        if (scopeFor(current.catalog) != event.scope) return
        val result = withContext(Dispatchers.IO) {
          runCatching {
            client.recordPlay(
              host,
              token,
              event.trackId,
              event.id,
              event.playedAt,
              event.deviceId.ifBlank { deviceId },
              current.catalog.library,
              event.platform,
              event.localOffsetMinutes,
              event.audibleMs,
              event.durationMs,
              event.sourceDetail,
              event.appVersion,
              event.playbackSessionId,
            )
          }
        }
        if (result.exceptionOrNull() is HostUnauthorized) return
        if (result.isSuccess) {
          withContext(Dispatchers.IO) { runCatching { pendingPlayStore.remove(event.id) } }
        } else {
          // Keep the outbox intact for the next verified reconnect.
          return
        }
      }
    } finally {
      flushingPendingPlays = false
    }
  }

  /** Flush queued ratings only to the host/library scope that created them. */
  private suspend fun flushPendingRatings(host: String, token: String) {
    if (flushingPendingRatings || host.isBlank() || token.isBlank()) return
    flushingPendingRatings = true
    try {
      val current = _state.value as? ClientUiState.Connected ?: return
      if (current.connection != HostConnection.Online || current.host != host) return
      val scope = scopeFor(current.catalog)
      if (scope.isBlank()) return
      // In-memory pending edits are authoritative: an offline setRating can
      // still be finishing its disk write when the route comes back.
      val fromDisk = withContext(Dispatchers.IO) { pendingRatingStore.loadForScope(scope) }
      val events = (fromDisk + pendingRatings.filter { it.scope == scope })
        .associateBy { it.trackId }
        .values
        .sortedBy { it.updatedAt }
      for (event in events) {
        withContext(Dispatchers.IO) {
          runCatching {
            pendingRatingStore.record(
              event.trackId, event.rating, event.updatedAt, event.scope,
              event.deviceId.ifBlank { deviceId },
            )
          }
        }
        val latest = _state.value as? ClientUiState.Connected ?: return
        if (latest.connection != HostConnection.Online || latest.host != host) return
        if (scopeFor(latest.catalog) != event.scope) return
        val result = withContext(Dispatchers.IO) {
          runCatching {
            client.setRating(
              host,
              token,
              event.trackId,
              event.rating,
              event.updatedAt,
              event.deviceId.ifBlank { deviceId },
            )
          }
        }
        if (result.exceptionOrNull() is HostUnauthorized) return
        if (result.isFailure) return
        val applied = result.getOrDefault(true)
        withContext(Dispatchers.IO) {
          runCatching {
            pendingRatingStore.remove(event.trackId, event.scope, event.updatedAt)
          }
        }
        pendingRatings = pendingRatings.filterNot {
          it.trackId == event.trackId &&
            it.scope == event.scope &&
            it.updatedAt <= event.updatedAt
        }
        if (applied) {
          applyAcknowledgedRating(event.trackId, event.rating, event.updatedAt)
          localTracks = localTracks.map { track ->
            if (track.id == event.trackId && (track.ratingUpdatedAt ?: 0) < event.updatedAt) {
              track.copy(rating = event.rating, ratingUpdatedAt = event.updatedAt)
            } else track
          }
        }
        republishCombinedCatalog()
      }
    } finally {
      flushingPendingRatings = false
    }
  }

  private fun rememberCatalog(activeHost: String, catalog: Catalog, token: String) {
    synchronized(cacheMutationLock) {
      val session = store.load() ?: return
      // A delayed response from a forgotten/replaced pairing cannot recreate its cache.
      if (session.token != token) return
      if (session.candidates().none { client.normalize(it) == client.normalize(activeHost) }) return
      runCatching {
        catalogCache.save(
          session.host,
          catalog.copy(tracks = catalog.tracks.filter { it.localUri == null }),
        )
      }.onFailure {
        _offlineNotice.value = "Connected, but the offline library catalog could not be saved."
      }
    }
  }

  fun useOfflineLibrary() {
    val session = store.load()
    _state.value = if (localTracks.isNotEmpty() || remoteCatalog != null)
      ClientUiState.Connected(
        session?.host.orEmpty(),
        session?.token.orEmpty(),
        combined(remoteCatalog),
        HostConnection.Offline,
        identity = session?.host.orEmpty(),
      )
    else ClientUiState.Disconnected
  }

  fun importOfflineFiles(uris: List<Uri>) {
    if (uris.isEmpty()) return
    _offlineNotice.value = "Copying audio to this device..."
    viewModelScope.launch {
      try {
        val result = withContext(Dispatchers.IO) { offline.importFiles(uris) }
        localTracks = withContext(Dispatchers.IO) { offline.tracks() }
        publishRecent()
        val current = _state.value as? ClientUiState.Connected
        if (current != null) _state.value = current.copy(catalog = combined(remoteCatalog)) else useOfflineLibrary()
        _offlineNotice.value = "${result.added} offline files added; ${result.skipped} already imported; ${result.failed} could not be read. Originals were kept."
      } catch (error: Exception) {
        if (error is CancellationException) throw error
        _offlineNotice.value = "Offline import could not be saved. Original files were kept."
      }
    }
  }
  private val downloading = mutableSetOf<String>()
  private var albumDownloadJob: Job? = null
  private var queuedCollection: Pair<List<CatalogTrack>, String>? = null
  /** Tracks requested while the desktop is unreachable, in request order. */
  private val pendingDownloads = linkedMapOf<String, CatalogTrack>()
  private var pendingDownloadJob: Job? = null

  private suspend fun refreshDownloadMemoryOnIo(local: List<CatalogTrack> = localTracks) {
    val remembered = withContext(Dispatchers.IO) {
      runCatching { offline.rememberedIds() }.getOrDefault(emptySet())
    }
    val available = local.mapTo(mutableSetOf()) { it.id }
    _previouslyDownloaded.value = remembered - available
  }

  private fun refreshDownloadMemory(local: List<CatalogTrack> = localTracks) {
    val available = local.mapTo(mutableSetOf()) { it.id }
    val remembered = runCatching { offline.rememberedIds() }.getOrDefault(emptySet())
    _previouslyDownloaded.value = remembered - available
  }

  private fun syncSubscriptionsFor(current: ClientUiState.Connected) {
    if (current.host == subscriptionsHost) return
    subscriptionsHost = current.host
    _autoDownloadPlaylists.value = runCatching { subscriptionStore.load(current.host) }
      .getOrDefault(emptySet())
    lastReconcileKey = ""
    lastReportKey = ""
  }

  private fun reportDeviceState(current: ClientUiState.Connected) {
    if (current.connection != HostConnection.Online) return
    val downloads = reportableDownloadIds(
      runCatching { offline.rememberedIds() }.getOrDefault(emptySet()),
    )
    val subscriptions = _autoDownloadPlaylists.value.sorted()
    val key = current.host + "|" + downloads.joinToString(",") + "|" + subscriptions.joinToString(",")
    if (key == lastReportKey) return
    lastReportKey = key
    val host = current.host
    val token = current.token
    viewModelScope.launch(Dispatchers.IO) {
      runCatching { client.reportDeviceDownloads(host, token, downloads, subscriptions) }
    }
  }

  private fun reconcileSubscriptions(current: ClientUiState.Connected) {
    val subscribed = _autoDownloadPlaylists.value
    if (subscribed.isEmpty()) return
    val playlists = current.catalog.playlists.filter { it.id in subscribed }
    val key = current.catalog.revision.toString() + "|" + subscribed.sorted().joinToString(",") +
      "|" + playlists.joinToString(";") { it.id + ":" + it.trackIds.joinToString(",") }
    if (key == lastReconcileKey) return
    lastReconcileKey = key
    val byId = current.catalog.tracks.associateBy { it.id }
    val missing = playlists.asSequence()
      .flatMap { it.trackIds.asSequence() }
      .distinct()
      .mapNotNull(byId::get)
      .filter { it.localUri == null && it.id !in downloading && it.id !in pendingDownloads }
      .toList()
    if (missing.isEmpty()) return
    if (albumDownloadJob?.isActive != true && pendingDownloadJob?.isActive != true) {
      downloadCollection(missing, "playlist")
    } else {
      missing.forEach { pendingDownloads[it.id] = it }
      startPendingDownloads()
    }
  }

  /** Turn the current playlist into an automatic download subscription, or stop it. */
  fun setPlaylistAutoDownload(playlistId: String, enabled: Boolean) {
    val current = _state.value as? ClientUiState.Connected ?: return
    if (playlistId == "downloaded-songs") return
    val updated = _autoDownloadPlaylists.value.toMutableSet().also {
      if (enabled) it.add(playlistId) else it.remove(playlistId)
    }
    _autoDownloadPlaylists.value = updated
    viewModelScope.launch(Dispatchers.IO) {
      runCatching { subscriptionStore.save(current.host, updated) }
    }
    lastReconcileKey = ""
    lastReportKey = ""
    if (enabled) reconcileSubscriptions(current) else reportDeviceState(current)
    showNotice(
      if (enabled) "Auto-download enabled for this playlist." else "Auto-download stopped.",
      transient = true,
    )
  }

  fun download(track: CatalogTrack) {
    val current = _state.value as? ClientUiState.Connected ?: return
    if (track.localUri != null || downloading.contains(track.id) || pendingDownloads.containsKey(track.id)) {
      return
    }
    if (current.connection != HostConnection.Online) {
      queueDownload(track)
      return
    }
    // Individual taps share the same single-consumer queue as reconnects. Two
    // quick taps must be two downloads in order, not two transfer callbacks
    // fighting over the one transient status surface.
    pendingDownloads[track.id] = track
    if (albumDownloadJob?.isActive == true) {
      showNotice("Queued ${track.title} for download.", transient = true)
    } else {
      startPendingDownloads()
    }
  }

  private fun queueDownload(track: CatalogTrack) {
    pendingDownloads[track.id] = track
    showNotice("${track.title} will download when the desktop is online.", transient = true)
  }

  /** Start queued downloads after a verified reconnect. */
  private fun startPendingDownloads() {
    if (pendingDownloadJob?.isActive == true) return
    // One consumer owns the status strip. A collection batch must finish before
    // queued singles start, otherwise both writers flash the same notification.
    if (albumDownloadJob?.isActive == true) return
    val current = _state.value as? ClientUiState.Connected ?: return
    if (current.connection != HostConnection.Online || pendingDownloads.isEmpty()) return
    pendingDownloadJob = viewModelScope.launch {
      while (isActive) {
        val latest = _state.value as? ClientUiState.Connected ?: break
        if (latest.connection != HostConnection.Online) break
        val next = pendingDownloads.entries.firstOrNull() ?: break
        pendingDownloads.remove(next.key)
        if (next.value.localUri != null) continue
        if (!downloading.add(next.key)) continue
        val succeeded = try {
          downloadTrack(latest, next.value, "Downloading ${next.value.title}", total = 1)
        } finally {
          downloading.remove(next.key)
        }
        // A connection failure puts the track back at the front and waits for
        // the next verified reconnect instead of retrying in a hot loop.
        if (!succeeded && pendingDownloads.containsKey(next.key)) break
      }
      pendingDownloadJob = null
      val queued = queuedCollection
      if (isActive && queued != null && pendingDownloads.isEmpty()) {
        queuedCollection = null
        downloadCollection(queued.first, queued.second)
      }
    }
  }

  fun downloadPlaylist(tracks: List<CatalogTrack>) = downloadCollection(tracks, "playlist")

  fun downloadAlbum(tracks: List<CatalogTrack>) = downloadCollection(tracks, "album")

  /** Cancel the active batch and any queued batch. Completed files remain. */
  fun cancelDownloadBatch() {
    queuedCollection = null
    albumDownloadJob?.cancel()
    albumDownloadJob = null
    _downloadStatus.value = null
    showNotice("Batch download cancelled. Completed files were kept.", transient = true)
  }

  private fun downloadCollection(tracks: List<CatalogTrack>, noun: String) {
    val current = _state.value as? ClientUiState.Connected ?: return
    if (current.connection != HostConnection.Online) {
      val pending = tracks.filter { it.localUri == null }
      if (pending.isEmpty()) {
        showNotice("Every track in this $noun is already on this device.", transient = true)
        return
      }
      pending.forEach { pendingDownloads[it.id] = it }
      showNotice(
        "${noun.replaceFirstChar { it.uppercase() }} download queued. It will start when the desktop is online.",
        transient = true,
      )
      return
    }
    if (albumDownloadJob?.isActive == true) {
      queuedCollection = tracks to noun
      showNotice("Queued the next $noun download.", transient = true)
      return
    }
    if (pendingDownloadJob?.isActive == true) {
      queuedCollection = tracks to noun
      showNotice("Queued the $noun download after the current song.", transient = true)
      return
    }
    val pending = tracks.filter { it.localUri == null && it.id !in downloading }
    if (pending.isEmpty()) {
      showNotice("Every track in this $noun is already on this device.", transient = true)
      return
    }
    albumDownloadJob = viewModelScope.launch {
      var completed = 0
      var failed = 0
      for ((index, track) in pending.withIndex()) {
        if (!isActive) break
        if (!downloading.add(track.id)) continue
        try {
          val label = "Downloading $noun ${index + 1}/${pending.size}: ${track.title}"
          if (downloadTrack(current, track, label, completed = completed, total = pending.size, batchLabel = noun)) {
            completed++
          } else {
            failed++
          }
          if ((_state.value as? ClientUiState.Connected)?.connection != HostConnection.Online) {
            break
          }
        } finally {
          downloading.remove(track.id)
        }
      }
      if (isActive) {
        val failure = if (failed > 0) ", $failed failed" else ""
        showNotice(
          "${noun.replaceFirstChar { it.uppercase() }} download finished: $completed/${pending.size}$failure.",
          transient = true,
        )
      }
      albumDownloadJob = null
      val next = queuedCollection
      queuedCollection = null
      if (isActive && next != null) {
        downloadCollection(next.first, next.second)
      } else if (isActive && pendingDownloads.isNotEmpty()) {
        // Keep the strip up; the next single overwrites it without a blank frame.
        startPendingDownloads()
      } else {
        _downloadStatus.value = null
      }
    }
  }

  private suspend fun downloadTrack(
    current: ClientUiState.Connected,
    track: CatalogTrack,
    label: String,
    completed: Int = 0,
    total: Int = 0,
    batchLabel: String = "",
  ): Boolean {
    // Re-check at the actual transfer boundary. The request may have been
    // accepted while the host was online and only reach here after the monitor
    // has already moved the UI to Offline.
    val live = _state.value as? ClientUiState.Connected
    if (live == null || live.connection != HostConnection.Online) {
      pendingDownloads[track.id] = track
      _downloadStatus.value = null
      showNotice("${track.title} will download when the desktop is online.", transient = true)
      return false
    }
    // `total` is the number of tracks in the collection. Keep it out of the
    // transfer callback's scope: the callback's total is the response byte
    // length and must only drive the percentage. Letting that value overwrite
    // the batch total produced counters such as "1/80824776".
    val batchStatus = DownloadStatus(
      label,
      trackId = track.id,
      completed = completed,
      total = total,
      batchLabel = batchLabel,
    )
    _downloadStatus.value = batchStatus
    val temporary = withContext(Dispatchers.IO) { offline.newDownloadTemp(track) }
    var lastPercent = -1
    return try {
      val sha256 = withContext(Dispatchers.IO) {
        client.download(current.host, current.token, track.id, temporary) { done, contentLength ->
          if (contentLength != null && contentLength > 0) {
            val percent = ((done * 100) / contentLength).toInt().coerceIn(0, 100)
            if (percent != lastPercent) {
              lastPercent = percent
              _downloadStatus.value = withDownloadPercent(batchStatus, percent)
            }
          }
        }
      }
      val artwork = withContext(Dispatchers.IO) {
        runCatching { client.artwork(current.host, current.token, track.id, 1000) }.getOrNull()
      }
      // Lyrics are part of the offline copy when the host can provide them.
      // A provider miss must not fail the audio download.
      val lyrics = withContext(Dispatchers.IO) {
        runCatching { client.lyrics(current.host, current.token, track.id) }.getOrNull()
      }
      val local = withContext(Dispatchers.IO) {
        offline.publishDownload(track, temporary, sha256, artwork, lyrics)
      } ?: error("The downloaded track could not be indexed.")
      localTracks = withContext(Dispatchers.IO) { offline.tracks() }
      refreshDownloadMemoryOnIo(localTracks)
      val latest = _state.value as? ClientUiState.Connected
      if (latest != null) {
        latest.copy(catalog = combined(remoteCatalog)).let { _state.value = it }
        lastReportKey = ""
        reportDeviceState(latest)
      }
      publishRecent()
      if (total <= 1 && batchLabel.isBlank() && queuedCollection == null && pendingDownloads.isEmpty()) {
        _downloadStatus.value = null
      }
      showNotice("Downloaded ${track.title}.", transient = true)
      Log.i("EternalDownload", "downloaded ${track.id} ${local.localUri}")
      true
    } catch (error: CancellationException) {
      temporary.delete()
      if (total <= 1 && batchLabel.isBlank() && queuedCollection == null && pendingDownloads.isEmpty()) {
        _downloadStatus.value = null
      }
      showNotice("Download cancelled: ${track.title}.", transient = true)
      throw error
    } catch (error: Exception) {
      temporary.delete()
      if (queuedCollection == null && pendingDownloads.isEmpty()) _downloadStatus.value = null
      val latest = _state.value as? ClientUiState.Connected
      val connectionLost = latest?.connection != HostConnection.Online
      if (connectionLost || (error is IOException && error !is HostUnauthorized)) {
        pendingDownloads[track.id] = track
        Log.i("EternalDownload", "download queued for reconnect: ${track.id}", error)
        showNotice("${track.title} will download when the desktop is online.", transient = true)
      } else {
        Log.e("EternalDownload", "download failed: ${track.id}", error)
        showNotice("Download failed: ${track.title}.", transient = true)
      }
      false
    }
  }

  fun removeLocalCopy(track: CatalogTrack) {
    removeLocalCopies(listOf(track))
  }

  fun removeLocalCopies(tracks: List<CatalogTrack>) {
    val targets = tracks.filter { it.localUri != null }.map { it.id }.distinct()
    if (targets.isEmpty()) return
    viewModelScope.launch {
      val removed = withContext(Dispatchers.IO) {
        targets.count { offline.remove(it) }
      }
      localTracks = withContext(Dispatchers.IO) { offline.tracks() }
      refreshDownloadMemoryOnIo(localTracks)
      val latest = _state.value as? ClientUiState.Connected
      if (latest != null) {
        latest.copy(catalog = combined(remoteCatalog)).let { _state.value = it }
        lastReportKey = ""
        reportDeviceState(latest)
      }
      publishRecent()
      showNotice(
        if (removed == 1) "Removed 1 offline copy." else "Removed $removed offline copies.",
        transient = true,
      )
    }
  }

  fun removeAllLocalCopies() {
    viewModelScope.launch {
      val removed = withContext(Dispatchers.IO) { offline.removeAll() }
      localTracks = withContext(Dispatchers.IO) { offline.tracks() }
      refreshDownloadMemoryOnIo(localTracks)
      val latest = _state.value as? ClientUiState.Connected
      if (latest != null) {
        latest.copy(catalog = combined(remoteCatalog)).let { _state.value = it }
        lastReportKey = ""
        reportDeviceState(latest)
      }
      publishRecent()
      showNotice(
        if (removed == 1) "Removed 1 downloaded track." else "Removed $removed downloaded tracks.",
        transient = true,
      )
    }
  }

  private val _state =
    MutableStateFlow<ClientUiState>(
      saved?.let { ClientUiState.Restoring(it.host) } ?: ClientUiState.Disconnected
    )
  private val _routes = MutableStateFlow(saved?.routes.orEmpty())
  val routes: StateFlow<List<String>> = _routes.asStateFlow()
  private var restoreJob: Job? = null
  private var monitorJob: Job? = null
  private var networkRetryJob: Job? = null
  private var lastAutoUpdateCheckAt = 0L
  private val connectivity = application.getSystemService(ConnectivityManager::class.java)
  private val networkCallback = object : ConnectivityManager.NetworkCallback() {
    override fun onAvailable(network: Network) {
      Log.i("EternalNet", "network transition: available")
      scheduleNetworkRetry()
    }
    override fun onLost(network: Network) {
      Log.i("EternalNet", "network transition: lost")
      scheduleNetworkRetry()
    }
  }
  private val _update = MutableStateFlow<UpdateUiState>(UpdateUiState.Idle)
  val update: StateFlow<UpdateUiState> = _update.asStateFlow()
  val state: StateFlow<ClientUiState> = _state.asStateFlow()

  /** The last desktop address, used to prefill the form after a failed restore. */
  val savedHost: String = store.host()
  private val _displayName = MutableStateFlow(store.displayName())
  val displayName: StateFlow<String> = _displayName.asStateFlow()

  private var nameSaveJob: Job? = null

  fun saveDisplayName(name: String): String {
    val value = name.trim()
    if (value.length > 80 || value.any(Char::isISOControl)) return "Use a display name of at most 80 characters."
    if (!store.setDisplayName(value)) return "Could not save the display name."
    _displayName.value = value
    return "Display name saved on this phone."
  }

  fun setRating(trackId: String, rating: Int?) {
    val current = _state.value as? ClientUiState.Connected ?: return
    val localOnly = trackId.startsWith("local:")
    val scope = if (localOnly) "" else scopeFor(current.catalog)
    val known = current.catalog.tracks.firstOrNull { it.id == trackId }
      ?: localTracks.firstOrNull { it.id == trackId }
    val pending = pendingRatings.firstOrNull { it.trackId == trackId && it.scope == scope }
    val updatedAt = maxOf(
      System.currentTimeMillis(),
      (known?.ratingUpdatedAt ?: 0L) + 1,
      (pending?.updatedAt ?: 0L) + 1,
    )
    val device = deviceId
    fun CatalogTrack.withRating(): CatalogTrack =
      if (id == trackId) copy(rating = rating, ratingUpdatedAt = updatedAt) else this
    localTracks = localTracks.map { it.withRating() }
    remoteCatalog = remoteCatalog?.copy(tracks = remoteCatalog?.tracks?.map { it.withRating() } ?: emptyList())
    if (scope.isNotBlank()) {
      val entry = PendingRating(trackId, rating, updatedAt, scope, device)
      pendingRatings = (pendingRatings.filterNot {
        it.trackId == trackId && it.scope == scope
      } + entry).sortedBy { it.updatedAt }
    }
    _state.value = current.copy(catalog = combined(remoteCatalog))
    _recent.value = _recent.value.map { it.withRating() }
    recentEntries = recentEntries.map { entry ->
      if (entry.track.id == trackId) entry.copy(track = entry.track.withRating()) else entry
    }
    if (scope.isBlank() || localOnly) {
      viewModelScope.launch {
        withContext(Dispatchers.IO) {
          runCatching { offline.updateRating(trackId, rating, updatedAt) }
        }
        showNotice("Rating saved on this device.", transient = true)
      }
      return
    }
    val online = current.connection == HostConnection.Online &&
      current.host.isNotBlank() && current.token.isNotBlank()
    if (!online) {
      showNotice("Rating saved on this device; it will sync when the desktop reconnects.", transient = true)
    }
    viewModelScope.launch {
      withContext(Dispatchers.IO) {
        runCatching { offline.updateRating(trackId, rating, updatedAt) }
        runCatching { pendingRatingStore.record(trackId, rating, updatedAt, scope, device) }
      }
      if (!online) return@launch
      val result = withContext(Dispatchers.IO) {
        runCatching { client.setRating(current.host, current.token, trackId, rating, updatedAt, device) }
      }
      if (result.isSuccess) {
        val applied = result.getOrDefault(true)
        withContext(Dispatchers.IO) {
          runCatching { pendingRatingStore.remove(trackId, scope, updatedAt) }
        }
        pendingRatings = pendingRatings.filterNot {
          it.trackId == trackId && it.scope == scope && it.updatedAt <= updatedAt
        }
        // Anchor the acknowledged rating locally even when the host reports it is
        // already current, so a cleared pending edit cannot fall back to stale data.
        applyAcknowledgedRating(trackId, rating, updatedAt)
        localTracks = localTracks.map { track ->
          if (track.id == trackId && (track.ratingUpdatedAt ?: 0) < updatedAt) {
            track.copy(rating = rating, ratingUpdatedAt = updatedAt)
          } else track
        }
        republishCombinedCatalog()
      } else {
        val latest = _state.value as? ClientUiState.Connected
        if (latest?.host == current.host) {
          showNotice(
            "Rating saved on this device; it will sync when the desktop reconnects.",
            transient = true,
          )
        }
      }
    }
  }

  /** Typing is the save action; the debounce avoids a preference write per key. */
  fun updateDisplayName(name: String) {
    if (name.length > 80 || name.any(Char::isISOControl)) return
    _displayName.value = name.trim()
    nameSaveJob?.cancel()
    nameSaveJob = viewModelScope.launch {
      delay(250)
      withContext(Dispatchers.IO) { store.setDisplayName(name.trim()) }
    }
  }

  init {
    runCatching { connectivity?.registerDefaultNetworkCallback(networkCallback) }
    viewModelScope.launch {
      _state.collect { current ->
        publishRecent()
        if (current is ClientUiState.Connected) {
          refreshRecentTrackPlays()
          syncSubscriptionsFor(current)
          if (current.connection == HostConnection.Online) {
            reconcileSubscriptions(current)
            reportDeviceState(current)
          }
        }
      }
    }
    viewModelScope.launch {
      while (isActive) {
        delay(60_000)
        refreshRecentTrackPlays(force = true)
      }
    }
    viewModelScope.launch(Dispatchers.IO) {
      runCatching {
        java.io.File(getApplication<Application>().cacheDir, "updates").deleteRecursively()
      }
    }
    viewModelScope.launch {
      // Cold start reads four independent stores. Running them in sequence made
      // the cached catalog wait behind the offline index and both histories;
      // on a TV that is the difference between an instant library and a spinner.
      val boot = withContext(Dispatchers.IO) {
        coroutineScope {
          val local = async {
            runCatching { offline.tracks() }.getOrElse {
              _offlineNotice.value = "The offline music index could not be read. Stored files have been kept."
              emptyList()
            }
          }
          val recent = async { runCatching { recentStore.load() }.getOrDefault(emptyList()) }
          val recentCollections = async {
            runCatching { recentCollectionStore.load() }.getOrDefault(emptyList())
          }
          val plays = async { runCatching { playHistoryStore.load() }.getOrDefault(emptyList()) }
          val session = async { store.load() }
          val ratings = async { runCatching { pendingRatingStore.load() }.getOrDefault(emptyList()) }
          BootSnapshot(
            local.await(),
            recent.await(),
            recentCollections.await(),
            plays.await(),
            session.await(),
            ratings.await(),
          )
        }
      }
      PerfAudit.mark("boot-done session=${boot.session != null}")
      localTracks = boot.localTracks
      refreshDownloadMemory(boot.localTracks)
      viewModelScope.launch(Dispatchers.IO) {
        runCatching { offline.reconcileAudioTags(boot.localTracks) }
      }
      recentEntries = boot.recent
      recentCollectionEntries = boot.recentCollections
      playEvents = boot.plays
      pendingRatings = boot.pendingRatings
      if (playEvents.isEmpty() && recentEntries.isNotEmpty()) {
        playEvents = withContext(Dispatchers.IO) {
          runCatching {
            playHistoryStore.replace(
              recentEntries.map { PlayEvent(it.host, it.track.id, it.playedAt) },
            )
          }.getOrDefault(emptyList())
        }
      }
      _playHistory.value = playEvents
      publishRecent()
      if (boot.session != null) restore(boot.session) else useOfflineLibrary()
    }
  }

  /**
   * Ask the LAN beacon for the host's current secure routes. The beacon is
   * unauthenticated route metadata; the token is still sent only over an
   * HTTPS route whose certificate matches the pinned host identity.
   */
  private fun isAllowedRoute(route: String, saved: ConnectionStore.Saved): Boolean =
    isTrustedRoute(client.normalize(route), saved.tlsPin) &&
      (routeKind(route) != HostRouteKind.Tailnet || store.hasVpnTransport())

  private suspend fun refreshAdvertisedRoutes(saved: ConnectionStore.Saved): ConnectionStore.Saved {
    val discovered = withContext(Dispatchers.IO) { Discovery.discoverOnce() }
    if (discovered.isEmpty() || saved.hostId.isBlank() || saved.routeKey.isBlank()) return saved
    val matching = discovered.filter { found ->
      found.hostId == saved.hostId &&
        Discovery.verifyRoutes(saved.routeKey, found.hostId, found.routes, found.routesSig)
    }
    val secure = matching
      .flatMap { found -> found.routes }
      .map(client::normalize)
      .filter { route -> isAllowedRoute(route, saved) }
      .distinct()
    if (secure.isEmpty()) return saved
    if (!store.addRoutes(secure, saved.hostId, saved.routeKey)) return saved
    return saved.copy(routes = (saved.routes + secure).distinct())
  }

  private suspend fun resolveWithRoutes(
    saved: ConnectionStore.Saved,
    routes: List<String>,
    current: ClientUiState.Connected?,
    quick: Boolean,
  ): ResolvedRoute {
    var identity: com.leaktechnologies.eternal.data.HostStatus? = null
    val (host, catalog) = firstReachable(
      routes,
      probe = { route ->
        val kind = routeKindLabel(routeKind(route))
        Log.i("EternalNet", "candidate route kind=$kind host=${client.normalize(route)}")
        val status = client.status(route, saved.token)
        identity = status
        if (!status?.tlsFingerprint.isNullOrBlank() &&
          SyncTls.normalizePin(status?.tlsFingerprint) != SyncTls.normalizePin(saved.tlsPin)
        ) {
          throw IllegalStateException("The desktop presented a different TLS identity. Pair again.")
        }
        val revision = status?.revision?.toString() ?: "unknown"
        Log.i("EternalNet", "route status kind=$kind revision=$revision")
        val unchanged = current != null &&
          current.connection == HostConnection.Online &&
          status != null &&
          status.revision == current.catalog.revision &&
          status.artworkRevision == current.catalog.artworkRevision &&
          status.library == current.catalog.library &&
          status.computer == current.catalog.computer
        if (unchanged) current.catalog else client.catalog(route, saved.token, quick)
      },
      onFailure = { route, error ->
        Log.w(
          "EternalNet",
          "route failed kind=${routeKindLabel(routeKind(route))} stage=status/catalog " +
            "${error.javaClass.simpleName}: ${error.message}",
        )
      },
    )
    Log.i("EternalNet", "selected route kind=${routeKindLabel(routeKind(host))} host=${client.normalize(host)}")
    return ResolvedRoute(host, catalog, identity)
  }

  private suspend fun resolveCatalog(
    saved: ConnectionStore.Saved,
    current: ClientUiState.Connected?,
    quick: Boolean,
  ): ResolvedRoute {
    var session = saved
    var routes = session.candidates().filter { route -> isAllowedRoute(route, session) }
    if (routes.isEmpty()) {
      session = refreshAdvertisedRoutes(session)
      routes = session.candidates().filter { route -> isAllowedRoute(route, session) }
    }
    if (routes.isEmpty()) {
      throw IllegalStateException("No encrypted desktop route is available.")
    }
    return try {
      resolveWithRoutes(session, routes, current, quick)
    } catch (error: HostUnauthorized) {
      throw error
    } catch (error: Exception) {
      val refreshed = refreshAdvertisedRoutes(session)
      if (refreshed.routes == session.routes) throw error
      resolveWithRoutes(
        refreshed,
        refreshed.candidates().filter { route -> isAllowedRoute(route, refreshed) },
        current,
        quick,
      )
    }
  }

  private fun restore(saved: ConnectionStore.Saved) {
    restoreJob?.cancel()
    if (saved.candidates().map(client::normalize).none { isTrustedRoute(it, saved.tlsPin) }) {
      _state.value = ClientUiState.NeedsPairing(
        saved.host,
        "This saved connection is not encrypted with a pinned desktop certificate. Pair again to enable HTTPS.",
      )
      return
    }
    restoreJob =
      viewModelScope.launch {
        remoteCatalog = withContext(Dispatchers.IO) { catalogCache.load(saved.host) }
        PerfAudit.mark("cache-load tracks=${remoteCatalog?.tracks?.size ?: -1}")
        val cached = combined(remoteCatalog)
        _state.value = if (cached.tracks.isNotEmpty())
          ClientUiState.Connected(
            saved.host,
            saved.token,
            cached,
            HostConnection.Checking,
            identity = saved.host,
          )
        else ClientUiState.Restoring(saved.host)
        try {
          val resolved = withContext(Dispatchers.IO) {
            resolveCatalog(saved, current = null, quick = true)
          }
          resolved.status?.let { status ->
            store.adoptIdentity(status.hostId, status.routeKey, status.routes)
          }
          store.rememberGood(resolved.host)
          _routes.value = store.load()?.routes.orEmpty()
          withContext(Dispatchers.IO) {
            rememberCatalog(resolved.host, resolved.catalog, saved.token)
          }
          remoteCatalog = resolved.catalog.copy(tracks = resolved.catalog.tracks.filter { it.localUri == null })
          _state.value = ClientUiState.Connected(
            resolved.host,
            saved.token,
            combined(remoteCatalog),
            identity = saved.host,
          )
          viewModelScope.launch { flushPendingPlays(resolved.host, saved.token) }
          viewModelScope.launch { flushPendingRatings(resolved.host, saved.token) }
        } catch (error: CancellationException) {
          throw error
        } catch (error: Exception) {
          if (error is HostUnauthorized) {
            store.clearToken()
            remoteCatalog = null
            _state.value = if (localTracks.isNotEmpty())
              ClientUiState.Connected("", "", combined(null), HostConnection.Offline, identity = "")
            else ClientUiState.NeedsPairing(saved.host, "This desktop no longer recognizes this phone.")
            _offlineNotice.value = "Desktop pairing is no longer valid. On-device files remain available; pair again in Settings."
          } else {
            // Keep the token: a sleeping/offline host is not a revocation.
            _state.value = if (localTracks.isNotEmpty() || remoteCatalog != null)
              ClientUiState.Connected(
                saved.host,
                saved.token,
                combined(remoteCatalog),
                HostConnection.Offline,
                identity = saved.host,
              )
            else ClientUiState.Offline(saved.host, "The desktop is not answering. Add offline files in Settings to listen without it.")
          }
        }
      }
  }

  /** Foreground monitoring keeps the cached catalog usable across outages. */
  fun startMonitoring() {
    monitorJob?.cancel()
    val current = _state.value as? ClientUiState.Connected
    if (store.load() != null &&
      shouldAnnounceChecking(
        current?.connection,
        lastSuccessfulCheckAt,
        System.currentTimeMillis(),
      )
    ) {
      current?.let { _state.value = it.copy(connection = HostConnection.Checking) }
    }
    monitorJob = viewModelScope.launch {
      var failures = 0
      while (isActive) {
        val initial = _state.value
        val snapshot = if (initial is ClientUiState.Connected && initial.connection == HostConnection.Offline) {
          initial.copy(connection = HostConnection.Checking).also { _state.value = it }
        } else initial
        val session = withContext(Dispatchers.IO) { store.load() }
        if (session != null && (snapshot is ClientUiState.Connected || snapshot is ClientUiState.Offline)) {
          try {
            val resolved = withContext(Dispatchers.IO) {
              resolveCatalog(session, snapshot as? ClientUiState.Connected, quick = true)
            }
            if (_state.value == snapshot) {
              // Keystore token/route-key decryption and preference writes are
              // binder-heavy; keep them off the UI thread on every heartbeat.
              val routes = withContext(Dispatchers.IO) {
                resolved.status?.let { status ->
                  store.adoptIdentity(status.hostId, status.routeKey, status.routes)
                }
                store.rememberGood(resolved.host)
                store.load()?.routes.orEmpty()
              }
              _routes.value = routes
              val connected = snapshot as? ClientUiState.Connected
              if (shouldMergeResolvedCatalog(connected, resolved.catalog)) {
                withContext(Dispatchers.IO) {
                  rememberCatalog(resolved.host, resolved.catalog, session.token)
                }
                remoteCatalog = resolved.catalog.copy(tracks = resolved.catalog.tracks.filter { it.localUri == null })
                _state.value = ClientUiState.Connected(
                  resolved.host,
                  session.token,
                  combined(remoteCatalog),
                  identity = session.host,
                )
              } else if (connected != null) {
                // The host status revision matched and resolveWithRoutes reused
                // the exact catalog reference. Do not run the full local/remote
                // merge on the main thread for an unchanged five-second poll.
                val refreshed = connected.copy(
                  host = resolved.host,
                  token = session.token,
                  connection = HostConnection.Online,
                  retryAttempt = 0,
                  identity = session.host,
                )
                if (refreshed != connected) _state.value = refreshed
              }
              lastSuccessfulCheckAt = System.currentTimeMillis()
              viewModelScope.launch { flushPendingPlays(resolved.host, session.token) }
              viewModelScope.launch { flushPendingRatings(resolved.host, session.token) }
              startPendingDownloads()
            }
            failures = 0
            autoCheckForUpdate(session.host, session.token)
          } catch (error: CancellationException) { throw error }
          catch (error: Exception) {
            if (_state.value == snapshot) {
              if (error is HostUnauthorized) {
                store.clearToken()
                remoteCatalog = null
                _state.value = if (localTracks.isNotEmpty())
                  ClientUiState.Connected("", "", combined(null), HostConnection.Offline, identity = "")
                  else ClientUiState.NeedsPairing(session.host, "This desktop no longer recognizes this phone.")
                _offlineNotice.value = "Desktop pairing is no longer valid. On-device files remain available; pair again in Settings."
              } else {
                if (failures == 0 && snapshot is ClientUiState.Connected) {
                  autoCheckForUpdate(snapshot.host, snapshot.token)
                }
                failures = (failures + 1).coerceAtMost(5)
                _state.value = when (snapshot) {
                  is ClientUiState.Connected -> snapshot.copy(
                    connection = if (failures < 3) HostConnection.Checking else HostConnection.Offline,
                    retryAttempt = failures,
                  )
                  else -> ClientUiState.Offline(session.host, reconnectMessage(failures), failures)
                }
              }
            }
          }
        }
        delay(reconnectDelayMs(failures))
      }
    }
  }

  fun stopMonitoring() { monitorJob?.cancel(); monitorJob = null }

  fun createPlaylist(name: String, tracks: List<CatalogTrack>, done: (String?) -> Unit = {}) {
    val current = _state.value as? ClientUiState.Connected ?: return done("Connect to the desktop first.")
    val clean = name.trim()
    if (clean.isEmpty()) return done("Enter a playlist name.")
    viewModelScope.launch {
      val result = runCatching {
        withContext(Dispatchers.IO) {
          client.createPlaylist(current.host, current.token, clean, tracks.map { it.id })
        }
      }
      if (result.isSuccess) {
        delay(350)
        retryRestore()
        done(null)
      } else {
        done(result.exceptionOrNull()?.message ?: "The playlist could not be created.")
      }
    }
  }

  fun addToPlaylist(playlistId: String, tracks: List<CatalogTrack>, done: (String?) -> Unit = {}) {
    val current = _state.value as? ClientUiState.Connected ?: return done("Connect to the desktop first.")
    if (tracks.isEmpty()) return done("Choose at least one song.")
    viewModelScope.launch {
      val result = runCatching {
        withContext(Dispatchers.IO) {
          client.addTracksToPlaylist(current.host, current.token, playlistId, tracks.map { it.id })
        }
      }
      if (result.isSuccess) {
        delay(350)
        retryRestore()
        done(null)
      } else {
        done(result.exceptionOrNull()?.message ?: "The songs could not be added.")
      }
    }
  }

  fun retryRestore() {
    if (_state.value is ClientUiState.Connected) { startMonitoring(); return }
    val saved = store.load() ?: return
    if (_state.value is ClientUiState.Restoring) return
    restore(saved)
  }

  private fun scheduleNetworkRetry() {
    if (store.load() == null) return
    networkRetryJob?.cancel()
    networkRetryJob = viewModelScope.launch {
      delay(500)
      val current = _state.value
      if (current is ClientUiState.Connected ||
        current is ClientUiState.Offline ||
        current is ClientUiState.Restoring
      ) {
        retryRestore()
      }
    }
  }

  fun addRoute(raw: String): String {
    val saved = store.load() ?: return "Pair a desktop first."
    val normalized = client.normalize(raw)
    if (normalized.isBlank()) return "Enter a desktop address."
    if (!isTrustedRoute(normalized, saved.tlsPin)) {
      return "This connection has no pinned desktop certificate. Pair with the desktop again."
    }
    if (saved.routes.any { client.normalize(it) == normalized }) return "That address is already saved."
    val updated = saved.routes + normalized
    if (!store.save(
        saved.host, updated, saved.token, saved.lastGood, saved.hostId, saved.routeKey,
        saved.allowInsecureLan, saved.tlsPin,
      )
    ) {
      return "The route could not be saved."
    }
    _routes.value = updated
    retryRestore()
    return "Address added. Eternal will try it when the current route is unreachable."
  }

  fun removeRoute(raw: String): String {
    val saved = store.load() ?: return "Pair a desktop first."
    val normalized = client.normalize(raw)
    if (client.normalize(saved.host) == normalized) return "The primary address cannot be removed."
    val updated = saved.routes.filterNot { client.normalize(it) == normalized }
    if (updated.size == saved.routes.size) return "That address is not saved."
    val lastGood = saved.lastGood?.takeIf { client.normalize(it) != normalized }
    if (!store.save(
        saved.host, updated, saved.token, lastGood, saved.hostId, saved.routeKey,
        saved.allowInsecureLan, saved.tlsPin,
      )
    ) {
      return "The route could not be removed."
    }
    _routes.value = updated
    retryRestore()
    return "Address removed."
  }

  fun connect(
    host: String,
    code: String,
    deviceName: String,
  ) {
    if (host.isBlank() || code.isBlank()) {
      _state.value = ClientUiState.Failed("Enter the desktop address and pairing code.")
      return
    }
    restoreJob?.cancel()
    val normalized = client.normalize(host)
    if (!normalized.startsWith("https://", ignoreCase = true) &&
      !normalized.startsWith("http://127.", ignoreCase = true) &&
      !normalized.startsWith("http://localhost", ignoreCase = true)
    ) {
      _state.value = ClientUiState.Failed(
        "This desktop address is not encrypted. Use the desktop's HTTPS address.",
      )
      return
    }
    _state.value = ClientUiState.Connecting(normalized)
    restoreJob = viewModelScope.launch {
      runCatching {
          val pairing = withContext(Dispatchers.IO) { client.pair(host, code, deviceName) }
          val catalog = withContext(Dispatchers.IO) { client.catalog(host, pairing.token) }
          Triple(normalized, pairing, catalog)
        }
        .onSuccess { (savedHost, pairing, catalog) ->
          val routes = (listOf(savedHost) + pairing.routes).distinct()
          if (!store.save(
              savedHost, routes, pairing.token, null, pairing.hostId, pairing.routeKey,
              false, pairing.tlsPin,
            )
          ) {
            _state.value = ClientUiState.Failed(
              "The pairing token could not be protected. Pair again after checking device storage.",
            )
            return@onSuccess
          }
          client.trust(pairing.tlsPin)
          _routes.value = routes
          withContext(Dispatchers.IO) { rememberCatalog(savedHost, catalog, pairing.token) }
          remoteCatalog = catalog
          _state.value = ClientUiState.Connected(
            savedHost,
            pairing.token,
            combined(catalog),
            identity = savedHost,
          )
          viewModelScope.launch { flushPendingPlays(savedHost, pairing.token) }
          viewModelScope.launch { flushPendingRatings(savedHost, pairing.token) }
        }
        .onFailure {
          if (it is CancellationException) throw it
          _state.value = ClientUiState.Failed(it.message ?: "Could not connect to the desktop.")
        }
    }
  }

  /**
   * A first connection failure is the one point where an old phone build is a
   * plausible cause. Probe the last known host's small version document once;
   * a newer package is offered, while an unreachable host stays silent.
   */
  private fun autoCheckForUpdate(host: String, token: String) {
    if (host.isBlank() || token.isBlank()) return
    val now = System.currentTimeMillis()
    if (now - lastAutoUpdateCheckAt < 60_000L) return
    lastAutoUpdateCheckAt = now
    viewModelScope.launch {
      val result = withContext(Dispatchers.IO) {
        updater.check(host, fallbackToDownload = false)
      }
      if (result is UpdateResult.Ready) _update.value = UpdateUiState.Ready(result.uri)
    }
  }

  fun checkForUpdate(host: String) {
    if (host.isBlank()) {
      _update.value = UpdateUiState.Failed("Connect to a desktop first.")
      return
    }
    val token = store.load()?.token.orEmpty()
    if (token.isBlank()) {
      _update.value = UpdateUiState.Failed("Pair with the desktop before checking for updates.")
      return
    }
    _update.value = UpdateUiState.Working
    viewModelScope.launch {
      when (val result = withContext(Dispatchers.IO) { updater.check(host) }) {
        is UpdateResult.UpToDate -> _update.value = UpdateUiState.UpToDate
        is UpdateResult.Ready -> _update.value = UpdateUiState.Ready(result.uri)
        is UpdateResult.Failed -> _update.value = UpdateUiState.Failed(result.message)
      }
    }
  }

  fun clearUpdate() {
    _update.value = UpdateUiState.Idle
  }

  /** Forget the desktop and its token. Call only after explicit confirmation. */
  fun forget() {
    restoreJob?.cancel()
    monitorJob?.cancel()
    networkRetryJob?.cancel()
    store.clear()
    _routes.value = emptyList()
    synchronized(cacheMutationLock) { catalogCache.clear() }
    remoteCatalog = null
    useOfflineLibrary()
  }

  override fun onCleared() {
    networkRetryJob?.cancel()
    runCatching { connectivity?.unregisterNetworkCallback(networkCallback) }
    super.onCleared()
  }
}



