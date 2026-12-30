package com.leaktechnologies.eternal.playback

import android.content.Context
import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.UnstableApi
import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.CatalogCache
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.OfflineLibraryStore
import com.leaktechnologies.eternal.data.RecentPlayStore
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.ui.main.CatalogAlbum
import com.leaktechnologies.eternal.ui.main.CatalogArtist
import com.leaktechnologies.eternal.ui.main.catalogAlbums
import com.leaktechnologies.eternal.ui.main.ownedArtistAlbums
import com.leaktechnologies.eternal.ui.main.catalogArtists
import com.leaktechnologies.eternal.ui.main.displayAlbumArtist
import com.leaktechnologies.eternal.ui.main.displayArtist
import java.io.File

/**
 * The car's read-only view of the same host-scoped catalog the phone uses.
 *
 * Browsing is deliberately independent of Compose and of the activity. The
 * service can answer Android Auto while the phone UI is closed, using the last
 * synchronized catalog plus app-owned offline imports. A catalog that cannot be
 * loaded produces an empty library, not a permission error.
 */
/** Synthetic "play this container" rows and the ids they address. */
internal object CarMediaIds {
  const val PLAY_PREFIX = "play:"

  fun playId(containerId: String): String = PLAY_PREFIX + containerId

  fun playTarget(mediaId: String): String = mediaId.removePrefix(PLAY_PREFIX)
}

internal fun itemHasPlayableUri(item: MediaItem): Boolean =
  item.localConfiguration?.uri != null

internal fun queueNeedsCatalogResolution(hasPlayableUri: List<Boolean>): Boolean =
  hasPlayableUri.any { !it }

internal class CarMediaLibrary(private val context: Context) {
  private val client = SyncClient { ConnectionStore(context).load()?.tlsPin }
  private var cached: Snapshot? = null
  private var cachedAt = 0L

  private class Snapshot(
    val host: String,
    val catalog: Catalog,
  ) {
    val albums: List<CatalogAlbum> by lazy { catalogAlbums(catalog.tracks) }
    val artists: List<CatalogArtist> by lazy { catalogArtists(catalog.tracks) }
  }

  @Synchronized
  private fun snapshot(): Snapshot {
    val now = System.currentTimeMillis()
    cached?.takeIf { now - cachedAt < CACHE_MS }?.let { return it }
    val session = ConnectionStore(context).load()
    val remote = session?.let {
      CatalogCache(File(context.noBackupFilesDir, "last-catalog.json")).load(it.host)
    }
    val local = OfflineLibraryStore(context).tracks()
    val base = remote ?: Catalog("Eternal", SyncClient.PROTOCOL, "1", 0, "", emptyList())
    val tracks = base.tracks.filter { it.localUri == null } + local
    val catalog = base.copy(tracks = tracks)
    return Snapshot(
      host = session?.lastGood ?: session?.host.orEmpty(),
      catalog = catalog,
    ).also {
      cached = it
      cachedAt = now
    }
  }

  fun rootItem(): MediaItem =
    folder(
      id = ROOT_ID,
      title = "Eternal",
      subtitle = "Music",
      mediaType = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED,
      folderType = MediaMetadata.FOLDER_TYPE_MIXED,
      playable = false,
    )

  fun item(mediaId: String): MediaItem? {
    val snap = snapshot()
    return when {
      mediaId == ROOT_ID -> rootItem()
      mediaId == SONGS_ID -> songsFolder(snap)
      mediaId == RECENT_ID -> recentFolder(snap)
      mediaId == ALBUMS_ID -> albumsFolder(snap)
      mediaId == ARTISTS_ID -> artistsFolder(snap)
      mediaId == PLAYLISTS_ID -> playlistsFolder(snap)
      mediaId.startsWith(ALBUM_PREFIX) -> {
        val key = mediaId.removePrefix(ALBUM_PREFIX)
        snap.albums.firstOrNull { it.key.stableId == key }?.let { albumItem(it, snap.host) }
      }
      mediaId.startsWith(ARTIST_PREFIX) -> {
        val key = mediaId.removePrefix(ARTIST_PREFIX)
        snap.artists.firstOrNull { it.key == key }?.let { artistItem(it, snap.host) }
      }
      mediaId.startsWith(PLAYLIST_PREFIX) -> {
        val id = mediaId.removePrefix(PLAYLIST_PREFIX)
        snap.catalog.playlists.firstOrNull { it.id == id }?.let { playlistItem(it, snap) }
      }
      mediaId.startsWith(CarMediaIds.PLAY_PREFIX) ->
        playItemFor(mediaId.removePrefix(CarMediaIds.PLAY_PREFIX), snap)
      else -> snap.catalog.tracks.firstOrNull { it.id == mediaId }?.let { trackItem(it, snap.host) }
    }
  }

