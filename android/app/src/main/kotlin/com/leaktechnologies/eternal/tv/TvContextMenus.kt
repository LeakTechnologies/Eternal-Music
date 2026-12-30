package com.leaktechnologies.eternal.tv

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PlaylistAdd
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.leaktechnologies.eternal.R
import com.leaktechnologies.eternal.TvDialogWindowState
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.ui.main.CatalogAlbum
import com.leaktechnologies.eternal.ui.main.CatalogArtist
import com.leaktechnologies.eternal.ui.main.albumArtistNames
import com.leaktechnologies.eternal.ui.main.albumCount
import com.leaktechnologies.eternal.ui.main.displayAlbumArtist
import com.leaktechnologies.eternal.ui.main.displayArtist
import com.leaktechnologies.eternal.ui.main.displayArtistNames
import com.leaktechnologies.eternal.ui.main.ownedArtistAlbums
import com.leaktechnologies.eternal.ui.main.songCount

internal data class TvContextAction(
  val label: String,
  val icon: @Composable () -> Unit,
  /** Draw a subtle divider after this row when another action follows. */
  val separatorAfter: Boolean = false,
  val onClick: () -> Unit,
)

internal data class TvContextSpec(
  val title: String,
  val subtitle: String,
  val actions: List<TvContextAction>,
)

/**
 * Bound actions supplied by the TV library root. Keeping the context menu
 * construction here means every screen offers the same complete, correctly
 * guarded set instead of each row growing its own one-action menu.
 */
internal class TvContextMenuActions(
  val open: (TvContextSpec) -> Unit,
  val play: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
  val playNext: (CatalogTrack) -> Unit,
  val addToQueue: (List<CatalogTrack>) -> Unit,
  val openArtist: (String) -> Unit,
  val openAlbumForTrack: (CatalogTrack) -> Unit,
  val saveToPlaylist: (List<CatalogTrack>) -> Unit,
  val createPlaylist: (List<CatalogTrack>) -> Unit,
  val addSongsToPlaylist: (CatalogPlaylist, List<CatalogTrack>) -> Unit,
  val setArtistHidden: (String, Boolean) -> Unit,
)

internal val LocalTvContextMenuActions = compositionLocalOf<TvContextMenuActions?> { null }

internal fun showTvTrackMenu(
  actions: TvContextMenuActions?,
  track: CatalogTrack,
  queue: List<CatalogTrack>,
) {
  if (actions == null) return
  val artists = displayArtistNames(track)
    .ifEmpty { listOf(displayArtist(track)) }
    .map(String::trim)
    .filter(String::isNotBlank)
    .distinctBy { it.lowercase() }
  val subtitle = listOf(displayArtist(track), track.album)
    .filter { it.isNotBlank() }
    .joinToString(" \u00b7 ")
  val items = buildList {
    add(
      TvContextAction(
        label = "Play",
        icon = { Icon(Icons.Filled.PlayArrow, contentDescription = null) },
      ) { actions.play(track, queue, false) },
    )
    add(
      TvContextAction(
        label = "Play next",
        icon = { Icon(Icons.Filled.SkipNext, contentDescription = null) },
      ) { actions.playNext(track) },
    )
    add(
      TvContextAction(
        label = "Add to queue",
        icon = { Icon(Icons.Filled.QueueMusic, contentDescription = null) },
        separatorAfter = true,
      ) { actions.addToQueue(listOf(track)) },
    )
    add(
      TvContextAction(
        label = "Save to playlist\u2026",
        icon = { Icon(Icons.Filled.PlaylistAdd, contentDescription = null) },
      ) { actions.saveToPlaylist(listOf(track)) },
    )
    add(
      TvContextAction(
        label = "New playlist\u2026",
        icon = { Icon(Icons.Filled.Add, contentDescription = null) },
        separatorAfter = artists.isNotEmpty() || track.album.isNotBlank(),
      ) { actions.createPlaylist(listOf(track)) },
    )
    artists.forEachIndexed { index, name ->
      add(
        TvContextAction(
          label = "Go to $name",
          icon = { Icon(Icons.Filled.Person, contentDescription = null) },
          separatorAfter = index == artists.lastIndex && track.album.isNotBlank(),
        ) { actions.openArtist(name) },
      )
    }
    if (track.album.isNotBlank()) {
      add(
        TvContextAction(
          label = "Go to ${track.album}",
          icon = { Icon(Icons.Filled.Album, contentDescription = null) },
        ) { actions.openAlbumForTrack(track) },
      )
    }
  }
  actions.open(TvContextSpec(track.title, subtitle, items))
}

