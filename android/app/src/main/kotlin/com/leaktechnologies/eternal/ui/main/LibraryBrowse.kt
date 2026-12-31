package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.GridView
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.ViewList
import android.content.res.Configuration
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import kotlinx.coroutines.launch

internal enum class AlbumSortOption(val label: String) {
  Album("Album"),
  Artist("Artist"),
  Year("Release year"),
  RecentlyAdded("Recently added"),
  Rating("Rating"),
  Plays("Plays");

  companion object {
    fun fromName(name: String): AlbumSortOption =
      entries.firstOrNull { it.name == name } ?: Album
  }
}

internal val ArtistAlbumSortOptions: List<AlbumSortOption> =
  AlbumSortOption.entries.filterNot { it == AlbumSortOption.Artist }

internal fun albumFilterGenres(tracks: List<CatalogTrack>): List<String> =
  tracks.flatMap { track -> track.genre.orEmpty().split(';').map(String::trim) }
    .filter { it.isNotBlank() }
    .distinctBy(::catalogName)
    .sortedBy(::catalogName)

internal fun albumFilterDecades(tracks: List<CatalogTrack>): List<Int> =
  tracks.mapNotNull { track -> track.year?.takeIf { it > 0 }?.let { it / 10 * 10 } }
    .distinct()
    .sortedDescending()

internal fun albumMatchesFilters(
  album: CatalogAlbum,
  selectedGenres: Set<String>,
  selectedDecades: Set<Int>,
  ratingMin: Int,
): Boolean {
  val trackFiltersMatch = if (selectedGenres.isEmpty() && selectedDecades.isEmpty()) {
    true
  } else {
    album.tracks.any { track ->
      val genreMatch = selectedGenres.isEmpty() ||
        track.genre.orEmpty().split(';').map(String::trim).any { token ->
          selectedGenres.any { it.equals(token, ignoreCase = true) }
        }
      val decadeMatch = selectedDecades.isEmpty() ||
        track.year?.takeIf { it > 0 }?.let { it / 10 * 10 } in selectedDecades
      genreMatch && decadeMatch
    }
  }
  val ratingMatch = ratingMin == 0 || albumRatingSummary(album).meetsStars(ratingMin)
  return trackFiltersMatch && ratingMatch
}

internal fun orderAlbumLibrary(
  albums: List<CatalogAlbum>,
  query: String,
  sort: AlbumSortOption,
  descending: Boolean,
  ignoreLeadingArtistArticles: Boolean = true,
): List<CatalogAlbum> {
  val filtered = albums.filter {
    catalogSearchMatches(it.title, query) || catalogSearchMatches(it.artist, query)
  }
  if (sort == AlbumSortOption.Rating) {
    val summaries = filtered.associateWith(::albumRatingSummary)
    fun tier(album: CatalogAlbum): Int = when {
      summaries.getValue(album).explicit != null -> 0
      summaries.getValue(album).average != null -> 1
      else -> 2
    }
    // Confirmed user ratings always lead; implied ratings follow, unrated last.
    val comparator = if (descending) {
      compareBy<CatalogAlbum> { tier(it) }
        .thenByDescending { summaries.getValue(it).explicit ?: -1 }
        .thenByDescending { summaries.getValue(it).average ?: -1.0 }
        .thenByDescending { summaries.getValue(it).high4Count }
        .thenByDescending { summaries.getValue(it).high5Count }
        .thenByDescending { summaries.getValue(it).ratedCount }
        .thenBy { catalogSortKey(it.title) }
    } else {
      compareBy<CatalogAlbum> { tier(it) }
        .thenBy { summaries.getValue(it).explicit ?: Int.MAX_VALUE }
        .thenBy { summaries.getValue(it).average ?: Double.MAX_VALUE }
        .thenBy { summaries.getValue(it).high4Count }
        .thenBy { summaries.getValue(it).high5Count }
        .thenBy { summaries.getValue(it).ratedCount }
        .thenBy { catalogSortKey(it.title) }
    }
    return filtered.sortedWith(comparator)
  }
  return filtered.sortedWith(
    when (sort) {
      AlbumSortOption.Album -> compareBy<CatalogAlbum> { catalogSortKey(it.title) }
        .thenBy { catalogSortKey(it.artist) }
      AlbumSortOption.Artist -> compareBy<CatalogAlbum> {
        artistSortKey(it.artist, ignoreLeadingArtistArticles)
      }.thenBy { catalogSortKey(it.title) }
      AlbumSortOption.Year -> compareBy<CatalogAlbum> { album ->
        val dateYear = album.releaseDate?.take(4)?.toIntOrNull()
        album.year ?: dateYear ?: Int.MAX_VALUE
      }.thenBy { it.releaseDate ?: "" }
        .thenBy { catalogSortKey(it.artist) }
        .thenBy { catalogSortKey(it.title) }
      AlbumSortOption.RecentlyAdded -> compareBy<CatalogAlbum> {
        newestDateAdded(it.tracks) ?: ""
      }.thenBy { catalogSortKey(it.artist) }
        .thenBy { catalogSortKey(it.title) }
      AlbumSortOption.Rating -> error("handled above")
      AlbumSortOption.Plays -> compareByDescending<CatalogAlbum> {
        it.tracks.sumOf { track -> track.playCount ?: 0 }
      }.thenBy { catalogSortKey(it.artist) }
        .thenBy { catalogSortKey(it.title) }
    },
  ).let { if (descending) it.reversed() else it }
}