  fun children(mediaId: String): List<MediaItem> {
    val snap = snapshot()
    return when {
      mediaId == ROOT_ID -> buildList {
        // Keep the three library categories as the primary car tabs. Songs and
        // the profile history belong behind More, where the host places
        // secondary folders.
        add(albumsFolder(snap))
        add(artistsFolder(snap))
        add(playlistsFolder(snap))
        add(songsFolder(snap))
        if (recentTracks(snap).isNotEmpty()) add(recentFolder(snap))
      }
      mediaId == SONGS_ID -> snap.catalog.tracks.map { trackItem(it, snap.host) }
      mediaId == RECENT_ID -> recentTracks(snap).map { trackItem(it, snap.host) }
      mediaId == ALBUMS_ID -> snap.albums.map { albumItem(it, snap.host) }
      mediaId == ARTISTS_ID -> snap.artists.map { artistItem(it, snap.host) }
      mediaId == PLAYLISTS_ID -> snap.catalog.playlists.map { playlistItem(it, snap) }
      mediaId.startsWith(ALBUM_PREFIX) -> buildList {
        playItemFor(mediaId, snap)?.let { add(it) }
        val key = mediaId.removePrefix(ALBUM_PREFIX)
        snap.albums.firstOrNull { it.key.stableId == key }
          ?.tracks.orEmpty().mapTo(this) { trackItem(it, snap.host) }
      }
      mediaId.startsWith(ARTIST_PREFIX) -> buildList {
        playItemFor(mediaId, snap)?.let { add(it) }
        val key = mediaId.removePrefix(ARTIST_PREFIX)
        snap.artists.firstOrNull { it.key == key }
          ?.tracks.orEmpty()
          .let { catalogAlbums(it) }
          .mapTo(this) { albumItem(it, snap.host) }
      }
      mediaId.startsWith(PLAYLIST_PREFIX) -> buildList {
        playItemFor(mediaId, snap)?.let { add(it) }
        val id = mediaId.removePrefix(PLAYLIST_PREFIX)
        val byId = snap.catalog.tracks.associateBy { it.id }
        snap.catalog.playlists.firstOrNull { it.id == id }
          ?.trackIds.orEmpty()
          .mapNotNull(byId::get)
          .mapTo(this) { trackItem(it, snap.host) }
      }
      else -> emptyList()
    }
  }

  /**
   * Resolve a browsable container or a bare track ID into playable queue items.
   * Items that already carry a URI come from the phone/TV UI and are left
   * alone. Do not load or group the catalog when every item is already
   * playable: this callback runs on the session main thread, and grouping a
   * cold catalog here delayed playback and the exposed lava view by seconds.
   */
  fun playableItems(items: List<MediaItem>): List<MediaItem> {
    if (!queueNeedsCatalogResolution(items.map(::itemHasPlayableUri))) return items
    val snap = snapshot()
    return items.flatMap { item ->
      if (itemHasPlayableUri(item)) listOf(item) else {
        val id = CarMediaIds.playTarget(item.mediaId)
        when {
          id.startsWith(ALBUM_PREFIX) -> {
            val key = id.removePrefix(ALBUM_PREFIX)
            snap.albums.firstOrNull { it.key.stableId == key }?.tracks.orEmpty()
              .map { trackItem(it, snap.host) }
          }
          id.startsWith(ARTIST_PREFIX) -> {
            val key = id.removePrefix(ARTIST_PREFIX)
            snap.artists.firstOrNull { it.key == key }?.tracks.orEmpty()
              .map { trackItem(it, snap.host) }
          }
          id.startsWith(PLAYLIST_PREFIX) -> {
            val playlist = id.removePrefix(PLAYLIST_PREFIX)
            val byId = snap.catalog.tracks.associateBy { it.id }
            snap.catalog.playlists.firstOrNull { it.id == playlist }?.trackIds.orEmpty()
              .mapNotNull(byId::get)
              .map { trackItem(it, snap.host) }
          }
          id == RECENT_ID -> recentTracks(snap).map { trackItem(it, snap.host) }
          id == SONGS_ID || id == ROOT_ID || id == ALBUMS_ID ||
            id == ARTISTS_ID || id == PLAYLISTS_ID -> snap.catalog.tracks
              .map { trackItem(it, snap.host) }
          else -> snap.catalog.tracks.firstOrNull { it.id == id }
            ?.let { listOf(trackItem(it, snap.host)) }
            .orEmpty()
        }
      }
    }
  }