internal fun showTvAlbumMenu(
  actions: TvContextMenuActions?,
  album: CatalogAlbum,
) {
  if (actions == null) return
  val artists = albumArtistNames(album)
    .map(String::trim)
    .filter(String::isNotBlank)
    .distinctBy { it.lowercase() }
  val items = buildList {
    add(
      TvContextAction(
        label = "Play album",
        icon = { Icon(Icons.Filled.PlayArrow, contentDescription = null) },
      ) {
        album.tracks.firstOrNull()?.let { actions.play(it, album.tracks, false) }
      },
    )
    add(
      TvContextAction(
        label = "Shuffle album",
        icon = { Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = null) },
        separatorAfter = true,
      ) {
        album.tracks.randomOrNull()?.let { actions.play(it, album.tracks, true) }
      },
    )
    add(
      TvContextAction(
        label = "Add album to queue",
        icon = { Icon(Icons.Filled.QueueMusic, contentDescription = null) },
        separatorAfter = true,
      ) { actions.addToQueue(album.tracks) },
    )
    add(
      TvContextAction(
        label = "Save to playlist\u2026",
        icon = { Icon(Icons.Filled.PlaylistAdd, contentDescription = null) },
      ) { actions.saveToPlaylist(album.tracks) },
    )
    add(
      TvContextAction(
        label = "New playlist\u2026",
        icon = { Icon(Icons.Filled.Add, contentDescription = null) },
        separatorAfter = artists.isNotEmpty(),
      ) { actions.createPlaylist(album.tracks) },
    )
    artists.forEach { name ->
      add(
        TvContextAction(
          label = "Go to $name",
          icon = { Icon(Icons.Filled.Person, contentDescription = null) },
        ) { actions.openArtist(name) },
      )
    }
  }
  actions.open(TvContextSpec(album.title, album.artist, items))
}

internal fun showTvArtistMenu(
  actions: TvContextMenuActions?,
  artist: CatalogArtist,
) {
  if (actions == null) return
  val items = buildList {
    add(
      TvContextAction(
        label = "Play artist",
        icon = { Icon(Icons.Filled.PlayArrow, contentDescription = null) },
      ) {
        artist.tracks.firstOrNull()?.let { actions.play(it, artist.tracks, false) }
      },
    )
    add(
      TvContextAction(
        label = "Shuffle artist",
        icon = { Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = null) },
        separatorAfter = true,
      ) {
        artist.tracks.randomOrNull()?.let { actions.play(it, artist.tracks, true) }
      },
    )
    add(
      TvContextAction(
        label = "Add artist to queue",
        icon = { Icon(Icons.Filled.QueueMusic, contentDescription = null) },
        separatorAfter = true,
      ) { actions.addToQueue(artist.tracks) },
    )
    add(
      TvContextAction(
        label = "Save to playlist\u2026",
        icon = { Icon(Icons.Filled.PlaylistAdd, contentDescription = null) },
      ) { actions.saveToPlaylist(artist.tracks) },
    )
    add(
      TvContextAction(
        label = "New playlist\u2026",
        icon = { Icon(Icons.Filled.Add, contentDescription = null) },
        separatorAfter = true,
      ) { actions.createPlaylist(artist.tracks) },
    )
    add(
      TvContextAction(
        label = "Hide from artist list",
        icon = { Icon(Icons.Filled.VisibilityOff, contentDescription = null) },
      ) { actions.setArtistHidden(artist.name, true) },
    )
  }
  actions.open(
    TvContextSpec(
      artist.name,
      "${albumCount(ownedArtistAlbums(artist.name, artist.tracks).size)} \u00b7 " +
        songCount(artist.tracks.size),
      items,
    ),
  )
}

