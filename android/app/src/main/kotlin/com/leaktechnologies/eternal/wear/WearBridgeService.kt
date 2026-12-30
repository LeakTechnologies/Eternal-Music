package com.leaktechnologies.eternal.wear

import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Base64
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.ContextCompat
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.android.gms.wearable.MessageEvent
import com.google.android.gms.wearable.Wearable
import com.google.android.gms.wearable.WearableListenerService
import com.google.common.util.concurrent.ListenableFuture
import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.CatalogCache
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.OfflineLibraryStore
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.playback.PlaybackService
import com.leaktechnologies.eternal.playback.previousOrRestart
import com.leaktechnologies.eternal.ui.main.StreamQuality
import com.leaktechnologies.eternal.ui.main.albumKey
import com.leaktechnologies.eternal.ui.main.artistNames
import com.leaktechnologies.eternal.ui.main.catalogAlbums
import com.leaktechnologies.eternal.ui.main.ownedArtistAlbums
import com.leaktechnologies.eternal.ui.main.catalogName
import com.leaktechnologies.eternal.ui.main.catalogSortKey
import com.leaktechnologies.eternal.ui.main.displayArtist
import com.leaktechnologies.eternal.ui.main.mediaItem
import com.leaktechnologies.eternal.ui.theme.ThemeCatalog
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

private const val COMMAND_PATH = "/eternal/watch/command"
private const val STATE_PATH = "/eternal/watch/state"
private const val BROWSE_PATH = "/eternal/watch/browse"
private const val REQUEST_STATE = "request_state"
private const val REQUEST_BROWSE = "request_browse"
private const val PLAY_PAUSE = "play_pause"
private const val PREVIOUS = "previous"
private const val NEXT = "next"
private const val PLAY_TRACK = "play_track"
private const val PLAY_SECTION = "play_section"
private const val TOGGLE_SHUFFLE = "toggle_shuffle"
private const val CYCLE_REPEAT = "cycle_repeat"

@Serializable
private data class WatchCommand(
  val type: String,
  val id: String = "",
  val section: String = "",
)

@Serializable
private data class WatchBrowseItem(
  val id: String,
  val label: String,
  val subtitle: String = "",
  val kind: String,
  val artwork: String = "",
)

@Serializable
private data class WatchBrowsePage(
  val section: String = "root",
  val title: String = "Library",
  val items: List<WatchBrowseItem> = emptyList(),
  val artwork: String = "",
)

@Serializable
private data class WatchState(
  val connected: Boolean = false,
  val title: String = "",
  val artist: String = "",
  val album: String = "",
  val artistId: String = "",
  val albumId: String = "",
  val isPlaying: Boolean = false,
  val shuffleOn: Boolean = false,
  val repeatMode: String = "off",
  val positionMs: Long = 0,
  val durationMs: Long = 0,
  val hasPrevious: Boolean = false,
  val hasNext: Boolean = false,
  val markPrimary: String = "#00A88F",
  val markInk: String = "#0B1F1C",
  val markBackground: String = "#F4F7F5",
)

/**
 * Remote-only watch bridge. The watch never receives host credentials or audio;
 * this service translates its commands into the phone's MediaController.
 */
class WearBridgeService : WearableListenerService() {
  private val json = Json { ignoreUnknownKeys = true }
  private val mainHandler = Handler(Looper.getMainLooper())
  private val browseExecutor = Executors.newSingleThreadExecutor()
  private val artworkCache = ConcurrentHashMap<String, String>()
  private var controllerFuture: ListenableFuture<MediaController>? = null
  private var controller: MediaController? = null
  private val pending = mutableListOf<Pair<String, WatchCommand>>()

  override fun onCreate() {
    super.onCreate()
    connectController()
  }

  override fun onMessageReceived(event: MessageEvent) {
    if (event.path != COMMAND_PATH) return
    val command = runCatching {
      json.decodeFromString<WatchCommand>(event.data.decodeToString())
    }.getOrNull() ?: return
    // GMS invokes this listener on its own handler thread. MediaController is
    // tied to the main looper, so every controller access must be marshalled.
    mainHandler.post {
      val current = controller
      if (current == null) {
        synchronized(pending) { pending += event.sourceNodeId to command }
        connectController()
        return@post
      }
      execute(current, event.sourceNodeId, command)
    }
  }