  fun search(query: String): List<MediaItem> {
    val needle = query.trim()
    if (needle.isBlank()) return emptyList()
    val snap = snapshot()
    val tracks = snap.catalog.tracks.asSequence()
      .filter {
        it.title.contains(needle, ignoreCase = true) ||
          it.artist.contains(needle, ignoreCase = true) ||
          it.album.contains(needle, ignoreCase = true)
      }
      .take(40)
      .map { trackItem(it, snap.host) }
      .toList()
    val albums = snap.albums.asSequence()
      .filter {
        it.title.contains(needle, ignoreCase = true) ||
          it.artist.contains(needle, ignoreCase = true)
      }
      .take(20)
      .map { albumItem(it, snap.host) }
      .toList()
    val artists = snap.artists.asSequence()
      .filter { it.name.contains(needle, ignoreCase = true) }
      .take(20)
      .map { artistItem(it, snap.host) }
      .toList()
    return tracks + albums + artists
  }

  private fun songsFolder(snap: Snapshot): MediaItem =
    folder(
      id = SONGS_ID,
      title = "Songs",
      subtitle = count(snap.catalog.tracks.size, "song"),
      mediaType = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED,
      folderType = MediaMetadata.FOLDER_TYPE_TITLES,
      playable = false,
      artwork = snap.catalog.tracks.firstOrNull()?.let { artworkUri(it, 320) },
    )

  private fun recentTracks(snap: Snapshot): List<CatalogTrack> {
    val byId = snap.catalog.tracks.associateBy { it.id }
    return RecentPlayStore(File(context.noBackupFilesDir, "recent-plays.json"))
      .load()
      .asSequence()
      .filter {
        it.host == RecentPlayStore.LOCAL_HOST ||
          (snap.host.isNotBlank() && it.host == snap.host)
      }
      .mapNotNull { byId[it.track.id] }
      .distinctBy { it.id }
      .take(20)
      .toList()
  }

  private fun recentFolder(snap: Snapshot): MediaItem {
    val recent = recentTracks(snap)
    return folder(
      id = RECENT_ID,
      title = "Recently played",
      subtitle = if (recent.isEmpty()) "No recent plays" else count(recent.size, "recent song"),
      mediaType = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED,
      folderType = MediaMetadata.FOLDER_TYPE_TITLES,
      playable = false,
      artwork = recent.firstOrNull()?.let { artworkUri(it, 320) },
    )
  }

  private fun albumsFolder(snap: Snapshot): MediaItem =
    folder(
      id = ALBUMS_ID,
      title = "Albums",
      subtitle = count(snap.albums.size, "album"),
      mediaType = MediaMetadata.MEDIA_TYPE_FOLDER_ALBUMS,
      folderType = MediaMetadata.FOLDER_TYPE_ALBUMS,
      playable = false,
      artwork = snap.albums.firstOrNull()?.tracks?.firstOrNull()?.let { artworkUri(it, 320) },
    )

  private fun artistsFolder(snap: Snapshot): MediaItem =
    folder(
      id = ARTISTS_ID,
      title = "Artists",
      subtitle = count(snap.artists.size, "artist"),
      mediaType = MediaMetadata.MEDIA_TYPE_FOLDER_ARTISTS,
      folderType = MediaMetadata.FOLDER_TYPE_ARTISTS,
      playable = false,
      artwork = snap.artists.firstOrNull()?.tracks?.firstOrNull()?.let { artworkUri(it, 320) },
    )

  private fun playlistsFolder(snap: Snapshot): MediaItem =
    folder(
      id = PLAYLISTS_ID,
      title = "Playlists",
      subtitle = count(snap.catalog.playlists.size, "playlist"),
      mediaType = MediaMetadata.MEDIA_TYPE_FOLDER_PLAYLISTS,
      folderType = MediaMetadata.FOLDER_TYPE_PLAYLISTS,
      playable = false,
      artwork = snap.catalog.playlists.firstOrNull()?.coverTrackId
        ?.let { id -> snap.catalog.tracks.firstOrNull { it.id == id } }
        ?.let { artworkUri(it, 320) },
    )