@OptIn(ExperimentalFoundationApi::class, ExperimentalLayoutApi::class)
@Composable
internal fun AlbumLibrary(tracks: List<CatalogTrack>, client: SyncClient, host: String, token: String,
  onOpen: (List<CatalogTrack>) -> Unit, modifier: Modifier = Modifier,
  onContext: (List<CatalogTrack>) -> Unit = {}, contextMenuOpen: Boolean = false,
  ignoreLeadingArtistArticles: Boolean = true) {
  var query by rememberSaveable { mutableStateOf("") }
  var sortName by rememberSaveable { mutableStateOf(AlbumSortOption.Album.name) }
  var descending by rememberSaveable { mutableStateOf(false) }
  var selectedGenres by remember { mutableStateOf(emptySet<String>()) }
  var selectedDecades by remember { mutableStateOf(emptySet<Int>()) }
  var ratingMin by remember { mutableStateOf(0) }
  var orderSheet by remember { mutableStateOf(false) }
  val sort = AlbumSortOption.fromName(sortName)
  val activeFilterCount = selectedGenres.size + selectedDecades.size + if (ratingMin > 0) 1 else 0
  val prefs = rememberLayoutPreferences()
  var grid by rememberSaveable { mutableStateOf(prefs.getString("albums", "grid") != "list") }
  val listState = rememberLazyListState()
  val gridState = rememberLazyGridState()
  val scope = rememberCoroutineScope()
  var pendingAnchor by rememberSaveable { mutableStateOf<Int?>(null) }
  var scrolling by remember { mutableStateOf(false) }
  val compactLandscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
  val useGrid = grid && !compactLandscape
  val albums = remember(tracks) { catalogAlbums(tracks) }
  val localIds = remember(tracks) {
    tracks.filter { it.localUri != null }.mapTo(mutableSetOf()) { it.id }
  }
  val activeDownload = LocalActiveDownloadTrack.current
  val genres = remember(tracks) { albumFilterGenres(tracks) }
  val decades = remember(tracks) { albumFilterDecades(tracks) }
  val filtered = remember(albums, selectedGenres, selectedDecades, ratingMin) {
    albums.filter { album ->
      albumMatchesFilters(album, selectedGenres, selectedDecades, ratingMin)
    }
  }
  val shown = remember(filtered, query, sort, descending, ignoreLeadingArtistArticles) {
    orderAlbumLibrary(filtered, query, sort, descending, ignoreLeadingArtistArticles)
  }
  val alphabetical = sort == AlbumSortOption.Album || sort == AlbumSortOption.Artist
  val sectionName: (CatalogAlbum) -> String = if (sort == AlbumSortOption.Artist) {
    { album -> artistSortKey(album.artist, ignoreLeadingArtistArticles) }
  } else {
    { album -> album.title }
  }
  val sections = remember(shown, sort, ignoreLeadingArtistArticles) {
    if (alphabetical) buildAlphabetSections(shown, sectionName)
    else listOf(AlphabetSection("all", "", 0, shown))
  }
  val sectionStarts = remember(sections) {
    val starts = mutableMapOf<String, Int>()
    var index = 0
    sections.forEach { section ->
      starts[section.key] = index
      index += 1 + section.items.size
    }
    starts
  }
  LaunchedEffect(useGrid, listState, gridState) {
    snapshotFlow {
      if (useGrid) gridState.isScrollInProgress else listState.isScrollInProgress
    }.collect { scrolling = it }
  }
  LaunchedEffect(useGrid, pendingAnchor) {
    pendingAnchor?.let { index ->
      val target = index.coerceAtMost((shown.size - 1).coerceAtLeast(0))
      if (useGrid) gridState.scrollToItem(target) else listState.scrollToItem(target)
      pendingAnchor = null
    }
  }
  Column(modifier) {
    CompactBrowseHeader(
      count = if (query.isBlank() && activeFilterCount == 0) albumCount(albums.size)
      else "${shown.size} of ${albums.size} albums",
      query = query,
      hint = "Search albums",
      onQuery = { query = it },
      sortLabel = sort.label + if (descending) " \u2193" else " \u2191",
      onSort = { orderSheet = true },
      filterLabel = if (activeFilterCount > 0) "Filter ($activeFilterCount)" else "Filter",
      onFilter = { orderSheet = true },
      collection = "albums",
      grid = useGrid,
      compact = compactLandscape,
      showLayoutToggle = !compactLandscape,
      onToggle = {
        pendingAnchor = if (useGrid) gridState.firstVisibleItemIndex else listState.firstVisibleItemIndex
        grid = !grid
        prefs.edit().putString("albums", if (grid) "grid" else "list").apply()
      },
    )
    if (shown.isEmpty()) {
      BrowseEmpty(if (albums.isEmpty()) "No albums in your library yet." else "No matching albums.", Modifier.weight(1f))
    } else {
      Box(Modifier.weight(1f)) {
        if (!useGrid) {
          LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(vertical = 4.dp)) {
            sections.forEach { section ->
              item(key = "section:${section.key}") {
                AlphabetSectionHeader(section.label, horizontalPadding = 20.dp)
              }
              items(section.items, key = { it.key.stableId }) { album ->
                Row(Modifier.fillMaxWidth().combinedClickable(
                  onClick = { onOpen(album.tracks) },
                  onLongClick = { onContext(album.tracks) },
                ).padding(horizontal = 20.dp, vertical = if (compactLandscape) 6.dp else 10.dp), verticalAlignment = Alignment.CenterVertically) {
                  ArtworkSurface(client, host, token, album.tracks.first().id, if (compactLandscape) 52.dp else 64.dp, RoundedCornerShape(8.dp), album.tracks.first().localUri, fallbackTrackId = albumArtworkFallbackId(album.tracks.first(), tracks))
                  Column(Modifier.weight(1f).padding(start = 16.dp)) {
                    Text(album.title, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                    AlbumFreshnessTags(album.tracks, Modifier.padding(top = 3.dp))
                    Text(album.artist, maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    Text(songCount(album.tracks.size), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                  }
                  CollectionDownloadIcon(
                    collectionDownloadState(album.tracks.map { it.id }, localIds, activeDownload),
                    Modifier.padding(end = 4.dp),
                  )
                  IconButton(onClick = { onContext(album.tracks) }) {
                    Icon(Icons.Filled.MoreVert, contentDescription = "Album actions")
                  }
                }
              }
            }
          }
        } else {
          LazyVerticalGrid(columns = GridCells.Adaptive(148.dp), state = gridState, modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 20.dp, top = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            sections.forEach { section ->
              item(key = "section:${section.key}", span = { GridItemSpan(maxLineSpan) }) {
                AlphabetSectionHeader(section.label, horizontalPadding = 0.dp)
              }
              items(section.items, key = { it.key.stableId }) { album ->
                Column(Modifier.fillMaxWidth().combinedClickable(
                  onClick = { onOpen(album.tracks) },
                  onLongClick = { onContext(album.tracks) },
                )) {
                  BoxWithConstraints(Modifier.fillMaxWidth()) {
                    ArtworkSurface(client, host, token, album.tracks.first().id, maxWidth, RoundedCornerShape(10.dp), album.tracks.first().localUri, fallbackTrackId = albumArtworkFallbackId(album.tracks.first(), tracks))
                    CollectionDownloadIcon(
                      collectionDownloadState(album.tracks.map { it.id }, localIds, activeDownload),
                      Modifier.align(Alignment.TopStart).padding(6.dp),
                    )
                    IconButton(
                      onClick = { onContext(album.tracks) },
                      modifier = Modifier.align(Alignment.TopEnd),
                    ) {
                      Icon(Icons.Filled.MoreVert, contentDescription = "Album actions")
                    }
                  }
                  Text(album.title, maxLines = 2, overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp))
                  AlbumFreshnessTags(album.tracks, Modifier.padding(top = 3.dp))
                  Text(album.artist, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                  Text(songCount(album.tracks.size), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                }
              }
            }
          }
        }
        if (alphabetical) {
          AlphabetRailHost(
            keys = sections.map { AlphabetRailKey(it.key, it.label) },
            scrolling = scrolling,
            itemCount = shown.size,
            contextMenuOpen = contextMenuOpen,
            onSelect = { key ->
              sectionStarts[key]?.let { index ->
                scope.launch {
                  if (useGrid) gridState.scrollToItem(index) else listState.scrollToItem(index)
                }
              }
            },
            modifier = Modifier.fillMaxSize()
              .padding(top = 12.dp, bottom = 76.dp),
          )
        }
      }
    }
  }
  if (orderSheet) {
    AlbumOrderFilterSheet(
      sort = sort,
      descending = descending,
      genres = genres,
      selectedGenres = selectedGenres,
      decades = decades,
      selectedDecades = selectedDecades,
      ratingMin = ratingMin,
      onSort = {
        sortName = it.name
        if (it == AlbumSortOption.Rating) descending = true
      },
      onDescending = { descending = it },
      onGenre = { genre ->
        selectedGenres = if (selectedGenres.any { it.equals(genre, true) }) {
          selectedGenres.filterNot { it.equals(genre, true) }.toSet()
        } else selectedGenres + genre
      },
      onDecade = { decade ->
        selectedDecades = if (decade in selectedDecades) selectedDecades - decade
        else selectedDecades + decade
      },
      onRating = { ratingMin = it },
      onClear = {
        selectedGenres = emptySet()
        selectedDecades = emptySet()
        ratingMin = 0
      },
      onDismiss = { orderSheet = false },
    )
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun ArtistLibrary(tracks: List<CatalogTrack>, client: SyncClient, host: String, token: String,
  onOpen: (String) -> Unit, modifier: Modifier = Modifier,
  onContext: (CatalogArtist) -> Unit = {}, hiddenArtists: Set<String> = emptySet(),
  contextMenuOpen: Boolean = false, ignoreLeadingArtistArticles: Boolean = true) {
  var query by rememberSaveable { mutableStateOf("") }
  val prefs = rememberLayoutPreferences()
  var grid by rememberSaveable { mutableStateOf(prefs.getString("artists", "list") == "grid") }
  val listState = rememberLazyListState()
  val gridState = rememberLazyGridState()
  val scope = rememberCoroutineScope()
  var pendingAnchor by rememberSaveable { mutableStateOf<Int?>(null) }
  var scrolling by remember { mutableStateOf(false) }
  val compactLandscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
  val useGrid = grid && !compactLandscape
  val hiddenKeys = remember(hiddenArtists) { hiddenArtists.map(::catalogName).toSet() }
  val artists = remember(tracks, hiddenKeys, ignoreLeadingArtistArticles) {
    catalogArtists(tracks, ignoreLeadingArtistArticles)
      .filterNot { artist -> catalogName(artist.name) in hiddenKeys }
  }
  val shown = remember(artists, query) {
    artists.filter { catalogSearchMatches(it.name, query) }
  }
  val sections = remember(shown, ignoreLeadingArtistArticles) {
    buildAlphabetSections(shown) { artistSortKey(it.name, ignoreLeadingArtistArticles) }
  }
  val sectionStarts = remember(sections) {
    val starts = mutableMapOf<String, Int>()
    var index = 0
    sections.forEach { section ->
      starts[section.key] = index
      index += 1 + section.items.size
    }
    starts
  }
  LaunchedEffect(useGrid, listState, gridState) {
    snapshotFlow {
      if (useGrid) gridState.isScrollInProgress else listState.isScrollInProgress
    }.collect { scrolling = it }
  }
  LaunchedEffect(useGrid, pendingAnchor) {
    pendingAnchor?.let { index ->
      val target = index.coerceAtMost((shown.size - 1).coerceAtLeast(0))
      if (useGrid) gridState.scrollToItem(target) else listState.scrollToItem(target)
      pendingAnchor = null
    }
  }
  Column(modifier) {
    CompactBrowseHeader(
      count = if (query.isBlank()) "${artists.size} artists"
      else "${shown.size} of ${artists.size} artists",
      query = query,
      hint = "Search artists",
      onQuery = { query = it },
      sortLabel = "A\u2013Z",
      onSort = null,
      collection = "artists",
      grid = useGrid,
      compact = compactLandscape,
      showLayoutToggle = !compactLandscape,
      onToggle = {
        pendingAnchor = if (useGrid) gridState.firstVisibleItemIndex else listState.firstVisibleItemIndex
        grid = !grid
        prefs.edit().putString("artists", if (grid) "grid" else "list").apply()
      },
    )
    if (shown.isEmpty()) {
      BrowseEmpty(if (artists.isEmpty()) "No artists in your library yet." else "No matching artists.", Modifier.weight(1f))
    } else {
      Box(Modifier.weight(1f)) {
        if (!useGrid) {
          LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(vertical = 4.dp)) {
            sections.forEach { section ->
              item(key = "section:${section.key}") {
                AlphabetSectionHeader(section.label, horizontalPadding = 20.dp)
              }
              items(section.items, key = { it.key }) { artist ->
                val albums = remember(artist.tracks) { ownedArtistAlbums(artist.name, artist.tracks) }
                val fallback = remember(albums) {
                  albums.firstOrNull()?.tracks?.firstOrNull() ?: artist.tracks.firstOrNull()
                }
                Row(Modifier.fillMaxWidth().combinedClickable(
                  onClick = { onOpen(artist.key) },
                  onLongClick = { onContext(artist) },
                ).padding(horizontal = 20.dp, vertical = if (compactLandscape) 6.dp else 10.dp), verticalAlignment = Alignment.CenterVertically) {
                  if (fallback != null) {
                    ArtistPortraitSurface(client, host, token, artist.name, fallback.id, fallback.localUri,
                      Modifier.size(if (compactLandscape) 52.dp else 64.dp), CircleShape, cachedOnly = true)
                  }
                  Column(Modifier.weight(1f).padding(start = 16.dp)) {
                    Text(artist.name, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                    Text(artistSummary(albums.size, artist.tracks.size),
                      color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                  }
                  IconButton(onClick = { onContext(artist) }) {
                    Icon(Icons.Filled.MoreVert, contentDescription = "Artist actions")
                  }
                }
              }
            }
          }
        } else {
          BoxWithConstraints(Modifier.fillMaxSize()) {
            // Preserve the familiar two-column phone grid. Three columns start
            // only when the available width can carry 150 dp cards plus gaps.
            val columns = GridCells.Fixed(artistGridColumnCount(maxWidth.value.toInt()))
            LazyVerticalGrid(columns = columns, state = gridState, modifier = Modifier.fillMaxSize(),
              contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 16.dp),
              horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
              sections.forEach { section ->
                item(key = "section:${section.key}", span = { GridItemSpan(maxLineSpan) }) {
                  AlphabetSectionHeader(section.label, horizontalPadding = 0.dp, verticalPadding = 2.dp)
                }
                items(section.items, key = { it.key }) { artist ->
                  val albums = remember(artist.tracks) { ownedArtistAlbums(artist.name, artist.tracks) }
                  val fallback = remember(albums) {
                    albums.firstOrNull()?.tracks?.firstOrNull() ?: artist.tracks.firstOrNull()
                  }
                  Column(Modifier.fillMaxWidth().combinedClickable(
                    onClick = { onOpen(artist.key) },
                    onLongClick = { onContext(artist) },
                  ), horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.fillMaxWidth()) {
                      if (fallback != null) {
                        ArtistPortraitSurface(client, host, token, artist.name, fallback.id, fallback.localUri,
                          Modifier.fillMaxWidth(), CircleShape, cachedOnly = true)
                      }
                      IconButton(
                        onClick = { onContext(artist) },
                        modifier = Modifier.align(Alignment.TopEnd),
                      ) {
                        Icon(Icons.Filled.MoreVert, contentDescription = "Artist actions")
                      }
                    }
                    Text(artist.name, maxLines = 2, overflow = TextOverflow.Ellipsis,
                      textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                      style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 6.dp))
                    Text(artistSummary(albums.size, artist.tracks.size), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                  }
                }
              }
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
              scope.launch {
                if (useGrid) gridState.scrollToItem(index) else listState.scrollToItem(index)
              }
            }
          },
          modifier = Modifier.fillMaxSize()
            .padding(top = 12.dp, bottom = 76.dp),
        )
      }
    }
  }
}

internal fun orderedPlaylists(playlists: List<CatalogPlaylist>): List<CatalogPlaylist> =
  playlists.sortedWith(
    compareByDescending<CatalogPlaylist> { it.pinned }
      .thenBy { it.name.lowercase() },
  )

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun PlaylistLibrary(
  playlists: List<CatalogPlaylist>,
  tracks: List<CatalogTrack> = emptyList(),
  onOpen: (CatalogPlaylist) -> Unit,
  onCreate: () -> Unit,
  onContext: (CatalogPlaylist) -> Unit,
  modifier: Modifier = Modifier,
) {
  val byId = remember(tracks) { tracks.associateBy { it.id } }
  val localIds = remember(tracks) {
    tracks.filter { it.localUri != null }.mapTo(mutableSetOf()) { it.id }
  }
  val autoDownload = LocalAutoDownloadPlaylists.current
  val activeDownload = LocalActiveDownloadTrack.current
  Column(modifier) {
    Row(
      Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(if (playlists.size == 1) "1 playlist" else "${playlists.size} playlists", color = MaterialTheme.colorScheme.onSurfaceVariant)
      Spacer(Modifier.weight(1f))
      Button(onClick = onCreate) { Text("New playlist") }
    }
    if (playlists.isEmpty()) {
      BrowseEmpty("No playlists in your library yet.", Modifier.weight(1f))
    } else {
      LazyColumn(Modifier.weight(1f)) {
        items(playlists, key = { it.id }) { playlist ->
          Row(
            Modifier.fillMaxWidth().combinedClickable(
              onClick = { onOpen(playlist) },
              onLongClick = { onContext(playlist) },
            ).padding(horizontal = 20.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Icon(
              Icons.Filled.QueueMusic,
              contentDescription = null,
              tint = MaterialTheme.colorScheme.primary,
              modifier = Modifier.size(40.dp),
            )
            Column(Modifier.weight(1f).padding(start = 16.dp)) {
              Text(playlist.name, maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.titleMedium)
              Text(
                (if (playlist.pinned) "Pinned \u00b7 " else "") + when {
                  playlist.localOnly -> "Downloaded on this device"
                  playlist.smart -> "Smart playlist"
                  else -> songCount(playlist.trackIds.size)
                },
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
              )
            }
            val playlistTracks = playlist.trackIds.mapNotNull(byId::get)
            CollectionDownloadIcon(
              collectionDownloadState(
                playlistTracks.map { it.id },
                localIds,
                activeDownload,
                autoDownload = playlist.id in autoDownload,
              ),
              Modifier.padding(end = 4.dp),
              allDownloaded = playlistTracks.isNotEmpty() && playlistTracks.all { it.id in localIds },
            )
            IconButton(onClick = { onContext(playlist) }) {
              Icon(Icons.Filled.MoreVert, contentDescription = "Playlist actions")
            }
          }
          HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f))
        }
      }
    }
  }
}

/**
 * Artist grid columns for the available width. Phones keep two columns; the
 * wider layouts start at 514 dp and then use 150 dp cards with 16 dp gaps.
 */
internal fun artistGridColumnCount(widthDp: Int): Int {
  if (widthDp < 514) return 2
  val available = widthDp - 32
  return ((available + 16) / (150 + 16)).coerceAtLeast(2)
}

@Composable
internal fun AlphabetSectionHeader(
  label: String,
  horizontalPadding: androidx.compose.ui.unit.Dp,
  verticalPadding: androidx.compose.ui.unit.Dp = 4.dp,
) {
  Text(
    label,
    modifier = Modifier
      .fillMaxWidth()
      .padding(horizontal = horizontalPadding, vertical = verticalPadding),
    style = MaterialTheme.typography.labelLarge,
    color = MaterialTheme.colorScheme.primary,
  )
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
internal fun AlbumOrderFilterSheet(
  sort: AlbumSortOption,
  descending: Boolean,
  genres: List<String>,
  selectedGenres: Set<String>,
  decades: List<Int>,
  selectedDecades: Set<Int>,
  ratingMin: Int,
  onSort: (AlbumSortOption) -> Unit,
  onDescending: (Boolean) -> Unit,
  onGenre: (String) -> Unit,
  onDecade: (Int) -> Unit,
  onRating: (Int) -> Unit,
  onClear: () -> Unit,
  onDismiss: () -> Unit,
  sortOptions: List<AlbumSortOption> = AlbumSortOption.entries,
) {
  ModalBottomSheet(
    onDismissRequest = onDismiss,
    containerColor = MaterialTheme.colorScheme.surface,
  ) {
    Column(
      Modifier.fillMaxWidth()
        .verticalScroll(rememberScrollState())
        .padding(start = 20.dp, end = 20.dp, bottom = 32.dp),
    ) {
      Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("Sort & filter", style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
        TextButton(onClick = onClear) { Text("Clear") }
      }
      Text("Sort by", style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 8.dp))
      FlowRow(
        modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        sortOptions.forEach { option ->
          FilterChip(selected = sort == option, onClick = { onSort(option) },
            label = { Text(option.label) })
        }
      }
      Text("Direction", style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 14.dp))
      FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(selected = !descending, onClick = { onDescending(false) },
          label = { Text("Ascending") })
        FilterChip(selected = descending, onClick = { onDescending(true) },
          label = { Text("Descending") })
      }
      if (genres.isNotEmpty()) {
        Text("Genre", style = MaterialTheme.typography.labelLarge,
          color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 14.dp))
        FlowRow(
          modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
          genres.forEach { genre ->
            FilterChip(
              selected = selectedGenres.any { it.equals(genre, true) },
              onClick = { onGenre(genre) },
              label = { Text(genre, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            )
          }
        }
      }
      if (decades.isNotEmpty()) {
        Text("Decade", style = MaterialTheme.typography.labelLarge,
          color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 14.dp))
        FlowRow(
          modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
          decades.forEach { decade ->
            FilterChip(selected = decade in selectedDecades, onClick = { onDecade(decade) },
              label = { Text("${decade}s") })
          }
        }
      }
      Text("Rating", style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 14.dp))
      FlowRow(
        modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        listOf(0, 3, 4, 5).forEach { stars ->
          FilterChip(selected = ratingMin == stars, onClick = { onRating(stars) },
            label = { Text(if (stars == 0) "Any" else "$stars+ stars") })
        }
      }
      Button(
        onClick = onDismiss,
        modifier = Modifier.fillMaxWidth().padding(top = 22.dp),
      ) { Text("Show results") }
    }
  }
}