  private fun connectController() {
    if (controllerFuture != null) return
    val token = SessionToken(this, ComponentName(this, PlaybackService::class.java))
    val future = MediaController.Builder(this, token).buildAsync()
    controllerFuture = future
    future.addListener(
      {
        controller = runCatching { future.get() }.getOrNull()
        controller?.let { player ->
          val queued = synchronized(pending) {
            pending.toList().also { pending.clear() }
          }
          queued.forEach { (node, command) -> execute(player, node, command) }
        }
      },
      ContextCompat.getMainExecutor(this),
    )
  }

  private fun execute(player: MediaController, nodeId: String, command: WatchCommand) {
    when (command.type) {
      PLAY_PAUSE -> if (player.isPlaying) player.pause() else player.play()
      PREVIOUS -> player.previousOrRestart()
      NEXT -> if (player.hasNextMediaItem()) player.seekToNextMediaItem()
      REQUEST_BROWSE -> browseExecutor.execute {
        runCatching { sendBrowse(nodeId, command.section.ifBlank { "root" }) }
      }
      PLAY_TRACK -> playWatchSelection(nodeId, player, command.section, command.id)
      PLAY_SECTION -> playWatchSelection(nodeId, player, command.section, "")
      TOGGLE_SHUFFLE -> player.shuffleModeEnabled = !player.shuffleModeEnabled
      CYCLE_REPEAT -> player.repeatMode = when (player.repeatMode) {
        Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
        Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
        else -> Player.REPEAT_MODE_OFF
      }
    }
    sendState(nodeId, player)
  }

  private var cachedCatalog: Catalog? = null
  private var cachedCatalogAt = 0L

  private fun catalogSnapshot(): Catalog {
    val cached = cachedCatalog
    if (cached != null && System.currentTimeMillis() - cachedCatalogAt < 30_000L) {
      return cached
    }
    val session = ConnectionStore(this).load()
    val remote = session?.let {
      CatalogCache(File(noBackupFilesDir, "last-catalog.json")).load(it.host)
    }
    val local = OfflineLibraryStore(this).tracks()
    val base = remote ?: Catalog("Eternal", SyncClient.PROTOCOL, "1", 0, "", emptyList())
    return base.copy(tracks = base.tracks + local).also {
      cachedCatalog = it
      cachedCatalogAt = System.currentTimeMillis()
    }
  }

  private fun sectionTracks(catalog: Catalog, section: String): List<CatalogTrack> = when {
    section == "artists" -> emptyList()
    section == "albums" -> emptyList()
    section == "playlists" -> emptyList()
    section.startsWith("artist:") -> {
      val artist = section.removePrefix("artist:")
      catalog.tracks.filter { track ->
        artistNames(track).any { catalogName(it) == catalogName(artist) }
      }
    }
    section.startsWith("album:") -> {
      val stable = section.removePrefix("album:")
      catalog.tracks.filter { albumKey(it).stableId == stable }
    }
    section.startsWith("playlist:") -> {
      val id = section.removePrefix("playlist:")
      val wanted = catalog.playlists.firstOrNull { it.id == id }?.trackIds.orEmpty().toSet()
      catalog.tracks.filter { it.id in wanted }
    }
    else -> emptyList()
  }

