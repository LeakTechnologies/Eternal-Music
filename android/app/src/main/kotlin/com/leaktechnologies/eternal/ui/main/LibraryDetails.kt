package com.leaktechnologies.eternal.ui.main

import android.content.res.Configuration
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.R
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun PlaylistDetail(
  playlist: CatalogPlaylist,
  tracks: List<CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  currentId: String?,
  onBack: () -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit,
  onShuffle: (List<CatalogTrack>) -> Unit,
  onContext: (CatalogTrack) -> Unit,
  onAddSongs: () -> Unit,
  onDownload: (() -> Unit)? = null,
  modifier: Modifier = Modifier,
) {
  val first = tracks.firstOrNull()
  val autoDownload = playlist.id in LocalAutoDownloadPlaylists.current
  val setAutoDownload = LocalSetAutoDownload.current
  val localIds = remember(tracks) {
    tracks.filter { it.localUri != null }.mapTo(mutableSetOf()) { it.id }
  }
  val activeDownload = LocalActiveDownloadTrack.current
  Column(modifier) {
    DetailBar("Playlist", onBack)
    LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 24.dp)) {
      item(key = "playlist-header") {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
          Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            if (first != null) {
              ArtworkSurface(
                client, host, token, first.id, 112.dp,
                RoundedCornerShape(10.dp), first.localUri,
              )
            } else {
              Box(
                Modifier.size(112.dp).background(
                  MaterialTheme.colorScheme.surfaceVariant,
                  RoundedCornerShape(10.dp),
                ),
                contentAlignment = Alignment.Center,
              ) {
                Icon(Icons.Filled.QueueMusic, contentDescription = null)
              }
            }
            Column(Modifier.weight(1f)) {
              Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                  playlist.name,
                  style = MaterialTheme.typography.titleLarge,
                  color = MaterialTheme.colorScheme.onSurface,
                  maxLines = 3,
                  overflow = TextOverflow.Ellipsis,
                  modifier = Modifier.weight(1f),
                )
                if (tracks.isNotEmpty()) {
                  CollectionDownloadIcon(
                    collectionDownloadState(
                      tracks.map { it.id },
                      localIds,
                      activeDownload,
                      autoDownload = autoDownload,
                    ),
                    Modifier.padding(start = 6.dp),
                    allDownloaded = tracks.all { it.id in localIds },
                  )
                }
              }
              Text(
                (if (playlist.pinned) "Pinned \u00b7 " else "") + when {
                  playlist.localOnly -> "Downloaded on this device"
                  playlist.smart -> "Smart playlist"
                  else -> songCount(tracks.size)
                },
                color = MaterialTheme.colorScheme.secondary,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = 4.dp),
              )
            }
          }
          if (tracks.isNotEmpty()) {
            CollectionActions(
              "playlist",
              { onPlay(tracks.first(), tracks) },
              { onShuffle(tracks) },
              compact = true,
            )
          }
          val showAdd = !playlist.smart && !playlist.localOnly
          val showDownload = !playlist.localOnly && (onDownload != null || autoDownload)
          if (showAdd || showDownload) {
            Row(
              Modifier.fillMaxWidth().padding(top = 4.dp),
              horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
              if (showAdd) {
                OutlinedButton(
                  onClick = onAddSongs,
                  modifier = Modifier.weight(1f).heightIn(min = 48.dp),
                ) { Text("Add songs") }
              }
              if (showDownload) {
                OutlinedButton(
                  onClick = { setAutoDownload(playlist.id, !autoDownload) },
                  modifier = Modifier.weight(1f).heightIn(min = 48.dp),
                ) {
                  Icon(
                    if (autoDownload) Icons.Filled.Sync else Icons.Filled.Download,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                  )
                  Spacer(Modifier.width(6.dp))
                  Text(if (autoDownload) "Auto-download on" else "Download all")
                }
              }
            }
          }
        }
      }
      if (tracks.isEmpty()) {
        item(key = "empty") {
          Text(
            "This playlist is empty. Add songs to fill it.",
            Modifier.padding(horizontal = 24.dp, vertical = 16.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
        }
      } else {
        items(tracks, key = { it.id }) { track ->
          CollectionSong(
            track,
            track.id == currentId,
            listOf(displayArtist(track), track.album).filter { it.isNotBlank() }.joinToString(" \u00b7 "),
            onClick = { onPlay(track, tracks) },
            onContext = onContext,
            leadingNumber = null,
          )
        }
      }
    }
  }
}

/** The artwork accent inherited by album controls and metadata. */
internal val LocalArtworkAccent = staticCompositionLocalOf<Color?> { null }

/** The selected-row fill inherited from the page artwork. */
internal val LocalArtworkSelection = staticCompositionLocalOf<Color?> { null }

/** Ink with sufficient contrast against [LocalArtworkSelection]. */
internal val LocalArtworkSelectionInk = staticCompositionLocalOf<Color?> { null }

/**
 * Album detail uses the same artwork-derived backdrop as the full player:
 * a softly blurred cover, a vibrant-to-muted gradient and the shared grain.
 * The accent is also supplied to the play action, metadata and selected rows
 * so the whole page follows the sleeve rather than the global theme.
 */
@Composable
private fun AlbumArtworkBackdrop(
  art: ImageBitmap?,
  content: @Composable BoxScope.() -> Unit,
) {
  val palette = rememberArtworkPalette(art)
  val background = MaterialTheme.colorScheme.background
  val fallbackSelection = MaterialTheme.colorScheme.primaryContainer
  val vibrant = remember(palette, background) { playerBackdrop(palette?.vibrant, background) }
  val muted = remember(palette, background) { playerBackdrop(palette?.muted, background) }
  val accent = readableAccent(
    palette?.vibrant?.blend(Color.White, 0.55f) ?: MaterialTheme.colorScheme.primary,
    background,
  )
  val selection = remember(palette, background, fallbackSelection) {
    palette?.vibrant?.blend(background, 0.42f) ?: fallbackSelection
  }
  val selectionInk = remember(selection) { controlInk(selection) }
  CompositionLocalProvider(
    LocalArtworkAccent provides accent,
    LocalArtworkSelection provides selection,
    LocalArtworkSelectionInk provides selectionInk,
  ) {
    Box(
      Modifier.fillMaxSize().clipToBounds().background(background)
        .paletteArtworkField(vibrant, muted, accent, background),
    ) {
      Box(
        Modifier.fillMaxSize().background(
          Brush.verticalGradient(
            listOf(Color.White.copy(alpha = 0.025f), Color.Transparent, Color.Transparent),
          ),
        ).frostedGrain(),
      )
      content()
    }
  }
}

/**
 * Artist profile pages use the portrait as their lava source. The scrim keeps
 * white text legible without flattening the profile-derived field.
 */
@Composable
private fun ArtistProfileBackdrop(
  art: ImageBitmap?,
  modifier: Modifier = Modifier,
  content: @Composable BoxScope.() -> Unit,
) {
  val palette = rememberArtworkPalette(art)
  val background = MaterialTheme.colorScheme.background
  val fallbackSelection = MaterialTheme.colorScheme.primaryContainer
  val vibrant = remember(palette, background) { playerBackdrop(palette?.vibrant, background) }
  val muted = remember(palette, background) { playerBackdrop(palette?.muted, background) }
  val accent = readableAccent(
    palette?.vibrant?.blend(Color.White, 0.55f) ?: MaterialTheme.colorScheme.primary,
    background,
  )
  val selection = remember(palette, background, fallbackSelection) {
    palette?.vibrant?.blend(background, 0.42f) ?: fallbackSelection
  }
  val selectionInk = remember(selection) { controlInk(selection) }
  CompositionLocalProvider(
    LocalArtworkAccent provides accent,
    LocalArtworkSelection provides selection,
    LocalArtworkSelectionInk provides selectionInk,
  ) {
    Box(modifier.fillMaxSize().background(background)) {
      AnimatedPlayerBackground(
        vibrant = vibrant,
        muted = muted,
        washVibrant = palette?.vibrant ?: vibrant,
        washMuted = palette?.light ?: palette?.muted ?: muted,
        accent = accent,
        background = background,
        active = true,
        colors = palette?.colors.orEmpty().take(8),
        neutral = palette?.neutral,
      )
      Box(
        Modifier.fillMaxSize().background(
          Brush.verticalGradient(
            listOf(Color.Black.copy(alpha = 0.12f), Color.Black.copy(alpha = 0.26f)),
          ),
        ),
      )
      content()
    }
  }
}

