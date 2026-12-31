package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.OfflinePin
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PlaylistAdd
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient

internal data class ContextActionItem(
  val label: String,
  val onClick: () -> Unit,
  val enabled: Boolean = true,
  /** Small secondary label, such as "Offline" for a disabled quick action. */
  val detail: String = "",
)

/// One track's actions, shared by any screen that shows a track.
///
/// Only actions whose callbacks are supplied are drawn. A caller without a
/// working queue implementation therefore cannot accidentally advertise
/// Play next or Add to queue.
@Composable
internal fun TrackContextSheet(
  track: CatalogTrack,
  onDismiss: () -> Unit,
  onPlay: () -> Unit,
  onPlayNext: (() -> Unit)? = null,
  onAddToQueue: (() -> Unit)? = null,
  quickPlaylistName: String? = null,
  onQuickAddToPlaylist: (() -> Unit)? = null,
  onSaveToPlaylist: (() -> Unit)? = null,
  onCreatePlaylist: (() -> Unit)? = null,
  onOpenArtist: (() -> Unit)? = null,
  onOpenArtists: List<Pair<String, () -> Unit>> = emptyList(),
  onOpenAlbum: (() -> Unit)? = null,
  onDownload: (() -> Unit)? = null,
  onRemoveLocal: (() -> Unit)? = null,
  onInfo: (() -> Unit)? = null,
  onShare: (() -> Unit)? = null,
) {
  val quickActions = buildList {
    onPlayNext?.let { add(ContextActionItem("Play next", it)) }
    onSaveToPlaylist?.let { add(ContextActionItem("Save to playlist", it)) }
    onDownload?.let { add(ContextActionItem("Download", it)) }
    if (onDownload == null && onRemoveLocal == null && track.localUri == null) {
      add(ContextActionItem("Download", {}, enabled = false, detail = "Offline"))
    }
  }
  val actions = buildList {
    add(ContextActionItem("Play", onPlay))
    onRemoveLocal?.let { add(ContextActionItem("Remove offline copy", it)) }
    onAddToQueue?.let { add(ContextActionItem("Add to queue", it)) }
    if (quickPlaylistName != null && onQuickAddToPlaylist != null) {
      add(ContextActionItem("Add to $quickPlaylistName", onQuickAddToPlaylist))
    }
    onCreatePlaylist?.let { add(ContextActionItem("Create playlist", it)) }
    if (onOpenArtists.isNotEmpty()) {
      onOpenArtists.forEach { (name, action) -> add(ContextActionItem("Go to $name", action)) }
    } else {
      onOpenArtist?.let { add(ContextActionItem("Go to ${displayArtist(track).ifBlank { "artist" }}", it)) }
    }
    onOpenAlbum?.let { add(ContextActionItem("Go to ${track.album.ifBlank { "album" }}", it)) }
    onInfo?.let { add(ContextActionItem("Track info", it)) }
    onShare?.let { add(ContextActionItem("Share", it)) }
  }
  ContextSheet(
    title = track.title,
    subtitle = listOf(displayArtist(track), track.album)
      .filter { it.isNotBlank() }
      .joinToString(" \u00b7 "),
    onDismiss = onDismiss,
    quickActions = quickActions,
    actions = actions,
  )
}

/** Actions for one Up Next row. The queue controller supplies the operations. */
@Composable
internal fun QueueRowContextSheet(
  title: String,
  subtitle: String,
  actions: List<ContextActionItem>,
  onDismiss: () -> Unit,
) {
  ContextSheet(
    title = title,
    subtitle = subtitle,
    onDismiss = onDismiss,
    actions = actions,
  )
}