  private fun sendBrowse(nodeId: String, section: String) {
    val catalog = catalogSnapshot()
    val tracks = catalog.tracks
    val session = ConnectionStore(this).load()
    val client = SyncClient { session?.tlsPin }
    fun artFor(candidates: List<CatalogTrack>): String =
      candidates.asSequence()
        .mapNotNull { track -> artworkThumbnail(track, session, client) }
        .firstOrNull()
        .orEmpty()
    val page = when {
      section == "root" -> {
        val hasArtists = tracks.any { artistNames(it).isNotEmpty() }
        val hasAlbums = tracks.any { it.album.isNotBlank() }
        val items = buildList {
          if (hasArtists) add(WatchBrowseItem("artists", "Artists", "${tracks.flatMap(::artistNames).distinctBy(::catalogName).size} artists", "section"))
          if (hasAlbums) add(WatchBrowseItem("albums", "Albums", "${catalogAlbums(tracks).size} albums", "section"))
          if (catalog.playlists.isNotEmpty()) add(WatchBrowseItem("playlists", "Playlists", "${catalog.playlists.size} playlists", "section"))
        }
        WatchBrowsePage("root", "Library", items)
      }
      section == "artists" -> {
        val items = tracks.flatMap { track -> artistNames(track).map { it to track } }
          .groupBy({ it.first }, { it.second })
          .entries.sortedBy { catalogSortKey(it.key) }
          .map { (name, group) ->
            WatchBrowseItem("artist:$name", name, "${group.distinctBy { it.id }.size} songs", "artist")
          }
        WatchBrowsePage("artists", "Artists", items.take(200))
      }
      section == "albums" -> {
        val items = catalogAlbums(tracks).map { album ->
          WatchBrowseItem("album:${album.key.stableId}", album.title, album.artist, "album")
        }
        WatchBrowsePage("albums", "Albums", items.take(200))
      }
      section == "playlists" -> WatchBrowsePage(
        "playlists",
        "Playlists",
        catalog.playlists.map { playlist ->
          WatchBrowseItem("playlist:${playlist.id}", playlist.name, "${playlist.trackIds.size} songs", "playlist")
        },
      )
      else -> {
        val matches = sectionTracks(catalog, section)
        val title = when {
          section.startsWith("artist:") -> section.removePrefix("artist:")
          section.startsWith("album:") -> tracks.firstOrNull { albumKey(it).stableId == section.removePrefix("album:") }
            ?.album?.ifBlank { "Album" } ?: "Album"
          section.startsWith("playlist:") -> catalog.playlists.firstOrNull { "playlist:${it.id}" == section }?.name ?: "Playlist"
          else -> "Library"
        }
        val artistAlbums = if (section.startsWith("artist:")) {
          ownedArtistAlbums(section.removePrefix("artist:"), matches)
        } else emptyList()
        val items = buildList {
          if (matches.isNotEmpty()) add(WatchBrowseItem(section, "Play all", "${matches.size} songs", "play_section"))
          if (artistAlbums.isNotEmpty()) {
            // An artist is a shallow list of releases; the album page owns the
            // track list so long discographies stay navigable on a watch.
            artistAlbums.take(24).forEach { album ->
              add(
                WatchBrowseItem(
                  id = "album:${album.key.stableId}",
                  label = album.title,
                  subtitle = "${album.artist} \u00b7 ${album.tracks.size} songs",
                  kind = "album",
                  artwork = artFor(album.tracks),
                ),
              )
            }
          } else {
            matches.forEach { track ->
              add(WatchBrowseItem(track.id, track.title, displayArtist(track), "track"))
            }
          }
        }
        val headerArt = when {
          section.startsWith("album:") -> artFor(matches)
          section.startsWith("playlist:") -> {
            val ids = catalog.playlists.firstOrNull { "playlist:${it.id}" == section }?.trackIds.orEmpty().toSet()
            artFor(tracks.filter { it.id in ids })
          }
          else -> ""
        }
        WatchBrowsePage(section, title, items.take(250), headerArt)
      }
    }
    val payload = json.encodeToString(WatchBrowsePage.serializer(), page).encodeToByteArray()
    Wearable.getMessageClient(this).sendMessage(nodeId, BROWSE_PATH, payload)
  }

  private fun artworkThumbnail(
    track: CatalogTrack,
    session: ConnectionStore.Saved?,
    client: SyncClient,
  ): String? {
    artworkCache[track.id]?.let { return it }
    val bytes = runCatching {
      val artworkUri = track.localArtworkUri
      when {
        artworkUri != null -> {
          val uri = Uri.parse(artworkUri)
          val stream = if (uri.scheme.isNullOrBlank()) {
            File(uri.path.orEmpty()).inputStream()
          } else {
            contentResolver.openInputStream(uri)
          }
          stream?.use { it.readBytes() }
        }
        track.localUri != null -> {
          val retriever = MediaMetadataRetriever()
          try {
            retriever.setDataSource(this, Uri.parse(track.localUri))
            retriever.embeddedPicture
          } finally {
            retriever.release()
          }
        }
        session != null -> client.artwork(session.lastGood ?: session.host, session.token, track.id, 256)
        else -> null
      }
    }.getOrNull() ?: return null
    val encoded = runCatching { encodeThumbnail(bytes) }.getOrNull() ?: return null
    artworkCache[track.id] = encoded
    return encoded
  }

  private fun encodeThumbnail(source: ByteArray, maxPx: Int = 96): String? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(source, 0, source.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    var sample = 1
    while (bounds.outWidth / (sample * 2) >= maxPx) sample *= 2
    val options = BitmapFactory.Options().apply { inSampleSize = sample }
    val decoded = BitmapFactory.decodeByteArray(source, 0, source.size, options) ?: return null
    val scale = maxPx.toFloat() / maxOf(decoded.width, decoded.height)
    val bitmap = if (scale < 1f) {
      Bitmap.createScaledBitmap(
        decoded,
        (decoded.width * scale).toInt().coerceAtLeast(1),
        (decoded.height * scale).toInt().coerceAtLeast(1),
        true,
      )
    } else {
      decoded
    }
    val output = ByteArrayOutputStream()
    bitmap.compress(Bitmap.CompressFormat.JPEG, 72, output)
    if (bitmap !== decoded) bitmap.recycle()
    decoded.recycle()
    return Base64.encodeToString(output.toByteArray(), Base64.NO_WRAP)
  }