/**
 * Use the tagged release year when present. New imports sometimes have no year
 * tag; ask the already-cached MusicBrainz credits endpoint for the release date
 * so the album header can still place it beside the duration.
 */
@Composable
private fun rememberAlbumYear(
  tracks: List<CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  showAlbumYear: Boolean,
): Int? {
  val localYear = remember(tracks) { tracks.firstNotNullOfOrNull { it.year } }
  var resolved by remember(tracks, localYear) { mutableStateOf(localYear) }
  LaunchedEffect(tracks, localYear, showAlbumYear, host, token) {
    if (!showAlbumYear) {
      resolved = null
      return@LaunchedEffect
    }
    if (localYear != null) {
      resolved = localYear
      return@LaunchedEffect
    }
    val first = tracks.firstOrNull() ?: return@LaunchedEffect
    val reply = withContext(Dispatchers.IO) {
      runCatching { client.trackCredits(host, token, first.id) }.getOrNull()
    }
    resolved = reply?.releaseDate
      ?.trim()
      ?.take(4)
      ?.toIntOrNull()
  }
  return if (showAlbumYear) resolved else null
}

@Composable
internal fun AlbumDetail(album: List<CatalogTrack>, client: SyncClient, host: String, token: String,
  currentId: String?, onBack: () -> Unit, onShuffle: (List<CatalogTrack>) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit, modifier: Modifier = Modifier,
  showAlbumYear: Boolean = true,
  onOpenArtist: (String) -> Unit = {},
  onContext: (CatalogTrack) -> Unit = {},
  onAlbumContext: (List<CatalogTrack>) -> Unit = {}) {
  val tracks = remember(album) { albumOrder(album) }
  val first = tracks.firstOrNull()
  val art = first?.let { rememberArtwork(client, host, token, it.id, 1536, it.localUri) }
  val albumYear = rememberAlbumYear(tracks, client, host, token, showAlbumYear)
  val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
  var showArtwork by remember { mutableStateOf(false) }
  if (showArtwork && art != null) {
    ImageViewerDialog(
      image = art,
      title = first?.album?.trim().orEmpty().ifBlank { "Album artwork" },
      onDismiss = { showArtwork = false },
    )
  }
  if (landscape && first != null) {
    AlbumDetailLandscape(
      tracks = tracks,
      first = first,
      art = art,
      client = client,
      host = host,
      token = token,
      currentId = currentId,
      onBack = onBack,
      onShuffle = onShuffle,
      onPlay = onPlay,
      onOpenArtist = onOpenArtist,
      onContext = onContext,
      onAlbumContext = onAlbumContext,
      albumYear = albumYear,
      onOpenArtwork = { showArtwork = true },
      modifier = modifier,
    )
    return
  }
  AlbumArtworkBackdrop(art) {
    Column(modifier.fillMaxSize()) {
      DetailBar(
        "Album",
        onBack,
        onMore = { onAlbumContext(tracks) },
        moreDescription = "Album actions",
      )
      if (first == null) {
        Text("No songs in this album.", Modifier.padding(24.dp))
      } else {
        val discs = remember(tracks) { tracks.groupBy(::discNumber).toSortedMap() }
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 24.dp)) {
        item(key = "header") {
          // Compact portrait hero: the sleeve, identity and actions share one
          // row so the track list starts within the first viewport. Landscape
          // has its own side-by-side layout.
          Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 6.dp)) {
            Row(
              Modifier.fillMaxWidth(),
              horizontalArrangement = Arrangement.spacedBy(16.dp),
              verticalAlignment = Alignment.Top,
            ) {
              ArtworkSurface(
                client, host, token, first.id, 124.dp, RoundedCornerShape(10.dp), first.localUri,
                onClick = { showArtwork = true },
              )
              Column(Modifier.weight(1f)) {
                val albumTitle = first.album.trim().ifBlank { "Unknown album" }
                val localIds = tracks.filter { it.localUri != null }.mapTo(mutableSetOf()) { it.id }
                Row(verticalAlignment = Alignment.CenterVertically) {
                  Text(
                    albumTitle,
                    style = MaterialTheme.typography.titleLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                  )
                  CollectionDownloadIcon(
                    collectionDownloadState(
                      tracks.map { it.id },
                      localIds,
                      LocalActiveDownloadTrack.current,
                    ),
                    Modifier.padding(start = 6.dp),
                  )
                }
                AlbumFreshnessTags(tracks, Modifier.padding(top = 4.dp))
                val albumArtistLabel = displayAlbumArtist(first).ifBlank { "Unknown artist" }
                Text(
                  albumArtistLabel,
                  color = MaterialTheme.colorScheme.onSurface,
                  style = MaterialTheme.typography.titleSmall,
                  maxLines = 2,
                  overflow = TextOverflow.Ellipsis,
                  modifier = Modifier.padding(top = 4.dp)
                    .semantics { contentDescription = "View artist " + albumArtistLabel }
                    .clickable { onOpenArtist(primaryArtistName(first)) },
                )
                Text(
                  albumDetailMetadata(tracks, albumYear),
                  color = LocalArtworkAccent.current ?: MaterialTheme.colorScheme.secondary,
                  style = MaterialTheme.typography.bodySmall,
                  maxLines = 2,
                  overflow = TextOverflow.Ellipsis,
                  modifier = Modifier.padding(top = 4.dp),
                )
                val formats = tracks.map { it.format }.filter { it.isNotBlank() }.distinct().sorted()
                if (formats.isNotEmpty()) Text(
                  formats.joinToString(" \u00b7 "),
                  style = MaterialTheme.typography.labelSmall,
                  color = LocalArtworkAccent.current ?: MaterialTheme.colorScheme.primary,
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                  modifier = Modifier.padding(top = 4.dp),
                )
              }
            }
            CollectionActions("album", { onPlay(first, tracks) }, { onShuffle(tracks) })
          }
        }
        discs.forEach { (disc, group) ->
          if (discs.size > 1) item(key = "disc-$disc") {
            Text("Disc $disc", style = MaterialTheme.typography.titleSmall,
              modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 20.dp, bottom = 8.dp))
          }
          items(group, key = { it.id }) { track ->
            CollectionSong(track, currentId == track.id, displayArtist(track),
              onClick = { onPlay(track, tracks) }, onContext = onContext,
              leadingNumber = track.trackNumber)
          }
        }
      }
    }
  }
  }
}