@Composable
internal fun AlbumContextSheet(
  album: List<CatalogTrack>,
  onDismiss: () -> Unit,
  onPlay: () -> Unit,
  onShuffle: () -> Unit,
  onAddToQueue: (() -> Unit)? = null,
  quickPlaylistName: String? = null,
  onQuickAddToPlaylist: (() -> Unit)? = null,
  onSaveToPlaylist: (() -> Unit)? = null,
  onCreatePlaylist: (() -> Unit)? = null,
  onOpenArtist: (() -> Unit)? = null,
  onOpenArtists: List<Pair<String, () -> Unit>> = emptyList(),
  onDownload: (() -> Unit)? = null,
) {
  val first = album.firstOrNull() ?: return
  ContextSheet(
    title = first.album.ifBlank { "Unknown album" },
    subtitle = displayAlbumArtist(first).ifBlank { displayArtist(first) },
    onDismiss = onDismiss,
    actions = buildList {
      add(ContextActionItem("Play album", onPlay))
      add(ContextActionItem("Shuffle album", onShuffle))
      onDownload?.let { add(ContextActionItem("Download album", it)) }
      onAddToQueue?.let { add(ContextActionItem("Add to queue", it)) }
      if (quickPlaylistName != null && onQuickAddToPlaylist != null) {
        add(ContextActionItem("Add to $quickPlaylistName", onQuickAddToPlaylist))
      }
      onSaveToPlaylist?.let { add(ContextActionItem("Save to playlist", it)) }
      onCreatePlaylist?.let { add(ContextActionItem("Create playlist", it)) }
      if (onOpenArtists.isNotEmpty()) {
        onOpenArtists.forEach { (name, action) -> add(ContextActionItem("Go to $name", action)) }
      } else {
        onOpenArtist?.let { add(ContextActionItem("Go to ${displayAlbumArtist(first).ifBlank { first.artist.ifBlank { "artist" } }}", it)) }
      }
    },
  )
}

@Composable
internal fun ArtistContextSheet(
  artist: CatalogArtist,
  onDismiss: () -> Unit,
  onPlay: () -> Unit,
  onShuffle: () -> Unit,
  onAddToQueue: (() -> Unit)? = null,
  onSaveToPlaylist: (() -> Unit)? = null,
  onCreatePlaylist: (() -> Unit)? = null,
  onHide: (() -> Unit)? = null,
) {
  ContextSheet(
    title = artist.name,
    subtitle = "${albumCount(ownedArtistAlbums(artist.name, artist.tracks).size)} \u00b7 ${songCount(artist.tracks.size)}",
    onDismiss = onDismiss,
    actions = buildList {
      add(ContextActionItem("Play artist", onPlay))
      add(ContextActionItem("Shuffle artist", onShuffle))
      onAddToQueue?.let { add(ContextActionItem("Add to queue", it)) }
      onSaveToPlaylist?.let { add(ContextActionItem("Save to playlist", it)) }
      onCreatePlaylist?.let { add(ContextActionItem("Create playlist", it)) }
      onHide?.let { add(ContextActionItem("Hide from artist list", it)) }
    },
  )
}

@Composable
internal fun PlaylistContextSheet(
  playlist: CatalogPlaylist,
  onDismiss: () -> Unit,
  onPlay: () -> Unit,
  onShuffle: () -> Unit,
  onAddToQueue: (() -> Unit)? = null,
  onAddSongs: (() -> Unit)? = null,
  onDownload: (() -> Unit)? = null,
) {
  ContextSheet(
    title = playlist.name,
    subtitle = if (playlist.smart) "Smart playlist" else songCount(playlist.trackIds.size),
    onDismiss = onDismiss,
    actions = buildList {
      add(ContextActionItem("Play playlist", onPlay))
      add(ContextActionItem("Shuffle playlist", onShuffle))
      onDownload?.let { add(ContextActionItem("Download playlist", it)) }
      onAddToQueue?.let { add(ContextActionItem("Add to queue", it)) }
      if (!playlist.smart && !playlist.localOnly) onAddSongs?.let { add(ContextActionItem("Add songs", it)) }
    },
  )
}

@Composable
internal fun PlaylistPickerSheet(
  playlists: List<CatalogPlaylist>,
  onDismiss: () -> Unit,
  onCreateNew: () -> Unit,
  onSelect: (CatalogPlaylist) -> Unit,
) {
  ContextSheet(
    title = "Save to playlist",
    subtitle = "Changes are written to the desktop library.",
    onDismiss = onDismiss,
    actions = buildList {
      add(ContextActionItem("New playlist…", onCreateNew))
      playlists.forEach { playlist ->
        add(ContextActionItem(playlist.name, { onSelect(playlist) }))
      }
    },
  )
}

