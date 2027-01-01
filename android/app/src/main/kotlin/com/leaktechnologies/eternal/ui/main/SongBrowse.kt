package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.FilterList
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import kotlinx.coroutines.launch
import java.util.Locale

internal fun songFormat(track: CatalogTrack): String = track.format.trim().uppercase(Locale.ROOT).ifBlank { "Unknown" }
internal fun filterSongs(tracks: List<CatalogTrack>, query: String, format: String): List<CatalogTrack> {
  val term = query.trim()
  return tracks.filter { track ->
    (format == "All formats" || songFormat(track) == format) &&
      (term.isEmpty() || trackSearchValues(track)
        .any { catalogSearchMatches(it, term) })
  }
}

internal fun filterSongSource(tracks: List<CatalogTrack>, source: String): List<CatalogTrack> =
  when (source) {
    "Downloaded only" -> tracks.filter { it.localUri != null }
    "Desktop only" -> tracks.filter { it.localUri == null }
    else -> tracks
  }

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun SongsView(
  client: SyncClient, host: String, token: String, tracks: List<CatalogTrack>, currentId: String?,
  onSelect: (CatalogTrack, List<CatalogTrack>) -> Unit, modifier: Modifier = Modifier,
  offline: Boolean = false,
  contextMenuOpen: Boolean = false,
  onContext: (CatalogTrack) -> Unit = {},
) {
  var query by rememberSaveable { mutableStateOf("") }
  var format by rememberSaveable { mutableStateOf("All formats") }
  var filtersOpen by remember { mutableStateOf(false) }
  var source by rememberSaveable { mutableStateOf("All sources") }
  var sortByRelease by rememberSaveable { mutableStateOf(false) }
  val formats = remember(tracks) { (listOf("FLAC") + tracks.map(::songFormat)).distinct().sorted() }
  val downloadedCount = remember(tracks) { tracks.count { it.localUri != null } }
  val remoteCount = tracks.size - downloadedCount
  val shown = remember(tracks, query, format, source) {
    filterSongSource(filterSongs(tracks, query, format), source)
  }
  val filtersActive = format != "All formats" || source != "All sources"
  val sections = remember(shown, sortByRelease) {
    if (sortByRelease) {
      listOf(
        SongSection(
          key = "release-year",
          label = "Release year (newest first)",
          rank = 0,
          tracks = shown.sortedWith(
            compareByDescending<CatalogTrack> { track ->
              track.releaseDate?.take(4)?.toIntOrNull() ?: track.year ?: Int.MIN_VALUE
            }.thenByDescending { it.releaseDate ?: "" }
              .thenBy { catalogSortKey(it.title) },
          ),
        ),
      )
    } else {
      buildSongSections(shown)
    }
  }
  val ordered = remember(sections) { sections.flatMap { it.tracks } }
  val listState = rememberLazyListState()
  val scope = rememberCoroutineScope()
  val sectionStarts = remember(sections) {
    val starts = mutableMapOf<String, Int>()
    var index = 0
    sections.forEach { section ->
      starts[section.key] = index
      index += 1 + section.tracks.size
    }
    starts
  }
  var scrolling by remember { mutableStateOf(false) }
  LaunchedEffect(listState) {
    snapshotFlow { listState.isScrollInProgress }.collect { scrolling = it }
  }
  Column(modifier) {
    Row(
      modifier = Modifier.fillMaxWidth().padding(start = 12.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      CompactSearchField(
        query = query,
        hint = "Search songs",
        onQuery = { query = it },
        modifier = Modifier.weight(1f),
      )
      Spacer(Modifier.width(4.dp))
      Box {
        IconButton(onClick = { filtersOpen = true }, modifier = Modifier.size(48.dp)) {
          Icon(
            Icons.Filled.FilterList,
            contentDescription = "Filter songs",
            tint = if (filtersActive) MaterialTheme.colorScheme.primary
            else MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(22.dp),
          )
        }
        DropdownMenu(expanded = filtersOpen, onDismissRequest = { filtersOpen = false }) {
          Text("Source", Modifier.padding(horizontal = 16.dp, vertical = 8.dp), style = MaterialTheme.typography.labelMedium)
          listOf(
            "All sources" to tracks.size,
            "Downloaded only" to downloadedCount,
            "Desktop only" to remoteCount,
          ).forEach { (option, count) ->
            DropdownMenuItem(
              modifier = Modifier.semantics { contentDescription = "Filter source $option" },
              text = { Text("$option ($count)") },
              onClick = { source = option; filtersOpen = false },
            )
          }
          Text("Sort", Modifier.padding(horizontal = 16.dp, vertical = 8.dp), style = MaterialTheme.typography.labelMedium)
          listOf(false to "Name (A\u2013Z)", true to "Release year").forEach { (option, label) ->
            DropdownMenuItem(
              modifier = Modifier.semantics { contentDescription = "Sort songs $label" },
              text = { Text(label) },
              onClick = { sortByRelease = option; filtersOpen = false },
            )
          }
          Text("File format", Modifier.padding(horizontal = 16.dp, vertical = 8.dp), style = MaterialTheme.typography.labelMedium)
          (listOf("All formats") + formats).forEach { option ->
            DropdownMenuItem(modifier = Modifier.semantics { contentDescription = "Filter format $option" }, text = { Text(option) }, onClick = { format = option; filtersOpen = false })
          }
          if (filtersActive) {
            DropdownMenuItem(text = { Text("Clear filters") }, onClick = {
              format = "All formats"
              source = "All sources"
              filtersOpen = false
            })
          }
        }
      }
    }
    if (shown.isEmpty()) Text(if (tracks.isEmpty()) "The desktop library is empty." else "No songs match these filters.", Modifier.padding(16.dp))
    Box(Modifier.weight(1f)) {
      LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
        sections.forEach { section ->
          item(key = "section:${section.key}") {
            AlphabetSectionHeader(section.label, horizontalPadding = 16.dp)
          }
          items(section.tracks, key = { it.id }) { track ->
            SongResult(
              track, client, host, token, currentId == track.id,
              offline && track.localUri == null, onContext = onContext,
            ) { onSelect(track, ordered) }
          }
        }
      }
      AlphabetRailHost(
        keys = sections.map { AlphabetRailKey(it.key, it.label) },
        scrolling = scrolling,
        itemCount = shown.size,
        contextMenuOpen = contextMenuOpen,
        onSelect = { key ->
          sectionStarts[key]?.let { index ->
            scope.launch { listState.scrollToItem(index) }
          }
        },
        modifier = Modifier.fillMaxSize()
          .padding(top = 12.dp, bottom = 76.dp),
      )
    }
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SongResult(
  track: CatalogTrack,
  client: SyncClient,
  host: String,
  token: String,
  playing: Boolean = false,
  unavailable: Boolean = false,
  onContext: (CatalogTrack) -> Unit = {},
  onClick: () -> Unit,
) {
  Surface(color = if (playing) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.background) {
    Row(
      Modifier.fillMaxWidth().combinedClickable(
        onClick = onClick,
        onLongClick = { onContext(track) },
      ).padding(horizontal = 16.dp, vertical = 10.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      TrackArtwork(client, host, token, track.id, 52.dp, localUri = track.localUri)
      Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
          Text(
            trackDisplayTitle(track, LocalAlternateTitleMode.current),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyLarge,
            modifier = Modifier.weight(1f, fill = false),
          )
          if (track.explicit == true) {
            ExplicitBadge(modifier = Modifier.padding(start = 4.dp), size = 14.dp)
          }
          freshnessBadges(track).forEach { badge ->
            Text(
              badge,
              color = MaterialTheme.colorScheme.primary,
              style = MaterialTheme.typography.labelSmall,
              modifier = Modifier.padding(start = 4.dp),
            )
          }
        }
        Text(listOf(displayArtist(track), track.album).filter { it.isNotBlank() }.joinToString(" · "), maxLines = 2,
          overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
      }
      val activeDownload = LocalActiveDownloadTrack.current
      val previouslyDownloaded = LocalPreviouslyDownloaded.current
      val downloadState = when {
        track.localUri != null -> CollectionDownloadState.Downloaded
        track.id == activeDownload -> CollectionDownloadState.Downloading
        track.id in previouslyDownloaded -> CollectionDownloadState.Partial
        else -> CollectionDownloadState.None
      }
      if (downloadState != CollectionDownloadState.None) {
        DownloadStateIcon(
          state = downloadState,
          size = 16.dp,
          description = when (downloadState) {
            CollectionDownloadState.Downloaded -> "Downloaded"
            CollectionDownloadState.Downloading -> "Downloading"
            else -> "Previously downloaded; not on this phone"
          },
        )
      }
      Text(if (unavailable) "${songFormat(track)} · Desktop offline" else songFormat(track), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 8.dp))
      IconButton(onClick = { onContext(track) }) {
        Icon(Icons.Filled.MoreVert, contentDescription = "Song actions")
      }
    }
  }
  HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.45f))
}