@Composable
private fun AlbumDetailLandscape(
  tracks: List<CatalogTrack>,
  first: CatalogTrack,
  art: ImageBitmap?,
  client: SyncClient,
  host: String,
  token: String,
  currentId: String?,
  onBack: () -> Unit,
  onShuffle: (List<CatalogTrack>) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit,
  onOpenArtist: (String) -> Unit,
  onContext: (CatalogTrack) -> Unit = {},
  onAlbumContext: (List<CatalogTrack>) -> Unit = {},
  albumYear: Int? = null,
  onOpenArtwork: () -> Unit = {},
  modifier: Modifier = Modifier,
) {
  val discs = remember(tracks) { tracks.groupBy(::discNumber).toSortedMap() }
  val trackListTopPadding = when (tracks.size) {
    1 -> 64.dp
    2 -> 40.dp
    3 -> 20.dp
    else -> 0.dp
  }
  AlbumArtworkBackdrop(art) {
    Row(
      modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 8.dp),
      horizontalArrangement = Arrangement.spacedBy(20.dp),
    ) {
      BoxWithConstraints(Modifier.weight(0.38f).fillMaxHeight()) {
      val artSize = minOf(maxWidth, (maxHeight - 220.dp).coerceAtLeast(96.dp))
      Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
          IconButton(onClick = onBack) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
          }
          Text(
            "Album",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.weight(1f).clickable(onClick = onBack).padding(vertical = 8.dp),
          )
          IconButton(onClick = { onAlbumContext(tracks) }) {
            Icon(Icons.Filled.MoreVert, contentDescription = "Album actions")
          }
        }
        ArtworkSurface(
          client, host, token, first.id, artSize, RoundedCornerShape(12.dp), first.localUri,
          onClick = onOpenArtwork,
        )
        Text(
          first.album.trim().ifBlank { "Unknown album" },
          style = MaterialTheme.typography.headlineSmall,
          color = MaterialTheme.colorScheme.onSurface,
          textAlign = TextAlign.Center,
          maxLines = 2,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.padding(top = 10.dp),
        )
        AlbumFreshnessTags(tracks, Modifier.padding(top = 4.dp))
        val artistLabel = displayAlbumArtist(first).ifBlank { "Unknown artist" }
        Text(
          artistLabel,
          color = MaterialTheme.colorScheme.onSurface,
          style = MaterialTheme.typography.titleMedium,
          textAlign = TextAlign.Center,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.padding(top = 2.dp).clickable { onOpenArtist(primaryArtistName(first)) },
        )
        Text(
          albumDetailMetadata(tracks, albumYear),
          color = LocalArtworkAccent.current ?: MaterialTheme.colorScheme.secondary,
          style = MaterialTheme.typography.bodySmall,
          textAlign = TextAlign.Center,
          modifier = Modifier.padding(top = 2.dp),
        )
        CollectionActions("album", { onPlay(first, tracks) }, { onShuffle(tracks) })
      }
    }
    LazyColumn(
      Modifier.weight(0.62f).fillMaxHeight(),
      contentPadding = PaddingValues(top = trackListTopPadding, bottom = 16.dp),
    ) {
      discs.forEach { (disc, group) ->
        if (discs.size > 1) item(key = "disc-$disc") {
          Text(
            "Disc $disc",
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 4.dp),
          )
        }
        items(group, key = { it.id }) { track ->
          CollectionSong(
            track,
            currentId == track.id,
            displayArtist(track),
            onClick = { onPlay(track, tracks) },
            onContext = onContext,
            leadingNumber = track.trackNumber,
          )
        }
      }
    }
    }
  }
}

private fun orderAlbumAppearances(
  appearances: List<ArtistAlbumAppearance>,
  sort: AlbumSortOption,
  descending: Boolean,
  selectedGenres: Set<String>,
  selectedDecades: Set<Int>,
  ratingMin: Int,
): List<ArtistAlbumAppearance> {
  val filtered = appearances.filter {
    albumMatchesFilters(it.album, selectedGenres, selectedDecades, ratingMin)
  }
  if (filtered.isEmpty()) return emptyList()
  val byId = filtered.associateBy { it.album.key.stableId }
  return orderAlbumLibrary(filtered.map { it.album }, "", sort, descending)
    .mapNotNull { byId[it.key.stableId] }
}