  private fun albumItem(album: CatalogAlbum, host: String): MediaItem =
    MediaItem.Builder()
      .setMediaId(ALBUM_PREFIX + album.key.stableId)
      .setMediaMetadata(
        MediaMetadata.Builder()
          .setTitle(album.title)
          .setArtist(album.artist)
          .setAlbumTitle(album.title)
          .setIsBrowsable(true)
          // Browsable only: the host opens the album, and the explicit play
          // row inside it starts the queue. A playable container made the car
          // start the first song when the artist or album was selected.
          .setIsPlayable(false)
          .setMediaType(MediaMetadata.MEDIA_TYPE_ALBUM)
          .setArtworkUri(album.tracks.firstOrNull()?.let { artworkUri(it, 320) })
          .build()
      )
      .build()

  private fun artistItem(artist: CatalogArtist, host: String): MediaItem =
    MediaItem.Builder()
      .setMediaId(ARTIST_PREFIX + artist.key)
      .setMediaMetadata(
        MediaMetadata.Builder()
          .setTitle(artist.name)
          .setIsBrowsable(true)
          .setIsPlayable(false)
          .setMediaType(MediaMetadata.MEDIA_TYPE_ARTIST)
          .setArtworkUri(artist.tracks.firstOrNull()?.let { artworkUri(it, 320) })
          .build()
      )
      .build()

  private fun playlistItem(playlist: CatalogPlaylist, snap: Snapshot): MediaItem {
    val cover = playlist.coverTrackId?.let { id -> snap.catalog.tracks.firstOrNull { it.id == id } }
      ?: playlist.trackIds.firstOrNull()?.let { id -> snap.catalog.tracks.firstOrNull { it.id == id } }
    return MediaItem.Builder()
      .setMediaId(PLAYLIST_PREFIX + playlist.id)
      .setMediaMetadata(
        MediaMetadata.Builder()
          .setTitle(playlist.name)
          .setSubtitle(count(playlist.trackIds.size, "song"))
          .setIsBrowsable(true)
          .setIsPlayable(false)
          .setMediaType(MediaMetadata.MEDIA_TYPE_PLAYLIST)
          .setArtworkUri(cover?.let { artworkUri(it, 320) })
          .build()
      )
      .build()
  }

  @androidx.annotation.OptIn(UnstableApi::class)
  private fun trackItem(track: CatalogTrack, host: String): MediaItem =
    MediaItem.Builder()
      .setMediaId(track.id)
      .setUri(track.localUri ?: "${client.streamUrl(host, track.id)}?quality=original")
      .setMediaMetadata(
        MediaMetadata.Builder()
          .setTitle(track.title)
          .setArtist(displayArtist(track))
          .setAlbumTitle(track.album)
          .setAlbumArtist(displayAlbumArtist(track))
          .setDurationMs(track.durationMs)
          .setTrackNumber(track.trackNumber)
          .setDiscNumber(track.discNumber)
          .setIsBrowsable(false)
          .setIsPlayable(true)
          .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
          .setArtworkUri(artworkUri(track, 160))
          .build()
      )
      .build()

  private fun folder(
    id: String,
    title: String,
    subtitle: String,
    mediaType: Int,
    folderType: Int,
    playable: Boolean,
    artwork: Uri? = null,
  ): MediaItem =
    MediaItem.Builder()
      .setMediaId(id)
      .setMediaMetadata(
        MediaMetadata.Builder()
          .setTitle(title)
          .setSubtitle(subtitle)
          .setIsBrowsable(true)
          .setIsPlayable(playable)
          .setMediaType(mediaType)
          .setFolderType(folderType)
          .setArtworkUri(artwork)
          .build()
      )
      .build()

  /**
   * The car resolves this URI through [CarArtworkProvider], which fetches with
   * the app's own credentials. The bearer token never appears in a car URI and
   * the car does not need to read an app-private file.
   */
  private fun artworkUri(track: CatalogTrack, width: Int): Uri =
    CarArtworkRequest.uri(context, track.id, width)