@Composable
internal fun AlbumSortFilterBar(
  sortLabel: String,
  filterCount: Int,
  onSort: () -> Unit,
  onFilter: () -> Unit,
  modifier: Modifier = Modifier,
  countLabel: String? = null,
) {
  Row(
    modifier.fillMaxWidth().padding(horizontal = 12.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    if (countLabel != null) {
      Text(
        countLabel,
        modifier = Modifier.weight(1f),
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
    } else {
      Spacer(Modifier.weight(1f))
    }
    TextButton(
      onClick = onFilter,
      contentPadding = PaddingValues(horizontal = 8.dp),
      modifier = Modifier.heightIn(min = 48.dp),
    ) { Text(if (filterCount > 0) "Filter ($filterCount)" else "Filter") }
    TextButton(
      onClick = onSort,
      contentPadding = PaddingValues(horizontal = 8.dp),
      modifier = Modifier.heightIn(min = 48.dp),
    ) { Text("Sort: $sortLabel") }
  }
}

@Composable
private fun CompactBrowseHeader(
  count: String,
  query: String,
  hint: String,
  onQuery: (String) -> Unit,
  sortLabel: String?,
  onSort: (() -> Unit)?,
  filterLabel: String? = null,
  onFilter: (() -> Unit)? = null,
  collection: String,
  grid: Boolean,
  compact: Boolean = false,
  showLayoutToggle: Boolean = true,
  onToggle: () -> Unit,
) {
  Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = if (compact) 0.dp else 2.dp, bottom = 2.dp)) {
    CompactSearchField(query, hint, onQuery, height = 48.dp)
    Row(
      Modifier.fillMaxWidth().heightIn(min = 48.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(count, modifier = Modifier.weight(1f), style = MaterialTheme.typography.labelLarge)
      if (filterLabel != null && onFilter != null) {
        TextButton(
          onClick = onFilter,
          contentPadding = PaddingValues(horizontal = 8.dp),
          modifier = Modifier.heightIn(min = 48.dp),
        ) { Text(filterLabel) }
      }
      if (sortLabel != null) {
        if (onSort != null) {
          TextButton(
            onClick = onSort,
            contentPadding = PaddingValues(horizontal = 8.dp),
            modifier = Modifier.heightIn(min = 48.dp),
          ) { Text("Sort: $sortLabel") }
        } else {
          Text(sortLabel, color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.labelLarge)
        }
      }
      if (showLayoutToggle) {
        LayoutToggle(grid, collection, onToggle)
      }
    }
  }
}

@Composable
internal fun CompactSearchField(
  query: String,
  hint: String,
  onQuery: (String) -> Unit,
  height: androidx.compose.ui.unit.Dp = 48.dp,
  modifier: Modifier = Modifier,
) {
  val keyboard = LocalSoftwareKeyboardController.current
  val focusManager = LocalFocusManager.current
  Surface(
    modifier = modifier.fillMaxWidth().heightIn(min = height),
    shape = RoundedCornerShape(12.dp),
    color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f),
    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.55f)),
  ) {
    Row(
      Modifier.fillMaxWidth().heightIn(min = height).padding(start = 12.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Icon(Icons.Filled.Search, contentDescription = null,
        tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(20.dp))
      BasicTextField(
        value = query,
        onValueChange = onQuery,
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = {
          keyboard?.hide()
          focusManager.clearFocus()
        }),
        textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
        modifier = Modifier.weight(1f).padding(horizontal = 8.dp),
        decorationBox = { inner ->
          Box {
            if (query.isBlank()) {
              Text(hint, color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyLarge)
            }
            inner()
          }
        },
      )
      if (query.isNotEmpty()) {
        IconButton(onClick = { onQuery("") }, modifier = Modifier.size(48.dp)) {
          Icon(Icons.Filled.Close, contentDescription = "Clear search",
            tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(18.dp))
        }
      }
    }
  }
}
@Composable
private fun BrowseEmpty(message: String, modifier: Modifier) {
  Box(modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) {
    Text(message, color = MaterialTheme.colorScheme.onSurfaceVariant)
  }
}

@Composable
private fun rememberLayoutPreferences(): android.content.SharedPreferences {
  val context = LocalContext.current
  return remember(context) { context.getSharedPreferences("eternal.library.layouts", android.content.Context.MODE_PRIVATE) }
}

@Composable
private fun LayoutToggle(grid: Boolean, collection: String, onToggle: () -> Unit) {
  IconButton(onClick = onToggle) {
    Icon(if (grid) Icons.Filled.ViewList else Icons.Filled.GridView,
      contentDescription = "Show $collection as " + if (grid) "list" else "grid")
  }
}