@Composable
internal fun ArtistDetail(artist: String, tracks: List<CatalogTrack>, client: SyncClient, host: String,
  token: String, currentId: String?, onBack: () -> Unit, onOpenAlbum: (List<CatalogTrack>) -> Unit,
  onShuffle: (List<CatalogTrack>) -> Unit, onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit,
  onOpenArtist: (String) -> Unit = {},
  onContext: (CatalogTrack) -> Unit = {},
  onAlbumContext: (List<CatalogTrack>) -> Unit = {},
  contextMenuOpen: Boolean = false,
  creditedTracks: List<CatalogTrack> = emptyList(),
  knownArtistKeys: Set<String> = emptySet(),
  libraryTracks: List<CatalogTrack> = emptyList(),
  modifier: Modifier = Modifier) {
  val ordered = remember(tracks) { tracks.sortedWith(compareBy<CatalogTrack> { catalogName(it.title) }.thenBy { it.id }) }
  val library = if (libraryTracks.isNotEmpty()) libraryTracks else tracks
  val collections = remember(artist, library) { artistAlbumCollections(artist, library) }
  val albums = collections.owned
  val collaborations = collections.collaborations
  val appearsOn = collections.appearsOn
  val localIds = remember(tracks) {
    tracks.filter { it.localUri != null }.mapTo(mutableSetOf()) { it.id }
  }
  val activeDownload = LocalActiveDownloadTrack.current
  var tab by rememberSaveable(artist, tracks.size) { mutableStateOf(if (tracks.size <= 1) 1 else 0) }
  val context = LocalContext.current
  val imageScope = rememberCoroutineScope()
  var artistImageError by remember(artist) { mutableStateOf<String?>(null) }
  val pickArtistImage = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
    if (uri != null) {
      imageScope.launch {
        val saved = ArtistImageStore.save(context, artist, uri)
        if (saved) {
          artistImageError = null
          val uploaded = withContext(Dispatchers.IO) {
            val bytes = ArtistImageStore.bytes(context, artist)
            if (bytes == null || host.isBlank() || token.isBlank()) {
              false
            } else {
              runCatching { client.uploadArtistPortrait(host, token, artist, bytes) }.isSuccess
            }
          }
          if (uploaded) {
            ArtistImageStore.markUploaded(context, artist)
          } else {
            artistImageError = "Saved on this phone; the desktop could not store it yet."
          }
        } else {
          artistImageError = "Could not use that image."
        }
      }
    }
  }
  LaunchedEffect(artist, host, token) {
    if (host.isBlank() || token.isBlank()) return@LaunchedEffect
    while (withContext(Dispatchers.IO) { ArtistImageStore.needsUpload(context, artist) }) {
      val uploaded = withContext(Dispatchers.IO) {
        val bytes = ArtistImageStore.bytes(context, artist)
        if (bytes == null) {
          ArtistImageStore.clearPendingUpload(context, artist)
          false
        } else {
          runCatching { client.uploadArtistPortrait(host, token, artist, bytes) }.isSuccess
        }
      }
      if (uploaded) {
        ArtistImageStore.markUploaded(context, artist)
        artistImageError = null
        break
      }
      delay(30_000)
    }
  }
  val activeTab = tab
  val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
  val portrait = rememberArtistPortrait(client, host, token, artist, 512, cachedOnly = false)
  var showPortrait by remember(artist) { mutableStateOf(false) }
  val viewerPortrait = if (showPortrait) {
    rememberArtistPortrait(client, host, token, artist, 1024, cachedOnly = false)
  } else {
    null
  }
  val viewerImage = viewerPortrait ?: portrait
  if (showPortrait && viewerImage != null) {
    ImageViewerDialog(
      image = viewerImage,
      title = artist,
      onDismiss = { showPortrait = false },
    )
  }
  val detailState = rememberLazyListState()
  val detailScope = rememberCoroutineScope()
  var detailScrolling by remember { mutableStateOf(false) }
  LaunchedEffect(detailState) {
    snapshotFlow { detailState.isScrollInProgress }.collect { detailScrolling = it }
  }
  var albumSortName by rememberSaveable(artist) { mutableStateOf(AlbumSortOption.Album.name) }
  var albumDescending by rememberSaveable(artist) { mutableStateOf(false) }
  var selectedGenres by remember(artist) { mutableStateOf(emptySet<String>()) }
  var selectedDecades by remember(artist) { mutableStateOf(emptySet<Int>()) }
  var albumRatingMin by remember(artist) { mutableStateOf(0) }
  var albumOrderSheet by remember(artist) { mutableStateOf(false) }
  val albumSort = AlbumSortOption.fromName(albumSortName)
  val albumFilterCount = selectedGenres.size + selectedDecades.size + if (albumRatingMin > 0) 1 else 0
  val albumSortLabel = albumSort.label + if (albumDescending) " \u2193" else " \u2191"
  val filterTracks = remember(albums, collaborations, appearsOn) {
    (albums + collaborations.map { it.album } + appearsOn.map { it.album }).flatMap { it.tracks }
  }
  val filterGenres = remember(filterTracks) { albumFilterGenres(filterTracks) }
  val filterDecades = remember(filterTracks) { albumFilterDecades(filterTracks) }
  val shownAlbums = remember(albums, albumSort, albumDescending, selectedGenres, selectedDecades, albumRatingMin) {
    orderAlbumLibrary(
      albums.filter { albumMatchesFilters(it, selectedGenres, selectedDecades, albumRatingMin) },
      "", albumSort, albumDescending,
    )
  }
  val shownCollaborations = remember(collaborations, albumSort, albumDescending, selectedGenres, selectedDecades, albumRatingMin) {
    orderAlbumAppearances(collaborations, albumSort, albumDescending, selectedGenres, selectedDecades, albumRatingMin)
  }
  val shownAppearsOn = remember(appearsOn, albumSort, albumDescending, selectedGenres, selectedDecades, albumRatingMin) {
    orderAlbumAppearances(appearsOn, albumSort, albumDescending, selectedGenres, selectedDecades, albumRatingMin)
  }
  val hasAnyArtistAlbums = albums.isNotEmpty() || collaborations.isNotEmpty() || appearsOn.isNotEmpty()
  val albumAlphabetical = albumSort == AlbumSortOption.Album
  val albumSections = remember(shownAlbums, albumAlphabetical) {
    if (albumAlphabetical) buildAlphabetSections(shownAlbums) { it.title }
    else listOf(AlphabetSection("all", "", 0, shownAlbums))
  }
  val songSections = remember(ordered) { buildAlphabetSections(ordered) { it.title } }
  val railSections = when (activeTab) {
    0 -> if (albumAlphabetical) albumSections else emptyList()
    1 -> songSections
    else -> emptyList()
  }
  val railStarts = remember(railSections, activeTab, hasAnyArtistAlbums) {
    val starts = mutableMapOf<String, Int>()
    var index = if (activeTab == 0 && hasAnyArtistAlbums) 3 else 2
    railSections.forEach { section ->
      starts[section.key] = index
      index += 1 + section.items.size
    }
    starts
  }
  val albumFilterSheet: @Composable () -> Unit = {
    AlbumOrderFilterSheet(
      sort = albumSort,
      descending = albumDescending,
      genres = filterGenres,
      selectedGenres = selectedGenres,
      decades = filterDecades,
      selectedDecades = selectedDecades,
      ratingMin = albumRatingMin,
      onSort = {
        albumSortName = it.name
        if (it == AlbumSortOption.Rating) albumDescending = true
      },
      onDescending = { albumDescending = it },
      onGenre = { genre ->
        selectedGenres = if (selectedGenres.any { selected -> selected.equals(genre, true) }) {
          selectedGenres.filterNot { selected -> selected.equals(genre, true) }.toSet()
        } else {
          selectedGenres + genre
        }
      },
      onDecade = { decade ->
        selectedDecades = if (decade in selectedDecades) selectedDecades - decade
        else selectedDecades + decade
      },
      onRating = { albumRatingMin = it },
      onClear = {
        selectedGenres = emptySet()
        selectedDecades = emptySet()
        albumRatingMin = 0
      },
      onDismiss = { albumOrderSheet = false },
      sortOptions = ArtistAlbumSortOptions,
    )
  }
  val tabCount = 3
  val tabSwipe = rememberHorizontalNavigationSwipe(
    onPrevious = { tab = (activeTab - 1).coerceAtLeast(0) },
    onNext = { tab = (activeTab + 1).coerceAtMost(tabCount - 1) },
    tag = "artist-detail-tab-swipe",
  )
  if (landscape) {
    ArtistProfileBackdrop(portrait, modifier) {
      ArtistDetailLandscape(
        artist = artist,
        ordered = ordered,
        albums = albums,
        collaborations = collaborations,
        appearsOn = appearsOn,
        displayAlbums = shownAlbums,
        displayCollaborations = shownCollaborations,
        displayAppearsOn = shownAppearsOn,
        albumSortLabel = albumSortLabel,
        albumFilterCount = albumFilterCount,
        onAlbumSort = { albumOrderSheet = true },
        onAlbumFilter = { albumOrderSheet = true },
        client = client,
        host = host,
        token = token,
        currentId = currentId,
        onBack = onBack,
        onOpenAlbum = onOpenAlbum,
        onShuffle = onShuffle,
        onPlay = onPlay,
        onOpenArtist = onOpenArtist,
        onContext = onContext,
        onAlbumContext = onAlbumContext,
        creditedTracks = creditedTracks,
        knownArtistKeys = knownArtistKeys,
        tab = tab,
        activeTab = activeTab,
        onTab = { tab = it },
        onSetImage = { pickArtistImage.launch("image/*") },
        imageError = artistImageError,
        onOpenPortrait = { showPortrait = true },
        modifier = Modifier.fillMaxSize().then(tabSwipe),
      )
    }
    if (albumOrderSheet) albumFilterSheet()
    return
  }
  ArtistProfileBackdrop(portrait, modifier) {
  Column(Modifier.fillMaxSize()) {
    DetailBar("Artist", onBack)
    Box(Modifier.weight(1f)) {
    LazyColumn(state = detailState, modifier = Modifier.fillMaxSize().then(tabSwipe), contentPadding = PaddingValues(bottom = 24.dp)) {
      item(key = "header") {
        val fallback = remember(albums, collaborations, appearsOn) {
          albums.firstOrNull()?.tracks?.firstOrNull()
            ?: collaborations.firstOrNull()?.album?.tracks?.firstOrNull()
            ?: appearsOn.firstOrNull()?.album?.tracks?.firstOrNull()
        }
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
          Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(112.dp).clickable(onClickLabel = "Enlarge artist image") { showPortrait = true }) {
              ArtistPortraitSurface(
                client, host, token, artist,
                fallback?.id.orEmpty(), fallback?.localUri,
                Modifier.fillMaxSize(), CircleShape, cachedOnly = false,
              )
              IconButton(
                onClick = { pickArtistImage.launch("image/*") },
                modifier = Modifier.align(Alignment.BottomEnd),
              ) {
                Box(
                  Modifier
                    .size(30.dp)
                    .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.9f), CircleShape),
                  contentAlignment = Alignment.Center,
                ) {
                  Icon(
                    Icons.Filled.Edit,
                    contentDescription = "Set artist image",
                    tint = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.size(16.dp),
                  )
                }
              }
            }
            Column(Modifier.weight(1f).padding(start = 16.dp)) {
              Text(artist, style = MaterialTheme.typography.titleLarge,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 2, overflow = TextOverflow.Ellipsis)
              Text("${albumCount(albums.size)} \u00b7 ${songCount(ordered.size)}",
                color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = 4.dp))
              artistImageError?.let { message ->
                Text(
                  message,
                  color = MaterialTheme.colorScheme.error,
                  style = MaterialTheme.typography.bodySmall,
                  modifier = Modifier.padding(top = 4.dp),
                )
              }
            }
          }
          if (ordered.isNotEmpty()) CollectionActions("artist", { onPlay(ordered.first(), ordered) }, { onShuffle(ordered) }, compact = true)
        }
      }
      item(key = "tabs") {
        TabRow(selectedTabIndex = activeTab, containerColor = Color.Transparent) {
          Tab(selected = activeTab == 0, onClick = { tab = 0 }, text = { Text("Albums") })
          Tab(selected = activeTab == 1, onClick = { tab = 1 }, text = { Text("Songs") })
          Tab(selected = activeTab == 2, onClick = { tab = 2 }, text = { Text("About") })
        }
      }
      if (ordered.isEmpty() && activeTab != 2) item { Text("No songs by this artist in your library.", Modifier.padding(24.dp)) }
      if (activeTab == 2) {
        item(key = "artist-about") {
          ArtistAbout(artist, albums, ordered, onOpenArtist, client, host, token, creditedTracks, knownArtistKeys)
        }
      } else if (activeTab == 0) {
        if (hasAnyArtistAlbums) {
          item(key = "album-controls") {
            AlbumSortFilterBar(
              sortLabel = albumSortLabel,
              filterCount = albumFilterCount,
              onSort = { albumOrderSheet = true },
              onFilter = { albumOrderSheet = true },
            )
          }
        }
        albumSections.forEach { section ->
          item(key = "album-section-${section.key}") {
            AlphabetSectionHeader(section.label, horizontalPadding = 20.dp)
          }
          items(section.items, key = { "album-${it.key.stableId}" }) { album ->
            Row(
              Modifier.fillMaxWidth()
                .combinedClickable(
                  onClickLabel = "Open album ${album.title}",
                  onLongClickLabel = "Album actions",
                  onClick = { onOpenAlbum(album.tracks) },
                  onLongClick = { onAlbumContext(album.tracks) },
                )
                .padding(start = 20.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              ArtworkSurface(client, host, token, album.tracks.first().id, 76.dp, RoundedCornerShape(8.dp), album.tracks.first().localUri)
              Column(Modifier.weight(1f).padding(start = 16.dp)) {
                Text(album.title, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium,
                  color = MaterialTheme.colorScheme.onSurface)
                Text(collectionSummary(album.tracks), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.bodySmall)
              }
              CollectionDownloadIcon(
                collectionDownloadState(
                  album.tracks.map { it.id },
                  localIds,
                  activeDownload,
                ),
                Modifier.padding(end = 4.dp),
                allDownloaded = album.tracks.all { it.id in localIds },
              )
              IconButton(onClick = { onAlbumContext(album.tracks) }) {
                Icon(Icons.Filled.MoreVert, contentDescription = "Album actions for ${album.title}")
              }
            }
          }
        }
        if (shownAlbums.isEmpty() && shownCollaborations.isEmpty() && shownAppearsOn.isEmpty()) {
          item(key = "albums-empty") {
            Text(
              if (albumFilterCount > 0) "No matching albums." else "No albums by this artist.",
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              modifier = Modifier.padding(24.dp),
            )
          }
        }
        if (shownCollaborations.isNotEmpty()) {
          item(key = "collaborations-heading") {
            Text(
              "Collaborations",
              style = MaterialTheme.typography.titleMedium,
              color = MaterialTheme.colorScheme.onSurface,
              modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 4.dp),
            )
          }
          items(shownCollaborations, key = { "collaboration-${it.album.key.stableId}" }) { appearance ->
            val album = appearance.album
            Row(
              Modifier.fillMaxWidth()
                .combinedClickable(
                  onClickLabel = "Open album ${album.title}",
                  onLongClickLabel = "Album actions",
                  onClick = { onOpenAlbum(album.tracks) },
                  onLongClick = { onAlbumContext(album.tracks) },
                )
                .padding(start = 20.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              ArtworkSurface(client, host, token, album.tracks.first().id, 76.dp, RoundedCornerShape(8.dp), album.tracks.first().localUri)
              Column(Modifier.weight(1f).padding(start = 16.dp)) {
                Text(album.title, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium,
                  color = MaterialTheme.colorScheme.onSurface)
                Text(appearanceSummary(appearance), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.bodySmall)
              }
              IconButton(onClick = { onAlbumContext(album.tracks) }) {
                Icon(Icons.Filled.MoreVert, contentDescription = "Album actions for ${album.title}")
              }
            }
          }
        }
        if (shownAppearsOn.isNotEmpty()) {
          item(key = "appears-on-heading") {
            Text(
              "Appears on",
              style = MaterialTheme.typography.titleMedium,
              color = MaterialTheme.colorScheme.onSurface,
              modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 4.dp),
            )
          }
          items(shownAppearsOn, key = { "appears-${it.album.key.stableId}" }) { appearance ->
            val album = appearance.album
            Row(
              Modifier.fillMaxWidth()
                .combinedClickable(
                  onClickLabel = "Open album ${album.title}",
                  onLongClickLabel = "Album actions",
                  onClick = { onOpenAlbum(album.tracks) },
                  onLongClick = { onAlbumContext(album.tracks) },
                )
                .padding(start = 20.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              ArtworkSurface(client, host, token, album.tracks.first().id, 76.dp, RoundedCornerShape(8.dp), album.tracks.first().localUri)
              Column(Modifier.weight(1f).padding(start = 16.dp)) {
                Text(album.title, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium,
                  color = MaterialTheme.colorScheme.onSurface)
                Text(appearanceSummary(appearance), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.bodySmall)
              }
              IconButton(onClick = { onAlbumContext(album.tracks) }) {
                Icon(Icons.Filled.MoreVert, contentDescription = "Album actions for ${album.title}")
              }
            }
          }
        }
      } else {
        songSections.forEach { section ->
          item(key = "song-section-${section.key}") {
            AlphabetSectionHeader(section.label, horizontalPadding = 20.dp)
          }
          items(section.items, key = { "song-${it.id}" }) { track ->
            CollectionSong(track, track.id == currentId, track.album.ifBlank { "Unknown album" },
              onClick = { onPlay(track, ordered) }, onContext = onContext)
          }
        }
      }
    }
    AlphabetRailHost(
      keys = railSections.map { AlphabetRailKey(it.key, it.label) },
      scrolling = detailScrolling,
      itemCount = if (activeTab == 0) {
        shownAlbums.size + shownCollaborations.size + shownAppearsOn.size
      } else if (activeTab == 1) ordered.size else 0,
      contextMenuOpen = contextMenuOpen,
      minItems = 10,
      onSelect = { key ->
        railStarts[key]?.let { index ->
          detailScope.launch { detailState.scrollToItem(index) }
        }
      },
      modifier = Modifier.fillMaxSize().padding(top = 12.dp, bottom = 76.dp),
    )
    }
  }
  }
  if (albumOrderSheet) albumFilterSheet()
}