@Composable
internal fun CreatePlaylistDialog(
  trackCount: Int,
  onDismiss: () -> Unit,
  onCreate: (String) -> Unit,
) {
  var name by remember { mutableStateOf("") }
  AlertDialog(
    onDismissRequest = onDismiss,
    title = { Text("New playlist") },
    text = {
      Column {
        OutlinedTextField(
          value = name,
          onValueChange = { name = it.take(80) },
          label = { Text("Playlist name") },
          singleLine = true,
        )
        if (trackCount > 0) {
          Text(
            "$trackCount song${if (trackCount == 1) "" else "s"} will be added",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.padding(top = 8.dp),
          )
        }
      }
    },
    confirmButton = {
      Button(
        onClick = {
          if (name.isNotBlank()) {
            onCreate(name.trim())
          }
        },
        enabled = name.isNotBlank(),
      ) { Text("Create") }
    },
    dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
  )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AddSongsToPlaylistSheet(
  playlist: CatalogPlaylist,
  tracks: List<CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  onDismiss: () -> Unit,
  onAdd: (List<CatalogTrack>) -> Unit,
) {
  var query by remember { mutableStateOf("") }
  var selected by remember { mutableStateOf(emptySet<String>()) }
  val shown = remember(tracks, query) {
    val term = query.trim()
    if (term.isEmpty()) tracks
    else tracks.filter { track ->
      listOf(track.title, track.artist, track.album, track.albumArtist)
        .any { catalogSearchMatches(it, term) }
    }
  }
  ModalBottomSheet(
    onDismissRequest = onDismiss,
    containerColor = MaterialTheme.colorScheme.surfaceVariant,
    dragHandle = null,
    sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
  ) {
    Column(
      Modifier
        .fillMaxWidth()
        .heightIn(max = 680.dp)
        .navigationBarsPadding()
        .padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 20.dp),
    ) {
      Text(
        "Add to ${playlist.name}",
        color = MaterialTheme.colorScheme.onSurface,
        style = MaterialTheme.typography.titleLarge,
      )
      Spacer(Modifier.height(10.dp))
      CompactSearchField(
        query = query,
        hint = "Search songs",
        onQuery = { query = it },
      )
      LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(top = 8.dp)) {
        items(shown, key = { it.id }) { track ->
          val checked = track.id in selected
          Row(
            Modifier
              .fillMaxWidth()
              .clickable {
                selected = if (checked) selected - track.id else selected + track.id
              }
              .padding(vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Checkbox(
              checked = checked,
              onCheckedChange = {
                selected = if (checked) selected - track.id else selected + track.id
              },
            )
            TrackArtwork(
              client = client,
              host = host,
              token = token,
              trackId = track.id,
              size = 44.dp,
              localUri = track.localUri,
            )
            Column(Modifier.weight(1f).padding(start = 10.dp)) {
              Text(track.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
              Text(
                displayArtist(track),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
              )
            }
          }
        }
      }
      Row(
        Modifier.fillMaxWidth().padding(top = 8.dp),
        horizontalArrangement = Arrangement.End,
        verticalAlignment = Alignment.CenterVertically,
      ) {
        TextButton(onClick = onDismiss) { Text("Cancel") }
        Button(
          onClick = { onAdd(tracks.filter { it.id in selected }) },
          enabled = selected.isNotEmpty(),
        ) { Text(if (selected.isEmpty()) "Add" else "Add ${selected.size}") }
      }
    }
  }
}

@Composable
private fun QuickActionTile(
  action: ContextActionItem,
  modifier: Modifier = Modifier,
  onClick: () -> Unit,
) {
  Column(
    modifier = modifier
      .clip(RoundedCornerShape(18.dp))
      .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f))
      .clickable(
        enabled = action.enabled,
        onClickLabel = action.label,
        onClick = onClick,
      )
      .heightIn(min = 92.dp)
      .padding(horizontal = 8.dp, vertical = 14.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.Center,
  ) {
    val ink = if (action.enabled) {
      MaterialTheme.colorScheme.onSurface
    } else {
      MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.55f)
    }
    Icon(
      contextActionIcon(action.label),
      contentDescription = null,
      tint = if (action.enabled) MaterialTheme.colorScheme.primary else ink,
    )
    Spacer(Modifier.height(8.dp))
    Text(
      action.label,
      color = ink,
      style = MaterialTheme.typography.labelLarge,
      textAlign = TextAlign.Center,
      maxLines = 2,
      overflow = TextOverflow.Ellipsis,
    )
    if (action.detail.isNotBlank()) {
      Text(
        action.detail,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.labelSmall,
        textAlign = TextAlign.Center,
        maxLines = 1,
      )
    }
  }
}