internal fun showTvPlaylistMenu(
  actions: TvContextMenuActions?,
  playlist: CatalogPlaylist,
  tracks: List<CatalogTrack>,
) {
  if (actions == null) return
  val subtitle = buildString {
    append(songCount(tracks.size))
    if (playlist.pinned) append(" \u00b7 Pinned")
    append(if (playlist.smart) " \u00b7 Smart playlist" else " \u00b7 Playlist")
  }
  val items = buildList {
    add(
      TvContextAction(
        label = "Play playlist",
        icon = { Icon(Icons.Filled.PlayArrow, contentDescription = null) },
      ) {
        tracks.firstOrNull()?.let { actions.play(it, tracks, false) }
      },
    )
    add(
      TvContextAction(
        label = "Shuffle playlist",
        icon = { Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = null) },
        separatorAfter = true,
      ) {
        tracks.randomOrNull()?.let { actions.play(it, tracks, true) }
      },
    )
    add(
      TvContextAction(
        label = "Add to queue",
        icon = { Icon(Icons.Filled.QueueMusic, contentDescription = null) },
      ) { actions.addToQueue(tracks) },
    )
    if (!playlist.smart && !playlist.localOnly) {
      add(
        TvContextAction(
          label = "Add songs",
          icon = { Icon(Icons.Filled.Add, contentDescription = null) },
        ) { actions.addSongsToPlaylist(playlist, tracks) },
      )
    }
  }
  actions.open(TvContextSpec(playlist.name, subtitle, items))
}

internal fun buildTvQueueContextSpec(
  title: String,
  subtitle: String,
  index: Int,
  currentIndex: Int,
  count: Int,
  onPlayNow: () -> Unit,
  onMoveUp: () -> Unit,
  onMoveDown: () -> Unit,
  onRemove: () -> Unit,
): TvContextSpec {
  val actions = buildList {
    add(
      TvContextAction(
        label = "Play now",
        icon = { Icon(Icons.Filled.PlayArrow, contentDescription = null) },
      ) { onPlayNow() },
    )
    if (index != currentIndex) {
      if (index > 0) {
        add(
          TvContextAction(
            label = "Move up",
            icon = { Icon(Icons.Filled.KeyboardArrowUp, contentDescription = null) },
          ) { onMoveUp() },
        )
      }
      if (index < count - 1) {
        add(
          TvContextAction(
            label = "Move down",
            icon = { Icon(Icons.Filled.KeyboardArrowDown, contentDescription = null) },
          ) { onMoveDown() },
        )
      }
      add(
        TvContextAction(
          label = "Remove from queue",
          icon = { Icon(Icons.Filled.Delete, contentDescription = null) },
        ) { onRemove() },
      )
    }
  }
  return TvContextSpec(title, subtitle, actions)
}