@Composable
private fun ArtistDetailLandscape(
  artist: String,
  ordered: List<CatalogTrack>,
  albums: List<CatalogAlbum>,
  collaborations: List<ArtistAlbumAppearance> = emptyList(),
  appearsOn: List<ArtistAlbumAppearance> = emptyList(),
  displayAlbums: List<CatalogAlbum> = albums,
  displayCollaborations: List<ArtistAlbumAppearance> = collaborations,
  displayAppearsOn: List<ArtistAlbumAppearance> = appearsOn,
  albumSortLabel: String = AlbumSortOption.Album.label,
  albumFilterCount: Int = 0,
  onAlbumSort: () -> Unit = {},
  onAlbumFilter: () -> Unit = {},
  client: SyncClient,
  host: String,
  token: String,
  currentId: String?,
  onBack: () -> Unit,
  onOpenAlbum: (List<CatalogTrack>) -> Unit,
  onShuffle: (List<CatalogTrack>) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit,
  onOpenArtist: (String) -> Unit = {},
  onContext: (CatalogTrack) -> Unit,
  onAlbumContext: (List<CatalogTrack>) -> Unit = {},
  creditedTracks: List<CatalogTrack> = emptyList(),
  knownArtistKeys: Set<String> = emptySet(),
  tab: Int,
  activeTab: Int,
  onTab: (Int) -> Unit,
  onSetImage: () -> Unit,
  imageError: String?,
  onOpenPortrait: () -> Unit = {},
  modifier: Modifier = Modifier,
) {
  val localIds = remember(ordered) {
    ordered.filter { it.localUri != null }.mapTo(mutableSetOf()) { it.id }
  }
  val activeDownload = LocalActiveDownloadTrack.current
  Row(
    modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 8.dp),
    horizontalArrangement = Arrangement.spacedBy(20.dp),
  ) {
    BoxWithConstraints(Modifier.weight(0.38f).fillMaxHeight()) {
      val portraitSize = minOf(maxWidth, (maxHeight - 190.dp).coerceAtLeast(96.dp))
      val fallback = remember(albums, collaborations, appearsOn) {
        albums.firstOrNull()?.tracks?.firstOrNull()
          ?: collaborations.firstOrNull()?.album?.tracks?.firstOrNull()
          ?: appearsOn.firstOrNull()?.album?.tracks?.firstOrNull()
      }
      Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
          IconButton(onClick = onBack) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
          }
          Text(
            "Artist",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.clickable(onClick = onBack).padding(vertical = 8.dp),
          )
        }
        Box(Modifier.size(portraitSize).clickable(onClickLabel = "Enlarge artist image", onClick = onOpenPortrait)) {
          ArtistPortraitSurface(
            client,
            host,
            token,
            artist,
            fallback?.id.orEmpty(),
            fallback?.localUri,
            Modifier.fillMaxSize(),
            CircleShape,
            cachedOnly = false,
          )
          IconButton(
            onClick = onSetImage,
            modifier = Modifier.align(Alignment.BottomEnd),
          ) {
            Box(
              Modifier
                .size(36.dp)
                .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.9f), CircleShape),
              contentAlignment = Alignment.Center,
            ) {
              Icon(
                Icons.Filled.Edit,
                contentDescription = "Set artist image",
                tint = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.size(18.dp),
              )
            }
          }
        }
        Text(
          artist,
          style = MaterialTheme.typography.headlineSmall,
          color = MaterialTheme.colorScheme.onSurface,
          textAlign = TextAlign.Center,
          maxLines = 2,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.padding(top = 10.dp),
        )
        Text(
          "${albumCount(albums.size)} \u00b7 ${songCount(ordered.size)}",
          color = MaterialTheme.colorScheme.secondary,
          style = MaterialTheme.typography.bodySmall,
          modifier = Modifier.padding(top = 2.dp),
        )
        imageError?.let { message ->
          Text(
            message,
            color = MaterialTheme.colorScheme.error,
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.padding(top = 4.dp),
          )
        }
      }
    }
    Column(Modifier.weight(0.62f).fillMaxHeight()) {
      if (ordered.isNotEmpty()) {
        CollectionActions("artist", { onPlay(ordered.first(), ordered) }, { onShuffle(ordered) })
      }
      TabRow(selectedTabIndex = activeTab, containerColor = Color.Transparent) {
        Tab(selected = activeTab == 0, onClick = { onTab(0) }, text = { Text("Albums") })
        Tab(selected = activeTab == 1, onClick = { onTab(1) }, text = { Text("Songs") })
        Tab(selected = activeTab == 2, onClick = { onTab(2) }, text = { Text("About") })
      }
      if (activeTab == 0 && (albums.isNotEmpty() || collaborations.isNotEmpty() || appearsOn.isNotEmpty())) {
        AlbumSortFilterBar(
          sortLabel = albumSortLabel,
          filterCount = albumFilterCount,
          onSort = onAlbumSort,
          onFilter = onAlbumFilter,
        )
      }
      when (activeTab) {
        2 -> Column(
          Modifier.weight(1f).verticalScroll(rememberScrollState()),
        ) {
          ArtistAbout(artist, albums, ordered, onOpenArtist, client, host, token, creditedTracks, knownArtistKeys)
        }
        0 -> LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 16.dp)) {
          items(displayAlbums, key = { "album-${it.key.stableId}" }) { album ->
            Row(
              Modifier.fillMaxWidth()
                .combinedClickable(
                  onClickLabel = "Open album ${album.title}",
                  onLongClickLabel = "Album actions",
                  onClick = { onOpenAlbum(album.tracks) },
                  onLongClick = { onAlbumContext(album.tracks) },
                )
                .padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              ArtworkSurface(
                client, host, token, album.tracks.first().id, 56.dp,
                RoundedCornerShape(8.dp), album.tracks.first().localUri,
              )
              Column(Modifier.weight(1f).padding(start = 12.dp)) {
                Text(album.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium,
                  color = MaterialTheme.colorScheme.onSurface)
                Text(collectionSummary(album.tracks), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.bodySmall)
              }
              CollectionDownloadIcon(
                collectionDownloadState(
                  album.tracks.map { it.id },
                  localIds,
                  activeDownload,
                ),
                Modifier.padding(end = 4.dp),
                allDownloaded = album.tracks.all { it.id in localIds },
              )
              IconButton(onClick = { onAlbumContext(album.tracks) }) {
                Icon(Icons.Filled.MoreVert, contentDescription = "Album actions for ${album.title}")
              }
            }
          }
          if (displayAlbums.isEmpty() && displayCollaborations.isEmpty() && displayAppearsOn.isEmpty()) {
            item(key = "albums-empty") {
              Text(
                if (albumFilterCount > 0) "No matching albums." else "No albums by this artist.",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(24.dp),
              )
            }
          }
          if (displayCollaborations.isNotEmpty()) {
            item(key = "collaborations-heading") {
              Text(
                "Collaborations",
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.padding(start = 12.dp, end = 12.dp, top = 16.dp, bottom = 4.dp),
              )
            }
            items(displayCollaborations, key = { "collaboration-${it.album.key.stableId}" }) { appearance ->
              val album = appearance.album
              Row(
                Modifier.fillMaxWidth()
                  .combinedClickable(
                    onClickLabel = "Open album ${album.title}",
                    onLongClickLabel = "Album actions",
                    onClick = { onOpenAlbum(album.tracks) },
                    onLongClick = { onAlbumContext(album.tracks) },
                  )
                  .padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
              ) {
                ArtworkSurface(
                  client, host, token, album.tracks.first().id, 56.dp,
                  RoundedCornerShape(8.dp), album.tracks.first().localUri,
                )
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                  Text(album.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface)
                  Text(appearanceSummary(appearance), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.bodySmall)
                }
                IconButton(onClick = { onAlbumContext(album.tracks) }) {
                  Icon(Icons.Filled.MoreVert, contentDescription = "Album actions for ${album.title}")
                }
              }
            }
          }
          if (displayAppearsOn.isNotEmpty()) {
            item(key = "appears-on-heading") {
              Text(
                "Appears on",
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.padding(start = 12.dp, end = 12.dp, top = 16.dp, bottom = 4.dp),
              )
            }
            items(displayAppearsOn, key = { "appears-${it.album.key.stableId}" }) { appearance ->
              val album = appearance.album
              Row(
                Modifier.fillMaxWidth()
                  .combinedClickable(
                    onClickLabel = "Open album ${album.title}",
                    onLongClickLabel = "Album actions",
                    onClick = { onOpenAlbum(album.tracks) },
                    onLongClick = { onAlbumContext(album.tracks) },
                  )
                  .padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
              ) {
                ArtworkSurface(
                  client, host, token, album.tracks.first().id, 56.dp,
                  RoundedCornerShape(8.dp), album.tracks.first().localUri,
                )
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                  Text(album.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface)
                  Text(appearanceSummary(appearance), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.bodySmall)
                }
                IconButton(onClick = { onAlbumContext(album.tracks) }) {
                  Icon(Icons.Filled.MoreVert, contentDescription = "Album actions for ${album.title}")
                }
              }
            }
          }
        }
        else -> LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 16.dp)) {
          items(ordered, key = { "song-${it.id}" }) { track ->
            CollectionSong(
              track,
              track.id == currentId,
              track.album.ifBlank { "Unknown album" },
              onClick = { onPlay(track, ordered) },
              onContext = onContext,
            )
          }
        }
      }
    }
  }
}