private fun contextActionIcon(label: String): ImageVector {
  val key = label.lowercase()
  return when {
    key == "play" -> Icons.Filled.PlayArrow
    key.contains("remove offline") -> Icons.Filled.OfflinePin
    key.contains("download") -> Icons.Filled.Download
    key.contains("play next") -> Icons.Filled.SkipNext
    key.contains("queue") -> Icons.Filled.QueueMusic
    key.contains("playlist") -> Icons.Filled.PlaylistAdd
    key.contains("artist") || key.contains("credits") -> Icons.Filled.Person
    key.contains("album") -> Icons.Filled.Album
    key.contains("lyrics") -> Icons.Filled.Lyrics
    key.contains("share") -> Icons.Filled.Share
    key.contains("shuffle") -> Icons.Filled.Shuffle
    key.contains("remove") || key.contains("delete") -> Icons.Filled.Delete
    key.contains("info") -> Icons.Filled.Info
    else -> Icons.Filled.ChevronRight
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ContextSheet(
  title: String,
  subtitle: String,
  onDismiss: () -> Unit,
  actions: List<ContextActionItem>,
  quickActions: List<ContextActionItem> = emptyList(),
) {
  ModalBottomSheet(
    onDismissRequest = onDismiss,
    containerColor = MaterialTheme.colorScheme.surface,
    sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
  ) {
    Column(
      Modifier
        .fillMaxWidth()
        .navigationBarsPadding()
        .verticalScroll(rememberScrollState())
        .padding(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 28.dp),
    ) {
      Row(verticalAlignment = Alignment.Top) {
        Column(Modifier.weight(1f)) {
          Text(
            title,
            color = MaterialTheme.colorScheme.onSurface,
            style = MaterialTheme.typography.titleLarge,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
          )
          Text(
            subtitle,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 2.dp),
          )
        }
        IconButton(onClick = onDismiss) {
          Icon(Icons.Filled.Close, contentDescription = "Close actions")
        }
      }
      if (quickActions.isNotEmpty()) {
        Spacer(Modifier.height(16.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
          quickActions.forEach { action ->
            QuickActionTile(action, Modifier.weight(1f)) {
              onDismiss()
              action.onClick()
            }
          }
        }
        Spacer(Modifier.height(18.dp))
      } else {
        Spacer(Modifier.height(8.dp))
      }
      HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f))
      Spacer(Modifier.height(6.dp))
      actions.forEach { action ->
        Row(
          Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .clickable(onClickLabel = action.label) {
              onDismiss()
              action.onClick()
            }
            .heightIn(min = 48.dp)
            .padding(horizontal = 8.dp, vertical = 7.dp),
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Box(
            Modifier
              .size(40.dp)
              .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.13f), CircleShape),
            contentAlignment = Alignment.Center,
          ) {
            Icon(
              contextActionIcon(action.label),
              contentDescription = null,
              tint = MaterialTheme.colorScheme.primary,
              modifier = Modifier.size(22.dp),
            )
          }
          Text(
            action.label,
            color = MaterialTheme.colorScheme.onSurface,
            style = MaterialTheme.typography.bodyLarge,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).padding(start = 14.dp),
          )
        }
      }
    }
  }
}