@Composable
internal fun GlobalSearchView(
  tracks: List<CatalogTrack>, client: SyncClient, host: String, token: String,
  onOpenAlbum: (List<CatalogTrack>) -> Unit, onOpenArtist: (String) -> Unit,
  onSelect: (CatalogTrack, List<CatalogTrack>) -> Unit, modifier: Modifier = Modifier,
  ignoreLeadingArtistArticles: Boolean = true,
) {
  var query by rememberSaveable { mutableStateOf("") }
  val term = query.trim()
  val songs = remember(tracks, term) { if (term.isEmpty()) emptyList() else filterSongs(tracks, term, "All formats") }
  val albums = remember(tracks, term) {
    if (term.isEmpty()) emptyList()
    else catalogAlbums(tracks).filter {
      catalogSearchMatches(it.title, term) || catalogSearchMatches(it.artist, term)
    }
  }
  val artists = remember(tracks, term, ignoreLeadingArtistArticles) {
    if (term.isEmpty()) emptyList()
    else catalogArtists(tracks, ignoreLeadingArtistArticles)
      .filter { catalogSearchMatches(it.name, term) }
  }
  val suggestedArtists = remember(tracks, ignoreLeadingArtistArticles) {
    catalogArtists(tracks, ignoreLeadingArtistArticles).take(6)
  }
  val suggestedAlbums = remember(tracks) { catalogAlbums(tracks).take(6) }
  Column(modifier) {
    CompactSearchField(
      query = query,
      hint = "Search your library",
      onQuery = { query = it },
      modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
    LazyColumn(Modifier.weight(1f)) {
      if (term.isEmpty()) {
        item(key = "search-intro") {
          Text(
            "Search across your library.",
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
        }
        if (suggestedArtists.isNotEmpty()) item(key = "suggested-artists") {
          Column(Modifier.padding(top = 6.dp, bottom = 4.dp)) {
            Text(
              "Start with an artist",
              modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
              style = MaterialTheme.typography.labelLarge,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            LazyRow(
              contentPadding = PaddingValues(horizontal = 16.dp),
              horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
              items(suggestedArtists, key = { "suggested-artist:${it.key}" }) { artist ->
                AssistChip(
                  onClick = { query = artist.name },
                  label = { Text(artist.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                )
              }
            }
          }
        }
        if (suggestedAlbums.isNotEmpty()) item(key = "suggested-albums") {
          Column(Modifier.padding(top = 4.dp, bottom = 8.dp)) {
            Text(
              "Or an album",
              modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
              style = MaterialTheme.typography.labelLarge,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            LazyRow(
              contentPadding = PaddingValues(horizontal = 16.dp),
              horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
              items(suggestedAlbums, key = { "suggested-album:${it.key.stableId}" }) { album ->
                AssistChip(
                  onClick = { query = album.title },
                  label = { Text(album.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                )
              }
            }
          }
        }
      }
      if (term.isNotEmpty() && songs.isEmpty() && albums.isEmpty() && artists.isEmpty()) item { Text("No results in this library.", Modifier.padding(16.dp)) }
      if (artists.isNotEmpty()) item { Text("Artists", Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium) }
      items(artists, key = { "artist:${it.key}" }) { artist ->
        ListItem(headlineContent = { Text(artist.name) }, supportingContent = { Text("${artist.tracks.size} songs") }, modifier = Modifier.semantics { contentDescription = "Open artist ${artist.name}" }.clickable { onOpenArtist(artist.name) })
      }
      if (albums.isNotEmpty()) item { Text("Albums", Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium) }
      items(albums, key = { "album:${it.key}" }) { album ->
        ListItem(headlineContent = { Text(album.title) }, supportingContent = { Text(album.artist) }, modifier = Modifier.clickable { onOpenAlbum(album.tracks) })
      }
      if (songs.isNotEmpty()) item { Text("Songs", Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium) }
      items(songs, key = { "song:${it.id}" }) { track -> SongResult(track, client, host, token) { onSelect(track, songs) } }
    }
  }
}