@Composable
private fun ArtistAbout(
  artist: String,
  albums: List<CatalogAlbum>,
  tracks: List<CatalogTrack>,
  onOpenArtist: (String) -> Unit = {},
  client: SyncClient? = null,
  host: String = "",
  token: String = "",
  creditedTracks: List<CatalogTrack> = emptyList(),
  knownArtistKeys: Set<String> = emptySet(),
) {
  val totalDuration = remember(tracks) {
    tracks.mapNotNull { it.durationMs?.takeIf { duration -> duration > 0 } }
      .takeIf { it.isNotEmpty() }
      ?.sum()
  }
  val plays = remember(tracks) { tracks.sumOf { it.playCount ?: 0 } }
  val years = remember(tracks) { tracks.mapNotNull { it.year }.filter { it > 0 } }
  val genres = remember(tracks) {
    tracks.flatMap { track -> track.genre.orEmpty().split(';') }
      .map { it.trim() }
      .filter { it.isNotEmpty() }
      .groupingBy { it }
      .eachCount()
      .entries
      .sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenBy { it.key })
      .take(4)
      .map { it.key }
  }
  val topSongs = remember(tracks) {
    tracks.filter { (it.playCount ?: 0) > 0 }
      .sortedWith(compareByDescending<CatalogTrack> { it.playCount ?: 0 }.thenBy { catalogName(it.title) })
      .take(3)
  }
  Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp)) {
    Text("In your library", style = MaterialTheme.typography.titleMedium)
    if (tracks.isEmpty()) {
      Text(
        "Not in your library",
        color = MaterialTheme.colorScheme.tertiary,
        style = MaterialTheme.typography.labelLarge,
        modifier = Modifier.padding(top = 6.dp),
      )
    }
    Text(
      buildList {
        add(albumCount(albums.size))
        add(songCount(tracks.size))
        totalDuration?.let { add(collectionDuration(it)) }
      }.joinToString(" \u00b7 "),
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodyMedium,
      modifier = Modifier.padding(top = 6.dp),
    )
    Text(
      if (plays == 1) "1 play recorded" else "$plays plays recorded",
      color = MaterialTheme.colorScheme.secondary,
      style = MaterialTheme.typography.bodyMedium,
      modifier = Modifier.padding(top = 4.dp),
    )
    if (years.isNotEmpty()) {
      val range = if (years.min() == years.max()) "${years.min()}" else "${years.min()}\u2013${years.max()}"
      Text("Release years: $range", color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(top = 4.dp))
    }
    var remoteRelations by remember(artist, host) { mutableStateOf<List<com.leaktechnologies.eternal.data.ArtistRelationRecord>>(emptyList()) }
    LaunchedEffect(artist, host, token) {
      if (client == null || host.isBlank() || token.isBlank() || artist.isBlank()) return@LaunchedEffect
      val fetched = withContext(Dispatchers.IO) {
        runCatching { client.artistRelations(host, token, artist).relations }.getOrDefault(emptyList())
      }
      if (fetched.isNotEmpty()) remoteRelations = fetched
    }
    val memberOf = remember(artist, remoteRelations) {
      val remote = remoteRelations.filter { it.relationKind == "member_of" }.map { ArtistRelations.RelationLink(it.relatedName, it.relatedName) }
      (remote + ArtistRelations.memberOfLinks(artist)).distinctBy { it.artistName.lowercase() }
    }
    val subgroupOf = remember(artist, remoteRelations) {
      val remote = remoteRelations.filter { it.relationKind == "subgroup_of" }.map { ArtistRelations.RelationLink(it.relatedName, it.relatedName) }
      (remote + ArtistRelations.subgroupOfLinks(artist)).distinctBy { it.artistName.lowercase() }
    }
    val subgroups = remember(artist, remoteRelations) {
      val remote = remoteRelations.filter { it.relationKind == "has_subgroup" }.map { ArtistRelations.RelationLink(it.relatedName, it.relatedName) }
      (remote + ArtistRelations.subgroups(artist)).distinctBy { it.artistName.lowercase() }
    }
    val members = remember(artist, remoteRelations) {
      val remote = remoteRelations.filter { it.relationKind == "has_member" }.map { ArtistRelations.RelationLink(it.relatedName, it.relatedName) }
      (remote + ArtistRelations.memberLinks(artist)).distinctBy { it.artistName.lowercase() }
    }
    val activeYears = remember(artist) { ArtistRelations.activeYears(artist) }
    val musicBrainzUrl = remember(artist) { ArtistRelations.musicBrainzUrl(artist) }
    val profileUrl = remember(artist) { ArtistRelations.profileUrl(artist) }
    if (activeYears != null) {
      Text("Active years", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      Text(activeYears, color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 6.dp))
    }
    if (musicBrainzUrl != null) {
      val uriHandler = LocalUriHandler.current
      Text("MusicBrainz", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      Text("Open profile", color = MaterialTheme.colorScheme.primary,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 6.dp).clickable { uriHandler.openUri(musicBrainzUrl) })
    }
    if (profileUrl != null) {
      val uriHandler = LocalUriHandler.current
      Text("Profile", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      Text(profileUrl.removePrefix("https://").removePrefix("http://"), color = MaterialTheme.colorScheme.primary,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 6.dp).clickable { uriHandler.openUri(profileUrl) })
    }
    if (memberOf.isNotEmpty()) {
      Text("Member of", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      memberOf.forEach { link ->
        val inLibrary = knownArtistKeys.isEmpty() || catalogName(link.artistName) in knownArtistKeys
        Row(modifier = Modifier.padding(top = 6.dp).clickable { onOpenArtist(link.artistName) }) {
          Text(link.label, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium)
          if (!inLibrary) {
            Text("  not in library", color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
              style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 6.dp, top = 2.dp))
          }
        }
      }
    }
    if (subgroupOf.isNotEmpty()) {
      Text("Subgroup", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      subgroupOf.forEach { link ->
        val inLibrary = knownArtistKeys.isEmpty() || catalogName(link.artistName) in knownArtistKeys
        Row(modifier = Modifier.padding(top = 6.dp).clickable { onOpenArtist(link.artistName) }) {
          Text(link.label, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium)
          if (!inLibrary) {
            Text("  not in library", color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
              style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 6.dp, top = 2.dp))
          }
        }
      }
    }
    if (subgroups.isNotEmpty()) {
      Text("Subgroups", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      subgroups.forEach { link ->
        val inLibrary = knownArtistKeys.isEmpty() || catalogName(link.artistName) in knownArtistKeys
        Row(modifier = Modifier.padding(top = 6.dp).clickable { onOpenArtist(link.artistName) }) {
          Text(link.label, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium)
          if (!inLibrary) {
            Text("  not in library", color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
              style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 6.dp, top = 2.dp))
          }
        }
      }
    }
    if (members.isNotEmpty()) {
      Text("Members", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      members.forEach { link ->
        val inLibrary = knownArtistKeys.isEmpty() || catalogName(link.artistName) in knownArtistKeys
        Row(modifier = Modifier.padding(top = 6.dp).clickable { onOpenArtist(link.artistName) }) {
          Text(link.label, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium)
          if (!inLibrary) {
            Text("  not in library", color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
              style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 6.dp, top = 2.dp))
          }
        }
      }
    }
    if (genres.isNotEmpty()) {
      Text("Genres", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      Text(genres.joinToString(" \u00b7 "), color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 6.dp))
    }
    if (topSongs.isNotEmpty()) {
      Text("Most played", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      topSongs.forEach { track ->
        Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
          Text(track.title, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
          if (isExplicit(track)) {
            ExplicitBadge(modifier = Modifier.padding(start = 6.dp), size = 13.dp)
          }
          Text("${track.playCount ?: 0}", color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 6.dp))
        }
      }
    }
    val featuredOn = creditedTracks.filter { track ->
      performerCredits(track).any { catalogName(it.name) == catalogName(artist) && it.role.equals("featured", ignoreCase = true) }
    }.distinctBy { it.id }
    val collaborations = creditedTracks.filter { track ->
      performerCredits(track).any { catalogName(it.name) == catalogName(artist) && !it.role.equals("featured", ignoreCase = true) }
    }.distinctBy { it.id }
    if (collaborations.isNotEmpty()) {
      Text("Collaborations", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      collaborations.take(20).forEach { track ->
        Column(Modifier.fillMaxWidth().padding(top = 8.dp)) {
          Text(track.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
          Text(displayArtist(track) + if (track.album.isNotBlank()) " · ${track.album}" else "",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
      }
    }
    if (featuredOn.isNotEmpty()) {
      Text("Featured on", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 20.dp))
      featuredOn.take(20).forEach { track ->
        Column(Modifier.fillMaxWidth().padding(top = 8.dp)) {
          Text(track.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
          Text(displayArtist(track) + if (track.album.isNotBlank()) " · ${track.album}" else "",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
      }
    }
    if (plays == 0 && genres.isEmpty()) {
      Text("No local listening statistics for $artist yet.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 12.dp))
    }
    Text(
      "Library statistics from this device. Artist images from a configured external provider.",
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.labelSmall,
      modifier = Modifier.padding(top = 18.dp),
    )
  }
}

@Composable
private fun DetailBar(
  label: String,
  onBack: () -> Unit,
  onMore: (() -> Unit)? = null,
  moreDescription: String = "$label actions",
) {
  val accent = LocalArtworkAccent.current
  Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
    IconButton(onClick = onBack) {
      Icon(
        Icons.AutoMirrored.Filled.ArrowBack,
        contentDescription = "Back",
        tint = accent ?: LocalContentColor.current,
      )
    }
    Text(
      label,
      style = MaterialTheme.typography.titleMedium,
      modifier = Modifier.weight(1f).clickable(onClick = onBack).heightIn(min = 48.dp)
        .padding(start = 8.dp, top = 8.dp, bottom = 8.dp),
    )
    onMore?.let {
      IconButton(onClick = it) {
        Icon(
          Icons.Filled.MoreVert,
          contentDescription = moreDescription,
          tint = accent ?: LocalContentColor.current,
        )
      }
    }
  }
}
@Composable
private fun CollectionActions(kind: String, onPlay: () -> Unit, onShuffle: () -> Unit, compact: Boolean = false) {
  val accent = LocalArtworkAccent.current
  Row(
    Modifier.fillMaxWidth().padding(top = if (compact) 8.dp else 18.dp),
    horizontalArrangement = Arrangement.spacedBy(if (compact) 8.dp else 12.dp),
  ) {
    Button(
      onClick = onPlay,
      modifier = Modifier.weight(1f).then(if (compact) Modifier.heightIn(min = 48.dp) else Modifier),
      colors = if (accent != null) {
        ButtonDefaults.buttonColors(
          containerColor = accent,
          contentColor = controlInk(accent),
        )
      } else {
        ButtonDefaults.buttonColors()
      },
    ) {
      Icon(Icons.Filled.PlayArrow, contentDescription = "Play $kind", modifier = Modifier.size(20.dp))
      Spacer(Modifier.width(6.dp)); Text("Play")
    }
    OutlinedButton(
      onClick = onShuffle,
      modifier = Modifier.weight(1f).then(if (compact) Modifier.heightIn(min = 48.dp) else Modifier),
      colors = if (accent != null) {
        ButtonDefaults.outlinedButtonColors(contentColor = accent)
      } else {
        ButtonDefaults.outlinedButtonColors()
      },
      border = accent?.let { BorderStroke(1.dp, it.copy(alpha = 0.58f)) },
    ) {
      Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = "Shuffle $kind", modifier = Modifier.size(18.dp))
      Spacer(Modifier.width(6.dp)); Text("Shuffle")
    }
  }
}
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun CollectionSong(
  track: CatalogTrack,
  selected: Boolean,
  subtitle: String,
  onClick: () -> Unit,
  onContext: (CatalogTrack) -> Unit = {},
  leadingNumber: Int? = null,
) {
  val accent = LocalArtworkAccent.current
  val selectedFill = LocalArtworkSelection.current ?: MaterialTheme.colorScheme.primaryContainer
  val selectedInk = LocalArtworkSelectionInk.current ?: MaterialTheme.colorScheme.onPrimaryContainer
  val rowFill = if (selected) selectedFill else Color.Transparent
  val primaryInk = if (selected) selectedInk else MaterialTheme.colorScheme.onSurface
  val secondaryInk = if (selected) {
    selectedInk.copy(alpha = 0.78f)
  } else {
    MaterialTheme.colorScheme.onSurfaceVariant
  }
  Column {
    Row(Modifier.fillMaxWidth().background(rowFill)
      .combinedClickable(onClick = onClick, onLongClick = { onContext(track) })
      .padding(horizontal = 24.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
      if (leadingNumber != null && leadingNumber > 0) Text(leadingNumber.toString().padStart(2, '0'),
        color = secondaryInk, style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.width(32.dp))
      Column(Modifier.weight(1f)) {
        @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
        androidx.compose.foundation.layout.FlowRow(
          verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
        ) {
          Text(
            track.title,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyLarge,
            color = primaryInk,
            modifier = Modifier.align(Alignment.CenterVertically),
          )
          if (isExplicit(track)) {
            ExplicitBadge(
              modifier = Modifier.padding(start = 6.dp).align(Alignment.CenterVertically),
              size = 13.dp,
              tint = secondaryInk,
            )
          }
        }
        if (subtitle.isNotBlank()) Text(subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis,
          color = secondaryInk, style = MaterialTheme.typography.bodySmall)
      }
      val activeDownload = LocalActiveDownloadTrack.current
      val previouslyDownloaded = LocalPreviouslyDownloaded.current
      val trackState = when {
        track.localUri != null -> CollectionDownloadState.Downloaded
        track.id == activeDownload -> CollectionDownloadState.Downloading
        track.id in previouslyDownloaded -> CollectionDownloadState.Partial
        else -> CollectionDownloadState.None
      }
      if (trackState != CollectionDownloadState.None) {
        DownloadStateIcon(
          state = trackState,
          tint = if (selected) primaryInk else accent ?: MaterialTheme.colorScheme.primary,
          description = when (trackState) {
            CollectionDownloadState.Downloaded -> "Downloaded"
            CollectionDownloadState.Downloading -> "Downloading"
            else -> "Previously downloaded; not on this phone"
          },
          modifier = Modifier.padding(start = 8.dp),
        )
      }
      track.durationMs?.takeIf { it > 0 }?.let { duration ->
        Text(songDuration(duration), color = secondaryInk,
          style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 8.dp))
      }
      IconButton(
        onClick = { onContext(track) },
        colors = IconButtonDefaults.iconButtonColors(contentColor = secondaryInk),
      ) {
        Icon(Icons.Filled.MoreVert, contentDescription = "Song actions")
      }
    }
    HorizontalDivider(
      color = accent?.copy(alpha = 0.30f)
        ?: MaterialTheme.colorScheme.outline.copy(alpha = 0.3f),
    )
  }
}
internal fun songDuration(ms: Long): String = "${ms / 60000}:${((ms / 1000) % 60).toString().padStart(2, '0')}"
internal fun collectionSummary(tracks: List<CatalogTrack>): String {
  val count = songCount(tracks.size)
  if (tracks.isEmpty() || tracks.any { it.durationMs == null || it.durationMs <= 0 }) return count
  val minutes = tracks.sumOf { it.durationMs ?: 0 } / 60000
  return "$count · $minutes min"
}