@Composable
internal fun TvAddSongsDialog(
  playlistName: String,
  tracks: List<CatalogTrack>,
  onDismiss: () -> Unit,
  onAdd: (List<CatalogTrack>) -> Unit,
) {
  TrackTvDialogWindow()
  var query by remember { mutableStateOf("") }
  var selected by remember(playlistName) { mutableStateOf(emptySet<String>()) }
  val searchFocus = remember { FocusRequester() }
  LaunchedEffect(Unit) { runCatching { searchFocus.requestFocus() } }
  val shown = remember(tracks, query) {
    val term = query.trim()
    if (term.isEmpty()) tracks
    else tracks.filter { track ->
      listOf(track.title, track.artist, track.album, track.albumArtist)
        .any { it.contains(term, ignoreCase = true) }
    }
  }
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
  ) {
    Box(Modifier.fillMaxSize().padding(40.dp), contentAlignment = Alignment.Center) {
      Surface(
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = RoundedCornerShape(22.dp),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.55f)),
        tonalElevation = 6.dp,
        modifier = Modifier.widthIn(max = 760.dp).fillMaxWidth().heightIn(max = 720.dp),
      ) {
        Column(Modifier.padding(24.dp)) {
          Text("Add songs to $playlistName", fontSize = 24.sp, fontWeight = FontWeight.Bold)
          OutlinedTextField(
            value = query,
            onValueChange = { query = it.take(80) },
            singleLine = true,
            label = { Text("Search songs") },
            modifier = Modifier.fillMaxWidth().padding(top = 12.dp).focusRequester(searchFocus),
          )
          if (shown.isEmpty()) {
            Text(
              "No songs match.",
              fontSize = 17.sp,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              modifier = Modifier.padding(vertical = 24.dp),
            )
          } else {
            Column(
              Modifier.fillMaxWidth().weight(1f, fill = false)
                .verticalScroll(rememberScrollState())
                .padding(top = 10.dp),
            ) {
              shown.forEach { track ->
                val checked = track.id in selected
                Row(
                  Modifier.fillMaxWidth()
                    .tvFocusRing(RoundedCornerShape(10.dp))
                    .clickable {
                      selected = if (checked) selected - track.id else selected + track.id
                    }
                    .padding(horizontal = 8.dp, vertical = 8.dp),
                  verticalAlignment = Alignment.CenterVertically,
                ) {
                  Checkbox(checked = checked, onCheckedChange = null)
                  Spacer(Modifier.width(10.dp))
                  Column(Modifier.weight(1f)) {
                    Text(track.title, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                      displayArtist(track),
                      fontSize = 13.sp,
                      color = MaterialTheme.colorScheme.onSurfaceVariant,
                      maxLines = 1,
                      overflow = TextOverflow.Ellipsis,
                    )
                  }
                }
              }
            }
          }
          Row(
            Modifier.fillMaxWidth().padding(top = 14.dp),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            OutlinedButton(
              onClick = onDismiss,
              modifier = Modifier.tvFocusRing(RoundedCornerShape(20.dp)),
            ) { Text("Cancel") }
            Spacer(Modifier.width(10.dp))
            Button(
              onClick = { onAdd(tracks.filter { it.id in selected }) },
              enabled = selected.isNotEmpty(),
              modifier = Modifier.tvFocusRing(RoundedCornerShape(20.dp)),
            ) { Text(if (selected.isEmpty()) "Add" else "Add ${selected.size}") }
          }
        }
      }
    }
  }
}

@Composable
internal fun TrackTvDialogWindow() {
  DisposableEffect(Unit) {
    TvDialogWindowState.opened()
    onDispose { TvDialogWindowState.closed() }
  }
}