  private fun playWatchSelection(
    nodeId: String,
    player: MediaController,
    section: String,
    trackId: String,
  ) {
    val catalog = catalogSnapshot()
    val tracks = sectionTracks(catalog, section)
    val queue = tracks.ifEmpty { catalog.tracks.filter { it.id == trackId } }
    if (queue.isEmpty()) return
    val selected = queue.indexOfFirst { it.id == trackId }.takeIf { it >= 0 } ?: 0
    val session = ConnectionStore(this).load()
    val host = session?.lastGood ?: session?.host.orEmpty()
    val client = SyncClient { session?.tlsPin }
    val items = queue.map { mediaItem(client, host, it, StreamQuality.Original) }
    player.setMediaItems(items, selected, 0)
    player.prepare()
    player.play()
    sendState(nodeId, player)
  }

  private fun sendState(nodeId: String, player: MediaController) {
    val metadata = player.currentMediaItem?.mediaMetadata
    val duration = player.duration.takeIf { it > 0 } ?: 0
    val catalog = catalogSnapshot()
    val track = catalog.tracks.firstOrNull { it.id == player.currentMediaItem?.mediaId }
    val palette = markPalette()
    val state = WatchState(
      connected = true,
      title = metadata?.title?.toString().orEmpty(),
      artist = metadata?.artist?.toString().orEmpty(),
      album = metadata?.albumTitle?.toString().orEmpty(),
      artistId = track?.let { trackItem -> artistNames(trackItem).firstOrNull()?.let { "artist:$it" } }.orEmpty(),
      albumId = track?.let { "album:${albumKey(it).stableId}" }.orEmpty(),
      isPlaying = player.isPlaying,
      shuffleOn = player.shuffleModeEnabled,
      repeatMode = when (player.repeatMode) {
        Player.REPEAT_MODE_ALL -> "all"
        Player.REPEAT_MODE_ONE -> "one"
        else -> "off"
      },
      positionMs = player.currentPosition.coerceAtLeast(0),
      durationMs = duration,
      hasPrevious = player.hasPreviousMediaItem(),
      hasNext = player.hasNextMediaItem(),
      markPrimary = palette.primary,
      markInk = palette.ink,
      markBackground = palette.background,
    )
    val payload = json.encodeToString(WatchState.serializer(), state).encodeToByteArray()
    Wearable.getMessageClient(this).sendMessage(nodeId, STATE_PATH, payload)
  }

  private data class MarkPalette(
    val primary: String,
    val ink: String,
    val background: String,
  )

  private fun markPalette(): MarkPalette {
    val id = ConnectionStore(this).themeChoice()
    val marks = when (id) {
      "eternal-dark" -> MarkPalette("#54DBCB", "#E3E6E8", "#101416")
      "catppuccin-mocha" -> MarkPalette("#CBA6F7", "#CDD6F4", "#1E1E2E")
      "nord" -> MarkPalette("#88C0D0", "#ECEFF4", "#2E3440")
      "tokyo-night" -> MarkPalette("#7AA2F7", "#C0CAF5", "#1A1B26")
      "dracula" -> MarkPalette("#BD93F9", "#F8F8F2", "#282A36")
      "gruvbox" -> MarkPalette("#FABD2F", "#EBDBB2", "#282828")
      "solarized-light" -> MarkPalette("#268BD2", "#586E75", "#FDF6E3")
      "millennium" -> MarkPalette("#137CC4", "#333333", "#FFFFFF")
      else -> null
    }
    if (marks != null) return marks
    val palette = ThemeCatalog.forId(id)
      ?: return MarkPalette("#007C72", "#1B2A27", "#FFFFFF")
    return MarkPalette(
      hex(palette.color("accent")),
      hex(palette.color("ink")),
      hex(palette.color("canvas")),
    )
  }

  private fun hex(color: androidx.compose.ui.graphics.Color): String =
    "#%06X".format(color.toArgb() and 0xFFFFFF)


  override fun onDestroy() {
    browseExecutor.shutdownNow()
    controllerFuture?.let { MediaController.releaseFuture(it) }
    controllerFuture = null
    controller = null
    super.onDestroy()
  }
}