  /** A browse-tree play row for a container, resolved by [playableItems]. */
  private fun playItemFor(containerId: String, snap: Snapshot): MediaItem? {
    val title: String
    val detail: String?
    val cover: CatalogTrack?
    when {
      containerId.startsWith(ALBUM_PREFIX) -> {
        val key = containerId.removePrefix(ALBUM_PREFIX)
        val album = snap.albums.firstOrNull { it.key.stableId == key } ?: return null
        title = "Play album"
        detail = album.artist
        cover = album.tracks.firstOrNull()
      }
      containerId.startsWith(ARTIST_PREFIX) -> {
        val key = containerId.removePrefix(ARTIST_PREFIX)
        val artist = snap.artists.firstOrNull { it.key == key } ?: return null
        title = "Play artist"
        detail = count(artist.tracks.size, "song")
        cover = artist.tracks.firstOrNull()
      }
      containerId.startsWith(PLAYLIST_PREFIX) -> {
        val id = containerId.removePrefix(PLAYLIST_PREFIX)
        val playlist = snap.catalog.playlists.firstOrNull { it.id == id } ?: return null
        title = "Play playlist"
        detail = count(playlist.trackIds.size, "song")
        val byId = snap.catalog.tracks.associateBy { it.id }
        cover = playlist.trackIds.firstNotNullOfOrNull(byId::get)
      }
      containerId == RECENT_ID -> {
        title = "Play recently played"
        detail = count(recentTracks(snap).size, "song")
        cover = recentTracks(snap).firstOrNull()
      }
      containerId == SONGS_ID || containerId == ROOT_ID ||
        containerId == ALBUMS_ID || containerId == ARTISTS_ID ||
        containerId == PLAYLISTS_ID -> {
        title = "Play all"
        detail = count(snap.catalog.tracks.size, "song")
        cover = snap.catalog.tracks.firstOrNull()
      }
      else -> return null
    }
    return MediaItem.Builder()
      .setMediaId(CarMediaIds.playId(containerId))
      .setMediaMetadata(
        MediaMetadata.Builder()
          .setTitle(title)
          .setSubtitle(detail ?: "")
          .setIsBrowsable(false)
          .setIsPlayable(true)
          .setMediaType(MediaMetadata.MEDIA_TYPE_PLAYLIST)
          .setArtworkUri(cover?.let { artworkUri(it, 320) })
          .build()
      )
      .build()
  }

  /** Car templates use bitmaps, so the host never needs the host bearer token. */
  fun artworkBytes(track: CatalogTrack, width: Int = 160): ByteArray? {
    track.localArtworkUri?.let { uri ->
      val path = runCatching { Uri.parse(uri).path }.getOrNull() ?: return null
      return runCatching { File(path).readBytes() }.getOrNull()
    }
    if (track.localUri != null) return null
    val session = ConnectionStore(context).load() ?: return null
    val host = session.lastGood ?: session.host
    if (host.isBlank()) return null
    return runCatching {
      client.artwork(host, session.token, track.id, width)
    }.getOrNull()
  }

  /** Provider entry point: one track's artwork, already sized for the car. */
  fun artworkBytesById(trackId: String, width: Int): ByteArray? =
    snapshot().catalog.tracks.firstOrNull { it.id == trackId }?.let {
      artworkBytes(it, width)
    }

  fun albums(): List<CatalogAlbum> = snapshot().albums

  fun artists(): List<CatalogArtist> = snapshot().artists

  fun playlists(): List<CatalogPlaylist> = snapshot().catalog.playlists

  fun songs(): List<CatalogTrack> = snapshot().catalog.tracks

  fun recentlyPlayed(): List<CatalogTrack> = recentTracks(snapshot())

  fun albumTracks(album: CatalogAlbum): List<CatalogTrack> = album.tracks

  fun artistAlbums(artist: CatalogArtist): List<CatalogAlbum> = ownedArtistAlbums(artist.name, artist.tracks)

  fun playlistTracks(playlist: CatalogPlaylist): List<CatalogTrack> {
    val snap = snapshot()
    val byId = snap.catalog.tracks.associateBy { it.id }
    return playlist.trackIds.mapNotNull(byId::get)
  }

  fun playableTracks(tracks: List<CatalogTrack>): List<MediaItem> {
    val host = snapshot().host
    return tracks.map { trackItem(it, host) }
  }

  private fun count(value: Int, singular: String): String =
    if (value == 1) "1 $singular" else "$value ${singular}s"

  companion object {
    const val ROOT_ID = "eternal-root"
    const val SONGS_ID = "eternal-songs"
    const val RECENT_ID = "eternal-recent"
    const val ALBUMS_ID = "eternal-albums"
    const val ARTISTS_ID = "eternal-artists"
    const val PLAYLISTS_ID = "eternal-playlists"
    private const val ALBUM_PREFIX = "album:"
    private const val ARTIST_PREFIX = "artist:"
    private const val PLAYLIST_PREFIX = "playlist:"
    private const val CACHE_MS = 30_000L
  }
}