@Composable
internal fun TvContextMenuDialog(
  spec: TvContextSpec,
  onDismiss: () -> Unit,
) {
  TrackTvDialogWindow()
  val actionCount = spec.actions.size
  val focusers = remember(spec) { List(actionCount) { FocusRequester() } }
  var ignoreInitialKeyUp by remember(spec) { mutableStateOf(true) }
  LaunchedEffect(spec) {
    runCatching { focusers.firstOrNull()?.requestFocus() }
  }
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(
      usePlatformDefaultWidth = false,
      decorFitsSystemWindows = false,
      dismissOnBackPress = true,
      dismissOnClickOutside = true,
    ),
  ) {
    Box(
      modifier = Modifier.fillMaxSize().padding(48.dp),
      contentAlignment = Alignment.Center,
    ) {
      Surface(
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = RoundedCornerShape(22.dp),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.55f)),
        tonalElevation = 6.dp,
        modifier = Modifier
          .widthIn(max = 560.dp)
          .fillMaxWidth()
          .heightIn(max = 720.dp)
          .focusable()
          .focusProperties {
            focusers.firstOrNull()?.let { down = it }
          }
          .onPreviewKeyEvent { event ->
            if (ignoreInitialKeyUp &&
              event.type == KeyEventType.KeyUp &&
              (event.key == Key.DirectionCenter || event.key == Key.Enter)
            ) {
              ignoreInitialKeyUp = false
              true
            } else {
              false
            }
          },
      ) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 20.dp)) {
          Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
              Text(
                text = spec.title,
                fontSize = 24.sp,
                lineHeight = 28.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
              )
              if (spec.subtitle.isNotBlank()) {
                Text(
                  text = spec.subtitle,
                  fontSize = 15.sp,
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                  maxLines = 2,
                  overflow = TextOverflow.Ellipsis,
                  modifier = Modifier.padding(top = 4.dp),
                )
              }
            }
            IconButton(
              onClick = onDismiss,
              modifier = Modifier.tvFocusRing(RoundedCornerShape(50)),
            ) {
              Icon(Icons.Filled.Close, contentDescription = "Close actions")
            }
          }
          HorizontalDivider(
            color = MaterialTheme.colorScheme.outline.copy(alpha = 0.30f),
            modifier = Modifier.padding(top = 12.dp),
          )
          Column(
            Modifier
              .weight(1f, fill = false)
              .verticalScroll(rememberScrollState())
              .padding(top = 8.dp),
          ) {
            spec.actions.forEachIndexed { index, action ->
              key(index, action.label) {
                var focused by remember { mutableStateOf(false) }
                Row(
                  modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 54.dp)
                    .focusRequester(focusers[index])
                    .onFocusChanged { focused = it.isFocused }
                    .background(
                      if (focused) MaterialTheme.colorScheme.primary.copy(alpha = 0.14f)
                      else Color.Transparent,
                      RoundedCornerShape(12.dp),
                    )
                    .border(
                      width = if (focused) 2.dp else 0.dp,
                      color = if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
                      shape = RoundedCornerShape(12.dp),
                    )
                    .clickable {
                      onDismiss()
                      action.onClick()
                    }
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                  verticalAlignment = Alignment.CenterVertically,
                ) {
                  Box(
                    modifier = Modifier
                      .size(36.dp)
                      .background(
                        MaterialTheme.colorScheme.primary.copy(alpha = if (focused) 0.18f else 0.09f),
                        RoundedCornerShape(9.dp),
                      ),
                    contentAlignment = Alignment.Center,
                  ) {
                    action.icon()
                  }
                  Spacer(Modifier.width(16.dp))
                  Text(
                    text = action.label,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.Medium,
                    color = if (focused) MaterialTheme.colorScheme.primary
                    else MaterialTheme.colorScheme.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                  )
                }
              }
              if (action.separatorAfter && index < spec.actions.lastIndex) {
                HorizontalDivider(
                  color = MaterialTheme.colorScheme.outline.copy(alpha = 0.22f),
                  modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
                )
              }
            }
          }
          Row(
            Modifier.fillMaxWidth().padding(top = 12.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Text(
              "OK Select",
              fontSize = 13.sp,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
              "Back Close",
              fontSize = 13.sp,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
          }
        }
      }
    }
  }
}

@Composable
internal fun TvCreatePlaylistDialog(
  trackCount: Int,
  onDismiss: () -> Unit,
  onCreate: (String) -> Unit,
) {
  TrackTvDialogWindow()
  var name by remember { mutableStateOf("") }
  val fieldFocus = remember { FocusRequester() }
  LaunchedEffect(Unit) { runCatching { fieldFocus.requestFocus() } }
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
  ) {
    Box(Modifier.fillMaxSize().padding(48.dp), contentAlignment = Alignment.Center) {
      Surface(
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = RoundedCornerShape(22.dp),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.55f)),
        tonalElevation = 6.dp,
        modifier = Modifier.width(500.dp),
      ) {
        Column(Modifier.padding(24.dp)) {
          Text("New playlist", fontSize = 24.sp, fontWeight = FontWeight.Bold)
          Text(
            "$trackCount song${if (trackCount == 1) "" else "s"} will be added",
            fontSize = 15.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp),
          )
          OutlinedTextField(
            value = name,
            onValueChange = { name = it.take(80) },
            singleLine = true,
            label = { Text("Playlist name") },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            modifier = Modifier
              .fillMaxWidth()
              .padding(top = 16.dp)
              .focusRequester(fieldFocus),
          )
          Row(
            Modifier.fillMaxWidth().padding(top = 18.dp),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically,
          ) {
            OutlinedButton(
              onClick = onDismiss,
              modifier = Modifier.tvFocusRing(RoundedCornerShape(20.dp)),
            ) { Text("Cancel") }
            Spacer(Modifier.width(10.dp))
            Button(
              onClick = { if (name.isNotBlank()) onCreate(name.trim()) },
              enabled = name.isNotBlank(),
              modifier = Modifier.tvFocusRing(RoundedCornerShape(20.dp)),
            ) { Text("Create") }
          }
        }
      }
    }
  }
}
