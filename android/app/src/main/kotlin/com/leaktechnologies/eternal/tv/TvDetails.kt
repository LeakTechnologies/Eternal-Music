package com.leaktechnologies.eternal.tv

import android.util.Log
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.StarBorder
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import kotlinx.coroutines.delay
import kotlin.math.roundToInt
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.media3.common.Player
import com.leaktechnologies.eternal.R
import com.leaktechnologies.eternal.ui.main.ArtistPortraitFrame
import com.leaktechnologies.eternal.ui.main.ArtworkPalette
import com.leaktechnologies.eternal.ui.main.blend
import com.leaktechnologies.eternal.ui.main.controlInk
import com.leaktechnologies.eternal.ui.main.creditRoleLabel
import com.leaktechnologies.eternal.ui.main.creditRoleOrder
import com.leaktechnologies.eternal.ui.main.playerBackdrop
import com.leaktechnologies.eternal.ui.main.LocalWinterFrost
import com.leaktechnologies.eternal.ui.main.paletteArtworkField
import com.leaktechnologies.eternal.ui.main.playerInk
import com.leaktechnologies.eternal.ui.main.playerSurface
import com.leaktechnologies.eternal.ui.main.readableAccent
import com.leaktechnologies.eternal.ui.main.rememberArtistBackdrop
import com.leaktechnologies.eternal.ui.main.rememberArtistPortrait
import com.leaktechnologies.eternal.ui.main.rememberArtwork
import com.leaktechnologies.eternal.ui.main.rememberArtworkPalette
import com.leaktechnologies.eternal.ui.main.SeekTrack
import com.leaktechnologies.eternal.BuildConfig
import com.leaktechnologies.eternal.perf.PerfAudit
import com.leaktechnologies.eternal.data.ArtistProfile
import com.leaktechnologies.eternal.data.ArtistProfileReply
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.AlternateTitleMode
import com.leaktechnologies.eternal.data.LyricsLine
import com.leaktechnologies.eternal.data.LyricsReply
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.data.TrackCreditsReply
import com.leaktechnologies.eternal.data.activePerformerIds
import com.leaktechnologies.eternal.data.expandPerformerIds
import com.leaktechnologies.eternal.playback.previousOrRestart
import com.leaktechnologies.eternal.ui.main.CatalogAlbum
import com.leaktechnologies.eternal.ui.main.CatalogArtist
import com.leaktechnologies.eternal.ui.main.ClientUiState
import com.leaktechnologies.eternal.ui.main.HostConnection
import com.leaktechnologies.eternal.ui.main.UpdateUiState
import com.leaktechnologies.eternal.ui.main.albumArtworkFallbackId
import com.leaktechnologies.eternal.ui.main.albumKey
import com.leaktechnologies.eternal.ui.main.prefetchArtwork
import com.leaktechnologies.eternal.ui.main.ArtistPlayWindow
import com.leaktechnologies.eternal.ui.main.albumCount
import com.leaktechnologies.eternal.ui.main.albumArtistNames
import com.leaktechnologies.eternal.ui.main.albumDetailMetadata
import com.leaktechnologies.eternal.ui.main.catalogAlbums
import com.leaktechnologies.eternal.ui.main.ownedArtistAlbums
import com.leaktechnologies.eternal.ui.main.discNumber
import com.leaktechnologies.eternal.ui.main.catalogName
import com.leaktechnologies.eternal.ui.main.displayAlbumArtist
import com.leaktechnologies.eternal.ui.main.displayArtist
import com.leaktechnologies.eternal.ui.main.LocalAlternateTitleMode
import com.leaktechnologies.eternal.ui.main.trackDisplayTitle
import com.leaktechnologies.eternal.ui.main.displayCreditSegments
import com.leaktechnologies.eternal.ui.main.PerformerLegend
import com.leaktechnologies.eternal.ui.main.UnderlinedLyricText
import com.leaktechnologies.eternal.ui.main.rememberPerformerColors
import com.leaktechnologies.eternal.ui.main.songCount
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice
import com.leaktechnologies.eternal.ui.theme.themePreviewColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal enum class TvRankedShelfKind { PopularSongs, PopularArtists, PopularAlbums, NewReleases }

internal sealed interface TvDetail {
  data class Album(val album: CatalogAlbum) : TvDetail
  data class Artist(val artist: CatalogArtist) : TvDetail
  data class Playlist(val playlist: CatalogPlaylist) : TvDetail
  data class RankedShelf(
    val kind: TvRankedShelfKind,
    val title: String,
    val tracks: List<CatalogTrack> = emptyList(),
    val artists: List<CatalogArtist> = emptyList(),
    val albums: List<CatalogAlbum> = emptyList(),
  ) : TvDetail
  data object Settings : TvDetail
}

/**
 * Album artwork uses the square CD frame. The source is fitted, never cropped,
 * so a non-square scan is letterboxed inside that boundary instead of changing
 * the cover geometry or spilling past it.
 */
@Composable
internal fun TvArtwork(
  client: SyncClient,
  host: String,
  token: String,
  trackId: String,
  width: Dp,
  shape: Shape,
  localUri: String? = null,
) {
  // Request only the pixels this tile can actually show. A 52 dp menu row
  // used to ask for a 640 px decode, which made every screen transition fight
  // for the same network and bitmap cache.
  val density = LocalDensity.current
  val px = remember(width, density) {
    (width.value * density.density).roundToInt().coerceIn(64, 640)
  }
  val art = rememberArtwork(client, host, token, trackId, px, localUri)
  Box(
    Modifier.width(width)
      .aspectRatio(1f)
      .clip(shape)
      .background(MaterialTheme.colorScheme.surfaceVariant),
    contentAlignment = Alignment.Center,
  ) {
    if (art != null) {
      Image(bitmap = art, contentDescription = null, contentScale = ContentScale.Fit,
        modifier = Modifier.fillMaxSize())
    } else {
      Icon(Icons.Filled.MusicNote, contentDescription = null,
        tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(28.dp))
    }
  }
}

@Composable
internal fun TvConnectionDot(connection: HostConnection) {
  val color = when (connection) {
    HostConnection.Online -> Color(0xFF53C76A)
    HostConnection.Checking -> Color(0xFFFFC857)
    HostConnection.Offline -> Color(0xFFE57373)
  }
  Box(Modifier.size(9.dp).background(color, CircleShape))
}

@Composable
internal fun TvArtBackdrop(
  art: androidx.compose.ui.graphics.ImageBitmap?,
  animated: Boolean = false,
  active: Boolean = false,
  paletteKey: String? = null,
  slot: LavaSlot = LavaSlot.DETAIL,
  scrimInShader: Boolean = false,
  scrimTone: Color = Color.Transparent,
  scrimAlphas: List<Float> = emptyList(),
  content: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit,
) {
  val palette = rememberArtworkPalette(art, paletteKey)
  val background = MaterialTheme.colorScheme.background
  // Before the cover arrives, the field is the theme, not the black background.
  // Waiting for the artwork palette is what made the player and album pages
  // look empty for several seconds on a cold or uncached track.
  val themePrimary = MaterialTheme.colorScheme.primary
  val themeSecondary = MaterialTheme.colorScheme.secondary
  val themeTertiary = MaterialTheme.colorScheme.tertiary
  val themeVibrant = remember(themePrimary, background) { themePrimary.blend(background, 0.45f) }
  val themeMuted = remember(themeSecondary, background) { themeSecondary.blend(background, 0.45f) }
  val themeAccent = remember(themeTertiary, background) { themeTertiary.blend(background, 0.55f) }
  val vibrant = remember(palette, background, themeVibrant) {
    palette?.vibrant?.let { playerBackdrop(it, background) } ?: themeVibrant
  }
  val muted = remember(palette, background, themeMuted) {
    palette?.muted?.let { playerBackdrop(it, background) } ?: themeMuted
  }
  val accent = readableAccent(
    palette?.muted?.blend(Color.White, 0.55f) ?: themeAccent,
    background,
  )
  val lavaColors = remember(palette, vibrant, muted, accent, themeVibrant, themeMuted, themeAccent) {
    // The background is the scrim/clear colour, not a lava centre. Feeding it
    // into the palette lets a black cover field swallow the coloured tones.
    palette?.colors.orEmpty().take(8).ifEmpty {
      listOf(themeVibrant, themeMuted, themeAccent, themePrimary, themeSecondary)
    }
  }
  val animatedVibrant by animateColorAsState(vibrant, tween(900), label = "backdrop-vibrant")
  val animatedMuted by animateColorAsState(muted, tween(900), label = "backdrop-muted")
  val animatedAccent by animateColorAsState(accent, tween(900), label = "backdrop-accent")
  Box(
    Modifier.fillMaxSize().clipToBounds().then(
      if (animated) Modifier else Modifier.background(background),
    ),
  ) {
    if (animated) {
      LavaOverlay(
        slot = slot,
        // Pass the target colours directly; the renderer owns the 900 ms
        // crossfade. Animating here as well retargeted the shader every frame
        // and made the colour transition jump.
        colors = lavaColors,
        background = background,
        active = active,
        speed = 0.55f,
        dim = 0f,
        detail = 1f,
        renderWidth = TvLavaRenderWidth,
        renderHeight = TvLavaRenderHeight,
        scrimTone = scrimTone,
        scrimAlphas = scrimAlphas,
      )
    } else {
      ClearLavaOverlay(slot)
      TvStaticArtBackdrop(
        vibrant = animatedVibrant,
        muted = animatedMuted,
        accent = animatedAccent,
        background = background,
      )
    }
    if (!scrimInShader) {
      Box(
        Modifier.fillMaxSize().background(
          Brush.verticalGradient(
            listOf(Color.White.copy(alpha = 0.025f), Color.Transparent, Color.Transparent),
          ),
        ),
      )
    }
    content()
  }
}

@Composable
private fun TvStaticArtBackdrop(
  vibrant: Color,
  muted: Color,
  accent: Color,
  background: Color,
) {
  Box(Modifier.fillMaxSize().paletteArtworkField(vibrant, muted, accent, background))
}

/**
 * A conservative darkening envelope derived from the artwork palette, not from
 * a per-frame pixel readback. Using the brightest tones keeps the treatment
 * stable across the whole animation and prevents foreground flicker.
 */
internal fun artworkContrastAlpha(palette: ArtworkPalette?): Float {
  val tones = palette?.colors.orEmpty() +
    listOfNotNull(palette?.vibrant, palette?.muted, palette?.light)
  if (tones.isEmpty()) return 0.12f
  val average = tones.map { it.luminance() }.average().toFloat()
  val peak = tones.maxOf { it.luminance() }
  val luminance = average * 0.55f + peak * 0.45f
  return 0.16f + ((luminance - 0.16f) / 0.74f).coerceIn(0f, 1f) * 0.34f
}

@Composable
private fun TvDetailContrastScrim(
  palette: ArtworkPalette?,
  background: Color,
  strength: Float = 1f,
) {
  val alpha by animateFloatAsState(
    targetValue = remember(palette, strength) { artworkContrastAlpha(palette) * strength },
    animationSpec = tween(600),
    label = "tvDetailScrim",
  )
  Box(
    Modifier.fillMaxSize().background(
      Brush.verticalGradient(
        0.00f to background.copy(alpha = alpha * 0.72f),
        0.38f to background.copy(alpha = alpha * 0.80f),
        1.00f to background.copy(alpha = alpha * 0.90f),
      ),
    ),
  )
}

@Composable
internal fun TvAlbumDetail(
  album: CatalogAlbum,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  showAlbumYear: Boolean = true,
  onBack: () -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
  onOpenArtist: (String) -> Unit,
) {
  val tracks = album.tracks
  val discs = remember(tracks) { tracks.groupBy(::discNumber).toSortedMap() }
  val totalDuration = remember(tracks) {
    if (tracks.isEmpty() || tracks.any { it.durationMs == null || it.durationMs <= 0 }) {
      null
    } else {
      tracks.sumOf { it.durationMs ?: 0 }
    }
  }
  // The album header names the release's album artist, not every performer
  // credited on its tracks. A composite album-artist tag still becomes one
  // clickable credit per act instead of one combined artist.
  val albumArtists = remember(album) { albumArtistNames(album) }
  val listState = rememberLazyListState()
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  val art = rememberArtwork(client, host, token, tracks.first().id, 960, tracks.first().localUri)
  val paletteKey = remember(album) { albumKey(tracks.first()).stableId }
  val palette = rememberArtworkPalette(art, paletteKey)
  val pageBackground = MaterialTheme.colorScheme.background
  val themePrimary = MaterialTheme.colorScheme.primary
  val fallbackSelection = MaterialTheme.colorScheme.primaryContainer
  val controlAccent = remember(palette, pageBackground, themePrimary) {
    readableAccent(palette?.vibrant?.blend(Color.White, 0.55f) ?: themePrimary, pageBackground)
  }
  val controlTextInk = remember(controlAccent) { controlInk(controlAccent) }
  val selectionFill = remember(palette, pageBackground, fallbackSelection) {
    palette?.vibrant?.blend(pageBackground, 0.42f) ?: fallbackSelection
  }
  val selectionInk = remember(selectionFill) { controlInk(selectionFill) }
  TvArtBackdrop(art, paletteKey = paletteKey) {
    // The album page is a working track list, not a full-bleed hero. Keep the
    // artwork tint but let more of the field through so a pale sleeve does not
    // collapse into a black surface behind the rows.
    TvDetailContrastScrim(palette, pageBackground, strength = 0.45f)
    Column(Modifier.fillMaxSize().padding(horizontal = 42.dp, vertical = 10.dp)) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack, modifier = Modifier.tvFocusRing(CircleShape)) {
          Icon(
            Icons.Filled.ArrowBack,
            contentDescription = "Back to albums",
            tint = controlAccent,
          )
        }
        Text("Album", fontSize = 13.sp, fontWeight = FontWeight.SemiBold,
          modifier = Modifier.padding(start = 8.dp))
      }
      Row(verticalAlignment = Alignment.Top, modifier = Modifier.padding(top = 2.dp)) {
        TvArtwork(client, host, token, tracks.first().id, 160.dp,
          RoundedCornerShape(12.dp), tracks.first().localUri)
        Column(Modifier.padding(start = 20.dp)) {
          TvRolloverText(
            text = album.title,
            active = true,
            fontSize = 20.sp,
            lineHeight = 24.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 2,
          )
          Row(
            Modifier.fillMaxWidth().padding(top = 4.dp),
            verticalAlignment = Alignment.Top,
          ) {
            albumArtists.forEachIndexed { index, name ->
              if (index > 0) {
                Text(" \u00b7 ", fontSize = 18.sp, lineHeight = 22.sp,
                  color = MaterialTheme.colorScheme.onSurfaceVariant)
              }
              TvPlayerLink(name, fontSize = 18.sp, lineHeight = 22.sp) {
                onOpenArtist(name)
              }
            }
          }
          Text(
            albumDetailMetadata(
              songTotal = tracks.size,
              discTotal = discs.size,
              durationMs = totalDuration,
              year = if (showAlbumYear) album.year else null,
            ),
            fontSize = 14.sp,
            color = controlAccent,
            modifier = Modifier.padding(top = 2.dp),
          )
          Row(horizontalArrangement = Arrangement.spacedBy(10.dp),
            modifier = Modifier.padding(top = 8.dp)) {
            Button(
              onClick = { tracks.firstOrNull()?.let { onPlay(it, tracks, false) } },
              modifier = Modifier.height(42.dp).tvFocusRing(RoundedCornerShape(20.dp)).focusRequester(firstFocus),
              colors = ButtonDefaults.buttonColors(
                containerColor = controlAccent,
                contentColor = controlTextInk,
              ),
            ) {
              Icon(Icons.Filled.PlayArrow, contentDescription = null)
              Spacer(Modifier.width(8.dp)); Text("Play")
            }
            OutlinedButton(
              onClick = {
                tracks.randomOrNull()?.let { onPlay(it, tracks, true) }
              },
              modifier = Modifier.height(42.dp).tvFocusRing(RoundedCornerShape(20.dp)),
              border = BorderStroke(1.dp, controlAccent),
              colors = ButtonDefaults.outlinedButtonColors(contentColor = controlAccent),
            ) {
              Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = null)
              Spacer(Modifier.width(8.dp)); Text("Shuffle")
            }
          }
        }
      }
      Text("Tracks", fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(top = 4.dp, bottom = 2.dp))
      LazyColumn(
        state = listState,
        modifier = Modifier.weight(1f),
        contentPadding = PaddingValues(top = 4.dp, bottom = 48.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
      ) {
        discs.forEach { (disc, group) ->
          if (discs.size > 1 && disc > 1) {
            item("disc-$disc") {
              Text(
                "Disc $disc",
                fontSize = 18.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(top = 10.dp, bottom = 2.dp),
              )
            }
          }
          itemsIndexed(group, key = { _, track -> track.id }) { index, track ->
            var focused by remember { mutableStateOf(false) }
            val rowInk = if (focused) selectionInk else MaterialTheme.colorScheme.onSurface
            val rowSecondaryInk = if (focused) {
              selectionInk.copy(alpha = 0.78f)
            } else {
              MaterialTheme.colorScheme.onSurfaceVariant
            }
            Row(
              Modifier.fillMaxWidth()
                .onFocusChanged { focused = it.isFocused }
                .background(
                  if (focused) selectionFill else Color.Transparent,
                  RoundedCornerShape(8.dp),
                )
                .border(
                  if (focused) 2.dp else 0.dp,
                  if (focused) controlAccent else Color.Transparent,
                  RoundedCornerShape(8.dp),
                )
                .tvContextClickable(
                  onClick = { if (!contextMenuOpen.value) onPlay(track, tracks, false) },
                  onLongClick = { showTvTrackMenu(menuActions, track, tracks) },
                )
                .padding(horizontal = 16.dp, vertical = 6.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Text((track.trackNumber ?: (index + 1)).toString().padStart(2, '0'),
                fontSize = 14.sp, color = rowSecondaryInk,
                modifier = Modifier.width(40.dp))
              Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                  TvRolloverText(
                    text = trackDisplayTitle(track, LocalAlternateTitleMode.current),
                    active = focused,
                    fontSize = 18.sp,
                    color = rowInk,
                    modifier = Modifier.weight(1f, fill = false),
                    fillWidth = false,
                  )
                  if (com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
                    com.leaktechnologies.eternal.ui.main.ExplicitBadge(
                      modifier = Modifier.padding(start = 6.dp),
                      size = 14.dp,
                      tint = rowSecondaryInk,
                    )
                  }
                }
                TvRolloverText(
                  text = displayArtist(track),
                  active = focused,
                  fontSize = 13.sp,
                  color = rowSecondaryInk,
                )
              }
              track.durationMs?.takeIf { it > 0 }?.let {
                Text("${it / 60000}:${((it / 1000) % 60).toString().padStart(2, '0')}",
                  fontSize = 13.sp, color = rowSecondaryInk)
              }
            }
          }
        }
      }
    }
  }
}

internal fun playlistArtworkPx(widthDp: Float, density: Float, trackCount: Int): Int {
  val full = (widthDp * density).roundToInt().coerceIn(64, 640)
  // A four-cover collage shows each sleeve at half the tile width; requesting
  // a full-tile 640 px derivative for every corner wasted bandwidth and cache.
  return if (trackCount >= 4) (full / 2).coerceAtLeast(64) else full
}

@Composable
internal fun TvPlaylistArtwork(
  client: SyncClient,
  host: String,
  token: String,
  playlist: CatalogPlaylist,
  width: Dp,
  shape: Shape,
) {
  val ids = if (playlist.coverTrackId == null) playlist.trackIds
  else listOf(playlist.coverTrackId) + playlist.trackIds
  val first = ids.getOrNull(0)
  val second = ids.getOrNull(1)
  val third = ids.getOrNull(2)
  val fourth = ids.getOrNull(3)
  val density = LocalDensity.current
  val artworkPx = remember(width, density, ids.size) {
    playlistArtworkPx(width.value, density.density, ids.size)
  }
  val a0 = if (first != null) rememberArtwork(client, host, token, first, artworkPx) else null
  val a1 = if (second != null) rememberArtwork(client, host, token, second, artworkPx) else null
  val a2 = if (third != null) rememberArtwork(client, host, token, third, artworkPx) else null
  val a3 = if (fourth != null) rememberArtwork(client, host, token, fourth, artworkPx) else null
  val artwork = listOfNotNull(a0, a1, a2, a3)
  Box(
    Modifier.width(width).aspectRatio(1f).clip(shape)
      .background(Brush.linearGradient(listOf(MaterialTheme.colorScheme.primary.copy(alpha = 0.5f), Color(0xFF15211F)))),
    contentAlignment = Alignment.Center,
  ) {
    when {
      artwork.size >= 4 -> Column(Modifier.fillMaxSize()) {
        Row(Modifier.weight(1f)) {
          PlaylistTile(a0); PlaylistTile(a1)
        }
        Row(Modifier.weight(1f)) {
          PlaylistTile(a2); PlaylistTile(a3)
        }
      }
      artwork.isNotEmpty() -> Image(
        bitmap = artwork.first(),
        contentDescription = null,
        contentScale = ContentScale.Crop,
        modifier = Modifier.fillMaxSize(),
      )
      else -> Icon(Icons.Filled.QueueMusic, contentDescription = "Playlist",
        tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(width * 0.32f))
    }
  }
}

@Composable
private fun androidx.compose.foundation.layout.RowScope.PlaylistTile(bitmap: androidx.compose.ui.graphics.ImageBitmap?) {
  Box(Modifier.weight(1f).fillMaxHeight().background(Color.Black.copy(alpha = 0.18f))) {
    if (bitmap != null) {
      Image(bitmap = bitmap, contentDescription = null, contentScale = ContentScale.Crop,
        modifier = Modifier.fillMaxSize())
    }
  }
}

@Composable
internal fun TvPlaylistDetail(
  playlist: CatalogPlaylist,
  allTracks: List<CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onBack: () -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
) {
  val byId = remember(allTracks) { allTracks.associateBy { it.id } }
  val tracks = remember(playlist, allTracks) { playlist.trackIds.mapNotNull(byId::get) }
  val listState = rememberLazyListState()
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  val art = rememberArtwork(client, host, token, tracks.firstOrNull()?.id.orEmpty(), 960)
  TvArtBackdrop(art) {
    Column(Modifier.fillMaxSize().padding(horizontal = 42.dp, vertical = 8.dp)) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack, modifier = Modifier.tvFocusRing(CircleShape)) {
          Icon(Icons.Filled.ArrowBack, contentDescription = "Back to playlists")
        }
        Text("Playlist", fontSize = 13.sp, fontWeight = FontWeight.SemiBold,
          modifier = Modifier.padding(start = 10.dp))
      }
      Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 4.dp)) {
        TvPlaylistArtwork(client, host, token, playlist, 144.dp, RoundedCornerShape(10.dp))
        Column(Modifier.padding(start = 28.dp)) {
          Text(if (playlist.smart) "SMART PLAYLIST" else "PLAYLIST", fontSize = 12.sp,
            letterSpacing = 2.sp, color = MaterialTheme.colorScheme.primary)
          TvRolloverText(
            text = playlist.name,
            active = true,
            fontSize = 22.sp,
            lineHeight = 27.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 2,
          )
          Text(songCount(tracks.size), fontSize = 13.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 3.dp))
          Row(horizontalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.padding(top = 8.dp)) {
            Button(
              onClick = { tracks.firstOrNull()?.let { onPlay(it, tracks, false) } },
              modifier = Modifier.height(40.dp).tvFocusRing(RoundedCornerShape(20.dp)).focusRequester(firstFocus),
            ) {
              Icon(Icons.Filled.PlayArrow, contentDescription = null)
              Spacer(Modifier.width(8.dp)); Text("Play")
            }
            OutlinedButton(
              onClick = { tracks.randomOrNull()?.let { onPlay(it, tracks, true) } },
              modifier = Modifier.height(40.dp).tvFocusRing(RoundedCornerShape(20.dp)),
            ) {
              Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = null)
              Spacer(Modifier.width(8.dp)); Text("Shuffle")
            }
            if (!playlist.smart && !playlist.localOnly) {
              OutlinedButton(
                onClick = { menuActions?.addSongsToPlaylist(playlist, tracks) },
                modifier = Modifier.height(40.dp).tvFocusRing(RoundedCornerShape(20.dp)),
              ) {
                Icon(Icons.Filled.Add, contentDescription = null)
                Spacer(Modifier.width(8.dp)); Text("Add songs")
              }
            }
          }
        }
      }
      Text("Tracks", fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(top = 6.dp, bottom = 1.dp))
      LazyColumn(
        state = listState,
        modifier = Modifier.weight(1f),
        contentPadding = PaddingValues(bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
      ) {
        itemsIndexed(tracks, key = { _, track -> track.id }) { index, track ->
          var focused by remember { mutableStateOf(false) }
          Row(
            Modifier.fillMaxWidth()
              .onFocusChanged { focused = it.isFocused }
              .background(if (focused) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
                RoundedCornerShape(8.dp))
              .border(if (focused) 2.dp else 0.dp,
                if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
                RoundedCornerShape(8.dp))
              .tvContextClickable(
                onClick = { if (!contextMenuOpen.value) onPlay(track, tracks, false) },
                onLongClick = { showTvTrackMenu(menuActions, track, tracks) },
              )
              .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Text((index + 1).toString().padStart(2, '0'), fontSize = 15.sp,
              color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.width(42.dp))
            Column(Modifier.weight(1f)) {
              Row(verticalAlignment = Alignment.CenterVertically) {
                TvRolloverText(
                  text = trackDisplayTitle(track, LocalAlternateTitleMode.current),
                  active = focused,
                  fontSize = 19.sp,
                  modifier = Modifier.weight(1f, fill = false),
                  fillWidth = false,
                )
                if (com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
                  com.leaktechnologies.eternal.ui.main.ExplicitBadge(
                    modifier = Modifier.padding(start = 6.dp),
                    size = 14.dp,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                  )
                }
              }
              TvRolloverText(
                text = displayArtist(track),
                active = focused,
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
              )
            }
            track.durationMs?.takeIf { it > 0 }?.let {
              Text("${it / 60000}:${((it / 1000) % 60).toString().padStart(2, '0')}",
                fontSize = 14.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
          }
        }
      }
    }
  }
}

@Composable
internal fun TvArtistDetail(
  artist: CatalogArtist,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onBack: () -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
  onOpenAlbum: (CatalogAlbum) -> Unit,
  onOpenArtist: (String) -> Unit,
) {
  val context = LocalContext.current
  // External artist profiles are hidden until an owner-supplied application key exists.
  val profile: ArtistProfileReply? = null
  val profileLoading = false
  val profileError = ""
  val albums = remember(artist.tracks) { ownedArtistAlbums(artist.name, artist.tracks) }
  val songs = remember(artist.tracks) {
    artist.tracks.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.title })
  }
  val portrait = rememberArtistPortrait(client, host, token, artist.name, 512, cachedOnly = false)
  val backdrop = rememberArtistBackdrop(client, host, token, artist.name, 960, cachedOnly = false)
  // The portrait is the artwork the viewer sees on this page. Prefer its
  // palette so a wide press/backdrop photo cannot wash the field to white.
  val artistArt = portrait ?: backdrop
  val palette = rememberArtworkPalette(artistArt)
  val pageBackground = MaterialTheme.colorScheme.background
  val themePrimary = MaterialTheme.colorScheme.primary
  val controlAccent = remember(palette, pageBackground, themePrimary) {
    readableAccent(palette?.vibrant?.blend(Color.White, 0.55f) ?: themePrimary, pageBackground)
  }
  val controlTextInk = remember(controlAccent) { controlInk(controlAccent) }
  val listState = rememberLazyListState()
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  val firstAlbumFocus = remember { FocusRequester() }
  val hasProfile = profile?.profile != null
  var showProfile by remember { mutableStateOf(false) }
  val fallbackTrack = artist.tracks.firstOrNull()
  TvArtBackdrop(artistArt, animated = true, active = true) {
    TvDetailContrastScrim(palette, pageBackground, strength = 0.80f)
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.25f)))
    Column(Modifier.fillMaxSize().padding(horizontal = 42.dp, vertical = 14.dp)) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack, modifier = Modifier.tvFocusRing(CircleShape)) {
          Icon(Icons.Filled.ArrowBack, contentDescription = "Back to artists")
        }
        Text("Artist", fontSize = 13.sp, fontWeight = FontWeight.SemiBold,
          modifier = Modifier.padding(start = 10.dp))
      }
      Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.padding(top = 6.dp, bottom = 10.dp),
      ) {
          ArtistPortraitFrame(
            portrait,
            client,
            host,
            token,
            fallbackTrack?.id.orEmpty(),
            fallbackTrack?.localUri,
            Modifier.size(170.dp),
            RoundedCornerShape(12.dp),
          )
        Column(Modifier.padding(start = 28.dp)) {
          Text("ARTIST", fontSize = 14.sp, letterSpacing = 3.sp,
            color = MaterialTheme.colorScheme.primary)
          Text(
            artist.name,
            fontSize = 26.sp,
            lineHeight = 32.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
          )
          Text("${albumCount(albums.size)} · ${songCount(songs.size)}",
            fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 2.dp))
          if (songs.isNotEmpty()) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp),
              modifier = Modifier.padding(top = 12.dp)) {
              Button(
                onClick = { songs.firstOrNull()?.let { onPlay(it, songs, false) } },
                modifier = Modifier.height(44.dp).tvFocusRing(RoundedCornerShape(20.dp)).focusRequester(firstFocus).focusProperties {
                  down = firstAlbumFocus
                },
                colors = ButtonDefaults.buttonColors(
                  containerColor = controlAccent,
                  contentColor = controlTextInk,
                ),
              ) {
                Icon(Icons.Filled.PlayArrow, contentDescription = null)
                Spacer(Modifier.width(8.dp)); Text("Play")
              }
              OutlinedButton(
                onClick = { songs.randomOrNull()?.let { onPlay(it, songs, true) } },
                modifier = Modifier.height(44.dp).tvFocusRing(RoundedCornerShape(20.dp)),
                border = BorderStroke(1.dp, controlAccent),
                colors = ButtonDefaults.outlinedButtonColors(contentColor = controlAccent),
              ) {
                Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = null)
                Spacer(Modifier.width(8.dp)); Text("Shuffle")
              }
              if (hasProfile) {
                OutlinedButton(
                  onClick = { showProfile = true },
                  modifier = Modifier.height(44.dp).tvFocusRing(RoundedCornerShape(20.dp)),
                ) { Text("About artist") }
              }
            }
          }
        }
      }
      LazyColumn(
        state = listState,
        modifier = Modifier.weight(1f),
        contentPadding = PaddingValues(bottom = 48.dp),
        verticalArrangement = Arrangement.spacedBy(0.dp),
      ) {
        item("albums") {
          Text("Albums", fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(top = 6.dp, bottom = 2.dp))
        }
        itemsIndexed(albums.chunked(6), key = { index, _ -> "album-row-$index" }) { rowIndex, row ->
          Row(
            Modifier.fillMaxWidth().padding(top = if (rowIndex == 0) 4.dp else 8.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
          ) {
            row.forEachIndexed { columnIndex, album ->
              val isFirst = rowIndex == 0 && columnIndex == 0
              Box(Modifier.weight(1f), contentAlignment = Alignment.TopCenter) {
                var focused by remember { mutableStateOf(false) }
                Column(
                  Modifier.fillMaxWidth()
                    .let {
                      if (isFirst) {
                        it.focusRequester(firstAlbumFocus).focusProperties {
                          up = firstFocus
                        }
                      } else {
                        it
                      }
                    }
                    .onFocusChanged { focused = it.isFocused }
                    .background(
                      if (focused) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
                      RoundedCornerShape(10.dp),
                    )
                    .border(
                      if (focused) 2.dp else 0.dp,
                      if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
                      RoundedCornerShape(10.dp),
                    )
                    .tvContextClickable(
                      onClick = { if (!contextMenuOpen.value) onOpenAlbum(album) },
                      onLongClick = { showTvAlbumMenu(menuActions, album) },
                    )
                    .padding(8.dp),
                ) {
                  BoxWithConstraints(Modifier.fillMaxWidth()) {
                    TvArtwork(
                      client, host, token, album.tracks.first().id, maxWidth,
                      RoundedCornerShape(8.dp), album.tracks.first().localUri,
                    )
                  }
                  TvSmoothMarqueeText(
                    text = album.title,
                    active = focused,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                    modifier = Modifier.padding(top = 5.dp),
                  )
                  if (album.artist.isNotBlank() &&
                    catalogName(album.artist) != catalogName(artist.name)
                  ) {
                    TvRolloverText(
                      text = album.artist,
                      active = focused,
                      fontSize = 12.sp,
                      color = MaterialTheme.colorScheme.onSurfaceVariant,
                      textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                    )
                  }
                }
              }
            }
            repeat(6 - row.size) { Spacer(Modifier.weight(1f)) }
          }
        }
        item("songs") {
          Text("Songs", fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(top = 6.dp, bottom = 2.dp))
        }
        itemsIndexed(songs, key = { _, track -> track.id }) { _, track ->
          var focused by remember { mutableStateOf(false) }
          Row(
            Modifier.fillMaxWidth()
              .onFocusChanged { focused = it.isFocused }
              .background(if (focused) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
                RoundedCornerShape(8.dp))
              .border(if (focused) 2.dp else 0.dp,
                if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
                RoundedCornerShape(8.dp))
              .tvContextClickable(
                onClick = { if (!contextMenuOpen.value) onPlay(track, songs, false) },
                onLongClick = { showTvTrackMenu(menuActions, track, songs) },
              )
              .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Column(Modifier.weight(1f)) {
              Row(verticalAlignment = Alignment.CenterVertically) {
                TvRolloverText(
                  text = trackDisplayTitle(track, LocalAlternateTitleMode.current),
                  active = focused,
                  fontSize = 19.sp,
                  modifier = Modifier.weight(1f, fill = false),
                  fillWidth = false,
                )
                if (com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
                  com.leaktechnologies.eternal.ui.main.ExplicitBadge(
                    modifier = Modifier.padding(start = 6.dp),
                    size = 14.dp,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                  )
                }
              }
              TvRolloverText(
                text = displayArtist(track),
                active = focused,
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
              )
            }
            track.durationMs?.takeIf { it > 0 }?.let {
              Text("${it / 60000}:${((it / 1000) % 60).toString().padStart(2, '0')}",
                fontSize = 14.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
          }
        }

        item("credits") {
          Text(
            if (profile?.profile != null) {
              "Artist information and images from configured external providers"
            } else {
              "Artist images from a configured external provider"
            },
            fontSize = 12.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
              .focusable()
              .padding(top = 20.dp, bottom = 36.dp),
          )
        }
      }
    }
  }
  if (showProfile) {
    profile?.profile?.let { found ->
      TvArtistInfoOverlay(
        profile = found,
        client = client,
        host = host,
        token = token,
        onDismiss = { showProfile = false },
        onOpenArtist = onOpenArtist,
      )
    }
  }
}

@Composable
private fun TvArtistInfoOverlay(
  profile: ArtistProfile,
  client: SyncClient,
  host: String,
  token: String,
  onDismiss: () -> Unit,
  onOpenArtist: (String) -> Unit,
) {
  TrackTvDialogWindow()
  val closeFocus = remember { FocusRequester() }
  LaunchedEffect(Unit) { runCatching { closeFocus.requestFocus() } }
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false),
  ) {
    Surface(
      color = MaterialTheme.colorScheme.surfaceVariant,
      modifier = Modifier.fillMaxSize().padding(48.dp),
      shape = RoundedCornerShape(20.dp),
    ) {
      Column(
        Modifier.fillMaxSize().padding(36.dp).verticalScroll(rememberScrollState()),
      ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
          TvRolloverText(
            text = "About ${profile.name}",
            active = true,
            fontSize = 32.sp,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.weight(1f),
          )
          OutlinedButton(
            onClick = onDismiss,
            modifier = Modifier.height(48.dp).tvFocusRing(RoundedCornerShape(20.dp)).focusRequester(closeFocus),
          ) { Text("Close") }
        }
        if (profile.bio.isNotBlank()) {
          Text(profile.bio, fontSize = 18.sp, lineHeight = 27.sp,
            color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.padding(top = 18.dp))
        }
        if (profile.tags.isNotEmpty()) {
          Text("Tags", fontSize = 20.sp, fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(top = 24.dp))
          Text(profile.tags.joinToString(" \u00b7 "), fontSize = 17.sp,
            color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(top = 6.dp))
        }
        if (profile.similar.isNotEmpty()) {
          Text("Similar artists", fontSize = 20.sp, fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(top = 24.dp, bottom = 8.dp))
          Row(
            Modifier.fillMaxWidth().height(220.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalAlignment = Alignment.Top,
          ) {
            profile.similar.take(5).forEach { name ->
              TvRelatedArtistCard(name, client, host, token, onDismiss, onOpenArtist)
            }
          }
        }
        if (profile.events.isNotEmpty()) {
          Text("Upcoming concerts", fontSize = 20.sp, fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(top = 24.dp, bottom = 8.dp))
          profile.events.forEach { event ->
            val place = listOf(event.venue, event.city, event.country)
              .filter { it.isNotBlank() }
              .joinToString(", ")
            Column(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
              Text(event.title, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
              val detail = listOf(event.date, place)
                .filter { it.isNotBlank() }
                .joinToString(" \u00b7 ")
              if (detail.isNotBlank()) {
                Text(detail, fontSize = 15.sp,
                  color = MaterialTheme.colorScheme.onSurfaceVariant)
              }
            }
          }
        }
      }
    }
  }
}

@Composable
private fun TvRelatedArtistCard(
  name: String,
  client: SyncClient,
  host: String,
  token: String,
  onDismiss: () -> Unit,
  onOpenArtist: (String) -> Unit,
) {
  val portrait = rememberArtistPortrait(client, host, token, name, 512, cachedOnly = false)
  var focused by remember { mutableStateOf(false) }
  Column(
    Modifier.width(150.dp)
      .border(if (focused) 2.dp else 0.dp,
        if (focused) MaterialTheme.colorScheme.primary else Color.Transparent, RoundedCornerShape(12.dp))
      .onFocusChanged { focused = it.isFocused }
      .clickable {
        onDismiss()
        onOpenArtist(name)
      }
      .padding(8.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
  ) {
    ArtistPortraitFrame(
      portrait,
      client,
      host,
      token,
      fallbackTrackId = "",
      fallbackLocalUri = null,
      modifier = Modifier.size(120.dp),
      shape = RoundedCornerShape(10.dp),
    )
    TvRolloverText(
      text = name,
      active = focused,
      fontSize = 17.sp,
      fontWeight = FontWeight.SemiBold,
      maxLines = 2,
      textAlign = androidx.compose.ui.text.style.TextAlign.Center,
      modifier = Modifier.padding(top = 8.dp),
    )
  }
}

@Composable
private fun TvArtistProfile(
  profile: ArtistProfileReply?,
  loading: Boolean,
  error: String,
  onOpen: () -> Unit,
  modifier: Modifier = Modifier,
) {
  var focused by remember { mutableStateOf(false) }
  Surface(
    color = MaterialTheme.colorScheme.surfaceVariant,
    shape = RoundedCornerShape(12.dp),
    modifier = modifier
      .fillMaxWidth()
      .focusable()
      .clickable(onClick = onOpen)
      .onFocusChanged { focused = it.isFocused }
      .border(
        if (focused) 2.dp else 0.dp,
        if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
        RoundedCornerShape(12.dp),
      ),
  ) {
    Column(Modifier.padding(20.dp)) {
      Text("About", fontSize = 22.sp, fontWeight = FontWeight.SemiBold)
      if (loading && profile == null) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 10.dp)) {
          CircularProgressIndicator(modifier = Modifier.size(22.dp), strokeWidth = 2.dp)
          Text("Looking up artist information…", Modifier.padding(start = 10.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
      }
      val found = profile?.profile
      if (found != null) {
        if (found.bio.isNotBlank()) {
          Text(found.bio, fontSize = 16.sp, lineHeight = 23.sp,
            color = MaterialTheme.colorScheme.onSurface, maxLines = 3, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 10.dp))
          Text("Open full profile  \u203a", fontSize = 14.sp,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(top = 8.dp))
        } else {
          Text("No biography is available for this artist yet.",
            color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 10.dp))
        }
        if (found.tags.isNotEmpty()) {
          Text(
            "Tags \u00b7 ${found.tags.joinToString(" \u00b7 ")}",
            fontSize = 15.sp,
            color = MaterialTheme.colorScheme.primary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 12.dp),
          )
        }
      } else if (profile != null) {
        Text(
          when (profile.status) {
            "disabled" -> profile.message.ifBlank { "Artist information is not configured on the desktop." }
            "not_found" -> profile.message.ifBlank { "No artist information is available for this name." }
            else -> profile.message.ifBlank { "Artist information is unavailable right now." }
          },
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          fontSize = 15.sp,
          modifier = Modifier.padding(top = 10.dp),
        )
      } else if (error.isNotBlank()) {
        Text(error, color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 15.sp,
          modifier = Modifier.padding(top = 10.dp))
      } else if (!loading) {
        Text("Artist information is unavailable.", color = MaterialTheme.colorScheme.onSurfaceVariant,
          fontSize = 15.sp, modifier = Modifier.padding(top = 10.dp))
      }
    }
  }
}

@Composable
internal fun TvSettingsScreen(
  state: ClientUiState.Connected,
  firstFocus: FocusRequester,
  fontChoice: FontChoice,
  themeChoice: ThemeChoice,
  onFontChoiceChange: (FontChoice) -> Unit,
  onThemeChoiceChange: (ThemeChoice) -> Unit,
  showAlbumYear: Boolean,
  onShowAlbumYearChange: (Boolean) -> Unit,
  colourCodedLyrics: Boolean,
  onColourCodedLyricsChange: (Boolean) -> Unit,
  winterFrost: Boolean,
  onWinterFrostChange: (Boolean) -> Unit,
  showDesktopAddress: Boolean,
  onShowDesktopAddressChange: (Boolean) -> Unit,
  ignoreLeadingArtistArticles: Boolean,
  onIgnoreLeadingArtistArticlesChange: (Boolean) -> Unit,
  alternateTitleMode: AlternateTitleMode = AlternateTitleMode.Off,
  onAlternateTitleModeChange: (AlternateTitleMode) -> Unit = {},
  artistPlayWindow: ArtistPlayWindow = ArtistPlayWindow.Month,
  onArtistPlayWindowChange: (ArtistPlayWindow) -> Unit = {},
  hiddenArtists: Set<String>,
  onUnhideArtist: (String) -> Unit,
  update: UpdateUiState,
  onUpdate: () -> Unit,
  onBack: () -> Unit,
  onReconnect: () -> Unit,
  onPairAnother: () -> Unit,
) {
  val context = LocalContext.current
  var themeMenuOpen by remember { mutableStateOf(false) }
  var themeFieldFocused by remember { mutableStateOf(false) }
  var hiddenArtistsOpen by remember { mutableStateOf(false) }
  val themeFocus = remember { FocusRequester() }
  Column(
    Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)
      .verticalScroll(rememberScrollState()).padding(32.dp),
  ) {
    Row(verticalAlignment = Alignment.CenterVertically) {
      var backFocused by remember { mutableStateOf(false) }
      IconButton(
        onClick = onBack,
        modifier = Modifier.focusRequester(firstFocus).focusProperties { down = themeFocus }
          .onFocusChanged { backFocused = it.isFocused }
          .border(
            2.dp,
            if (backFocused) MaterialTheme.colorScheme.primary else Color.Transparent,
            CircleShape,
          ),
      ) {
        Icon(Icons.Filled.ArrowBack, contentDescription = "Back to library")
      }
      Text("Settings", fontSize = 24.sp, fontWeight = FontWeight.Bold,
        modifier = Modifier.padding(start = 12.dp))
    }
    Text("Eternal ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}) - protocol 1",
      fontSize = 15.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
      modifier = Modifier.padding(top = 6.dp))
    Spacer(Modifier.height(20.dp))
    SettingsGroup("Desktop") {
      Row(verticalAlignment = Alignment.CenterVertically) {
        Text(state.catalog.library, fontSize = 20.sp, fontWeight = FontWeight.SemiBold,
          modifier = Modifier.weight(1f))
        TvConnectionDot(state.connection)
        Text(connectionLabel(state.connection), fontSize = 15.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.padding(start = 8.dp))
      }
      Text("Address", fontSize = 14.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 16.dp))
      Text(state.host, fontSize = 18.sp, modifier = Modifier.padding(top = 4.dp))
    }
    SettingsGroup("Appearance") {
      Text("Appearance theme", fontSize = 14.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
      Surface(
        onClick = { themeMenuOpen = !themeMenuOpen },
        color = if (themeMenuOpen) {
          MaterialTheme.colorScheme.primaryContainer
        } else {
          MaterialTheme.colorScheme.surfaceVariant
        },
        contentColor = MaterialTheme.colorScheme.onSurface,
        shape = RoundedCornerShape(10.dp),
        border = BorderStroke(
          if (themeFieldFocused || themeMenuOpen) 2.dp else 1.dp,
          if (themeFieldFocused || themeMenuOpen) {
            MaterialTheme.colorScheme.primary
          } else {
            MaterialTheme.colorScheme.outline
          },
        ),
        modifier = Modifier.fillMaxWidth().padding(top = 8.dp)
          .focusRequester(themeFocus)
          .focusProperties { up = firstFocus }
          .onFocusChanged { themeFieldFocused = it.isFocused },
      ) {
        Row(
          Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 12.dp),
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Column(Modifier.weight(1f)) {
            Text(themeChoice.label, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
            Text(
              if (themeChoice.isDark) "Dark" else "Light",
              fontSize = 13.sp,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
          }
          Icon(
            if (themeMenuOpen) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown,
            contentDescription = if (themeMenuOpen) "Hide themes" else "Show themes",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
          )
        }
      }
      if (themeMenuOpen) {
        TvThemeDropdown(
          current = themeChoice,
          onSelect = {
            onThemeChoiceChange(it)
            themeMenuOpen = false
          },
          onDismiss = { themeMenuOpen = false },
        )
      }
      Text("Saved on this TV. Millennium is desktop-only.",
        fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 8.dp))
      Text("Interface font", fontSize = 14.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 16.dp))
      FontChoice.entries.chunked(3).forEach { row ->
        Row(
          Modifier.fillMaxWidth().padding(top = 8.dp),
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          row.forEach { choice ->
            TvFontChoiceChip(
              choice = choice,
              selected = choice == fontChoice,
              onClick = { onFontChoiceChange(choice) },
            )
          }
        }
      }
      Text("Alternate titles", fontSize = 14.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 16.dp))
      Row(
        Modifier.fillMaxWidth().padding(top = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
      ) {
        AlternateTitleMode.entries.forEach { mode ->
          TvSettingsActionButton(
            onClick = { onAlternateTitleModeChange(mode) },
            outlined = mode != alternateTitleMode,
          ) {
            Text(mode.label)
          }
        }
      }
      Text("Saved on this TV. Off keeps original titles in every layout.",
        fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 8.dp))
    }
    SettingsGroup("Home") {
      Text("Ranking duration", fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
      Text(
        "Sets the play period for Home artists and Popular albums",
        fontSize = 14.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 4.dp),
      )
      ArtistPlayWindow.entries.chunked(3).forEach { row ->
        Row(
          Modifier.fillMaxWidth().padding(top = 8.dp),
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          row.forEach { window ->
            TvSettingsActionButton(
              onClick = { onArtistPlayWindowChange(window) },
              outlined = window != artistPlayWindow,
            ) {
              Text(window.label)
            }
          }
        }
      }
    }
    SettingsGroup("Library") {
      Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(Modifier.weight(1f)) {
          Text("Release year", fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
          Text(
            "Show the release year in album metadata and player titles",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp),
          )
        }
        Checkbox(
          checked = showAlbumYear,
          onCheckedChange = onShowAlbumYearChange,
        )
      }
      Row(
        Modifier.fillMaxWidth().padding(top = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(Modifier.weight(1f)) {
          Text("Colour-coded lyrics", fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
          Text(
            "Use performer colours and a performer rail when lyrics provide attribution",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp),
          )
        }
        Checkbox(
          checked = colourCodedLyrics,
          onCheckedChange = onColourCodedLyricsChange,
        )
      }
      Row(
        Modifier.fillMaxWidth().padding(top = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(Modifier.weight(1f)) {
          Text("Show desktop address", fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
          Text(
            "Show the connected desktop address under the connection state on every screen",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp),
          )
        }
        Checkbox(
          checked = showDesktopAddress,
          onCheckedChange = onShowDesktopAddressChange,
        )
      }
      Row(
        Modifier.fillMaxWidth().padding(top = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(Modifier.weight(1f)) {
          Text("Ignore leading articles", fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
          Text(
            "Sort The Supremes under S without changing the displayed name",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp),
          )
        }
        Checkbox(
          checked = ignoreLeadingArtistArticles,
          onCheckedChange = onIgnoreLeadingArtistArticlesChange,
        )
      }
    }
    SettingsGroup("Update") {
      Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        TvSettingsActionButton(
          onClick = onUpdate,
          enabled = update !is UpdateUiState.Working,
        ) {
          Text(if (update is UpdateUiState.Working) "Checking…" else "Check for updates")
        }
        Text(
          when (update) {
            UpdateUiState.Working -> "Checking the signed release channel."
            UpdateUiState.UpToDate -> "Eternal is up to date."
            is UpdateUiState.Ready -> "Update ready to install."
            is UpdateUiState.Failed -> update.message
            UpdateUiState.Idle -> "Updates come from the public release channel."
          },
          fontSize = 14.sp,
          color = if (update is UpdateUiState.Failed) MaterialTheme.colorScheme.error
          else MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.align(Alignment.CenterVertically),
        )
      }
      Text("Updates install in place and keep the TV's pairing and preferences.",
        fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 10.dp))
    }
    if (BuildConfig.DEBUG) {
      SettingsGroup("Developer") {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
          TvSettingsActionButton(
            onClick = {
              context.startActivity(android.content.Intent(context, TvLavaLabActivity::class.java))
            },
          ) { Text("TV Lava Lab") }
          Text(
            "Per-frame lava and Compose benchmark; writes a JSON report for ADB review.",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.weight(1f),
          )
        }
      }
    }
    SettingsGroup("Connection") {
      Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        TvSettingsActionButton(onClick = onReconnect) {
          Icon(Icons.Filled.Refresh, contentDescription = null)
          Spacer(Modifier.width(8.dp)); Text("Reconnect")
        }
        TvSettingsActionButton(onClick = onPairAnother, outlined = true) {
          Text("Pair another desktop")
        }
      }
      Text("Pairing removes this TV's saved access to the current desktop.",
        fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 10.dp))
    }
    if (hiddenArtists.isNotEmpty()) {
      SettingsGroup("Artists") {
        TvSettingsActionButton(onClick = { hiddenArtistsOpen = true }) {
          Text("Manage hidden artists (${hiddenArtists.size})")
        }
        Text(
          "Hidden artists affect the Artists list only. Song credits stay unchanged.",
          fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.padding(top = 10.dp),
        )
      }
    }
  }
  if (hiddenArtistsOpen) {
    TvHiddenArtistsDialog(
      artists = hiddenArtists,
      onUnhide = onUnhideArtist,
      onDismiss = { hiddenArtistsOpen = false },
    )
  }
}

@Composable
private fun TvHiddenArtistsDialog(
  artists: Set<String>,
  onUnhide: (String) -> Unit,
  onDismiss: () -> Unit,
) {
  TrackTvDialogWindow()
  val firstFocus = remember { FocusRequester() }
  LaunchedEffect(Unit) { runCatching { firstFocus.requestFocus() } }
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false),
  ) {
    Surface(
      color = MaterialTheme.colorScheme.surface,
      shape = RoundedCornerShape(12.dp),
      border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
      modifier = Modifier.fillMaxWidth(0.56f),
    ) {
      Column(
        Modifier.padding(24.dp)
          .heightIn(max = 520.dp)
          .verticalScroll(rememberScrollState()),
      ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
          Text(
            "Hidden artists",
            fontSize = 24.sp,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.weight(1f),
          )
          TextButton(
            onClick = onDismiss,
            modifier = Modifier.focusRequester(firstFocus).tvFocusRing(RoundedCornerShape(20.dp)),
          ) { Text("Close") }
        }
        Text(
          "Hidden only from the Artists list. Song credits remain unchanged.",
          fontSize = 14.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.padding(top = 6.dp),
        )
        if (artists.isEmpty()) {
          Text("No hidden artists.", fontSize = 18.sp, modifier = Modifier.padding(top = 18.dp))
        } else {
          artists.sortedBy(::catalogName).forEach { artist ->
            Row(
              Modifier.fillMaxWidth().padding(top = 10.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Text(artist, fontSize = 18.sp, modifier = Modifier.weight(1f))
              TvSettingsActionButton(
                onClick = { onUnhide(artist) },
                outlined = true,
              ) { Text("Unhide") }
            }
          }
        }
      }
    }
  }
}

@Composable
private fun TvThemeDropdown(
  current: ThemeChoice,
  onSelect: (ThemeChoice) -> Unit,
  onDismiss: () -> Unit,
) {
  TrackTvDialogWindow()
  val firstFocus = remember { FocusRequester() }
  LaunchedEffect(Unit) { runCatching { firstFocus.requestFocus() } }
  Dialog(
    onDismissRequest = onDismiss,
    properties = DialogProperties(usePlatformDefaultWidth = false),
  ) {
    Surface(
      color = MaterialTheme.colorScheme.surface,
      shape = RoundedCornerShape(12.dp),
      border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
      modifier = Modifier.fillMaxWidth(0.78f),
    ) {
      Column(
        Modifier.padding(12.dp)
          .heightIn(max = 560.dp)
          .verticalScroll(rememberScrollState()),
      ) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        Text("Themes", fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
          modifier = Modifier.weight(1f))
        var closeFocused by remember { mutableStateOf(false) }
        TextButton(
          onClick = onDismiss,
          modifier = Modifier.onFocusChanged { closeFocused = it.isFocused }
            .border(
              2.dp,
              if (closeFocused) MaterialTheme.colorScheme.primary else Color.Transparent,
              RoundedCornerShape(20.dp),
            ),
        ) { Text("Close") }
      }
      ThemeChoice.entries.chunked(2).forEachIndexed { rowIndex, pair ->
        Row(
          Modifier.fillMaxWidth(),
          horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          pair.forEachIndexed { columnIndex, choice ->
            val index = rowIndex * 2 + columnIndex
            var focused by remember(choice) { mutableStateOf(false) }
            val swatches = themePreviewColors(choice)
            Row(
              Modifier.weight(1f)
                .then(if (index == 0) Modifier.focusRequester(firstFocus) else Modifier)
                .onFocusChanged { focused = it.isFocused }
                .onPreviewKeyEvent { event ->
                  if (event.type == KeyEventType.KeyDown &&
                    (event.key == Key.DirectionCenter || event.key == Key.Enter)
                  ) {
                    onSelect(choice)
                    true
                  } else {
                    false
                  }
                }
                .background(
                  if (choice == current) MaterialTheme.colorScheme.primaryContainer
                  else if (focused) MaterialTheme.colorScheme.surfaceVariant
                  else Color.Transparent,
                  RoundedCornerShape(8.dp),
                )
                .then(
                  if (focused) {
                    Modifier.border(
                      2.dp,
                      MaterialTheme.colorScheme.primary,
                      RoundedCornerShape(8.dp),
                    )
                  } else {
                    Modifier
                  },
                )
                .clickable { onSelect(choice) }
                .padding(horizontal = 12.dp, vertical = 7.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Column(Modifier.weight(1f)) {
                Text(choice.label, fontSize = 16.sp,
                  fontWeight = if (choice == current) FontWeight.Bold else FontWeight.Normal)
                Text(if (choice.isDark) "Dark" else "Light", fontSize = 12.sp,
                  color = MaterialTheme.colorScheme.onSurfaceVariant)
              }
              Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                swatches.forEach { color ->
                  Spacer(
                    Modifier.size(20.dp)
                      .background(color, RoundedCornerShape(5.dp))
                      .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(5.dp)),
                  )
                }
              }
            }
          }
        }
        }
      }
    }
  }
}

@Composable
private fun TvSettingsActionButton(
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  enabled: Boolean = true,
  outlined: Boolean = false,
  content: @Composable RowScope.() -> Unit,
) {
  var focused by remember { mutableStateOf(false) }
  val shape = RoundedCornerShape(20.dp)
  val focusRing = if (focused && enabled) MaterialTheme.colorScheme.primary else Color.Transparent
  val innerBorder = when {
    !enabled -> BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant)
    outlined && !focused -> BorderStroke(1.dp, MaterialTheme.colorScheme.outline)
    else -> null
  }
  Box(
    Modifier
      .border(2.dp, focusRing, shape)
      .padding(2.dp),
  ) {
    if (outlined) {
      OutlinedButton(
        onClick = onClick,
        modifier = modifier.onFocusChanged { focused = it.isFocused },
        enabled = enabled,
        shape = shape,
        border = innerBorder,
        colors = ButtonDefaults.outlinedButtonColors(
          disabledContainerColor = Color.Transparent,
          disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ),
        content = content,
      )
    } else {
      Button(
        onClick = onClick,
        modifier = modifier.onFocusChanged { focused = it.isFocused },
        enabled = enabled,
        shape = shape,
        border = innerBorder,
        colors = ButtonDefaults.buttonColors(
          disabledContainerColor = MaterialTheme.colorScheme.surfaceVariant,
          disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ),
        content = content,
      )
    }
  }
}

@Composable
private fun TvFontChoiceChip(
  choice: FontChoice,
  selected: Boolean,
  onClick: () -> Unit,
) {
  var focused by remember { mutableStateOf(false) }
  FilterChip(
    selected = selected,
    onClick = onClick,
    label = { Text(choice.label) },
    modifier = Modifier.onFocusChanged { focused = it.isFocused },
    border = BorderStroke(
      if (focused) 2.dp else 1.dp,
      if (focused) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
    ),
  )
}

@Composable
private fun SettingsGroup(title: String, content: @Composable ColumnScope.() -> Unit) {
  Column(Modifier.fillMaxWidth().padding(bottom = 26.dp)) {
    Text(title, fontSize = 15.sp, letterSpacing = 2.sp,
      color = MaterialTheme.colorScheme.primary)
    Column(Modifier.padding(top = 10.dp), content = content)
  }
}

private fun connectionLabel(connection: HostConnection): String = when (connection) {
  HostConnection.Online -> "Online"
  HostConnection.Checking -> "Checking"
  HostConnection.Offline -> "Offline"
}

@Composable
internal fun TvFullPlayer(
  state: ClientUiState.Connected,
  client: SyncClient,
  controller: androidx.media3.session.MediaController?,
  playbackState: State<com.leaktechnologies.eternal.playback.PlaybackUi>,
  pendingTrack: CatalogTrack? = null,
  firstFocus: FocusRequester,
  showAlbumYear: Boolean = true,
  colourCodedLyrics: Boolean = true,
  onOpenArtist: (String) -> Unit,
  onOpenAlbum: (CatalogTrack) -> Unit,
  onRatingApplied: (String, Int?) -> Unit = { _, _ -> },
  mixEnabled: Boolean = false,
  onToggleMix: () -> Unit = {},
  onClose: () -> Unit,
) {
  // Position ticks twice a second while audio plays. Keep them out of the
  // player's main snapshot so only the seek bar and an open lyrics panel
  // subscribe to position updates.
  val currentPlayback by remember(playbackState) {
    derivedStateOf { playbackState.value.copy(positionMs = 0L) }
  }
  val positionMsState = remember(playbackState, pendingTrack) {
    derivedStateOf { if (pendingTrack != null) 0L else playbackState.value.positionMs }
  }
  val panelPlaybackState = remember(playbackState, pendingTrack) {
    derivedStateOf {
      val current = playbackState.value
      if (pendingTrack != null) {
        current.copy(
          mediaId = pendingTrack.id,
          positionMs = 0,
          durationMs = pendingTrack.durationMs ?: 0,
          isPlaying = false,
          isBuffering = true,
          hasPrevious = false,
          hasNext = false,
        )
      } else {
        current
      }
    }
  }
  val scope = rememberCoroutineScope()
  val context = LocalContext.current
  val preparing = pendingTrack != null
  val playback = remember(currentPlayback, pendingTrack) {
    if (pendingTrack != null) {
      currentPlayback.copy(
        mediaId = pendingTrack.id,
        positionMs = 0,
        durationMs = pendingTrack.durationMs ?: 0,
        isPlaying = false,
        isBuffering = true,
        hasPrevious = false,
        hasNext = false,
      )
    } else {
      currentPlayback
    }
  }
  val track = pendingTrack ?: state.catalog.tracks.firstOrNull { it.id == playback.mediaId }
  val title = track?.title
    ?: controller?.currentMediaItem?.mediaMetadata?.title?.toString().orEmpty().ifBlank { "Nothing playing" }
  val artist = track?.let(::displayArtist)
    ?: controller?.currentMediaItem?.mediaMetadata?.artist?.toString().orEmpty()
  val duration = playback.durationMs
  val albumArtworkTrackId = track?.let { albumArtworkFallbackId(it, state.catalog.tracks) }
  val paletteKey = track?.let { "${albumKey(it).stableId}|${state.catalog.artworkRevision}" }
  val art = rememberArtwork(
    client, state.host, state.token, track?.id.orEmpty(), 960, track?.localUri,
    albumArtworkTrackId,
  )
  val palette = rememberArtworkPalette(art, paletteKey)
  var stablePalette by remember { mutableStateOf<com.leaktechnologies.eternal.ui.main.ArtworkPalette?>(null) }
  LaunchedEffect(palette) { if (palette != null) stablePalette = palette }
  val lavaPalette = palette ?: stablePalette
  LaunchedEffect(track?.id, preparing) {
    Log.w("EternalTvPerf", "expanded track=${track?.id} pending=$preparing")
    PerfAudit.mark("player-composed")
  }
  LaunchedEffect(art != null) {
    Log.w("EternalTvPerf", "artwork ready=${art != null} track=${track?.id}")
    if (art != null) PerfAudit.mark("player-art-ready")
  }
  LaunchedEffect(palette != null, currentPlayback.isPlaying, preparing) {
    Log.i(
      "EternalTvPerf",
      "palette=${palette != null} playing=${currentPlayback.isPlaying} pending=$preparing media=${currentPlayback.mediaId}",
    )
    if (palette != null) PerfAudit.mark("player-palette-ready")
  }
  LaunchedEffect(track?.id, controller?.currentMediaItemIndex, controller?.mediaItemCount, state.catalog.tracks) {
    val player = controller ?: return@LaunchedEffect
    val currentIndex = player.currentMediaItemIndex
    if (currentIndex < 0) return@LaunchedEffect
    for (offset in 1..2) {
      val nextIndex = currentIndex + offset
      if (nextIndex >= player.mediaItemCount) break
      val mediaId = player.getMediaItemAt(nextIndex).mediaId
      val next = state.catalog.tracks.firstOrNull { it.id == mediaId } ?: continue
      val fallback = albumArtworkFallbackId(next, state.catalog.tracks)
      prefetchArtwork(
        client, state.host, state.token, next.id, 960, next.localUri, fallback, context,
        state.catalog.artworkRevision,
      )
      prefetchArtwork(
        client, state.host, state.token, next.id, 256, next.localUri, fallback, context,
        state.catalog.artworkRevision,
      )
    }
  }
  val background = MaterialTheme.colorScheme.background
  val targetVibrant = remember(lavaPalette, background) { playerBackdrop(lavaPalette?.vibrant, background) }
  val targetMuted = remember(lavaPalette, background) { playerBackdrop(lavaPalette?.muted, background) }
  val targetSurface = remember(lavaPalette, background) { playerSurface(lavaPalette?.muted, background) }
  val targetInk = remember(targetSurface) { playerInk(targetSurface) }
  val targetSecondaryInk = remember(targetSurface) {
    readableAccent(targetSurface.blend(Color.White, 0.88f), targetSurface, minimum = 6.0f)
  }
  val targetGlow = remember(lavaPalette, background) {
    val darkest = lavaPalette?.colors?.minByOrNull { it.luminance() } ?: background
    darkest.blend(Color.Black, 0.42f)
  }
  val targetAccent = readableAccent(
    lavaPalette?.muted?.blend(Color.White, 0.55f) ?: MaterialTheme.colorScheme.primary,
    background,
  )
  val surface by animateColorAsState(targetSurface, tween(900), label = "player-surface")
  val ink by animateColorAsState(targetInk, tween(900), label = "player-ink")
  val secondaryInk by animateColorAsState(targetSecondaryInk, tween(900), label = "player-secondary-ink")
  val glow by animateColorAsState(targetGlow, tween(900), label = "player-glow")
  val accent by animateColorAsState(targetAccent, tween(900), label = "player-accent")
  val quality = track?.let(::tvQuality).orEmpty()
  val hiRes = track?.let(::tvIsHiRes) == true
  // Keep the scrim stable for the whole animation instead of reacting to
  // individual centres drifting beneath the text.
  val targetScrim = remember(lavaPalette) { artworkContrastAlpha(lavaPalette) }
  val contrastScrim by animateFloatAsState(
    targetValue = targetScrim,
    animationSpec = tween(600),
    label = "tvContrastScrim",
  )
  // Darken with the artwork's own darkest muted tone rather than black. The
  // result reads as the glow receding into shadow instead of a flat olive panel.
  val scrimTone = remember(surface, background) { surface.blend(background, 0.45f) }
  val headerInk = remember(lavaPalette, scrimTone, ink) {
    val peak = lavaPalette?.colors?.maxOfOrNull { it.luminance() } ?: 0f
    if (peak > 0.55f) scrimTone else ink
  }
  var showQueue by remember { mutableStateOf(false) }
  var showPanel by remember { mutableStateOf(false) }
  var playFocused by remember { mutableStateOf(false) }
  var panelTab by remember { mutableStateOf(TvPlayerPanelTab.Info) }
  var lyrics by remember(track?.id) { mutableStateOf<LyricsReply?>(null) }
  var lyricsLoading by remember(track?.id) { mutableStateOf(false) }
  var lyricsError by remember(track?.id) { mutableStateOf<String?>(null) }
  LaunchedEffect(track?.id, state.host, state.connection) {
    lyrics = null
    lyricsError = null
    lyricsLoading = false
    if (track == null || track.localUri != null || state.connection != HostConnection.Online) return@LaunchedEffect
    lyricsLoading = true
    runCatching {
      withContext(Dispatchers.IO) { client.lyrics(state.host, state.token, track.id) }
    }.onSuccess { reply ->
      lyrics = reply
    }.onFailure { error ->
      if (error is kotlinx.coroutines.CancellationException) throw error
      lyricsError = "Lyrics could not be loaded from the desktop."
    }
    lyricsLoading = false
  }
  val queueFocus = remember { FocusRequester() }
  val panelFocus = remember { FocusRequester() }
  val panelDownFocus = remember { FocusRequester() }
  val backFocus = remember { FocusRequester() }
  val queueButtonFocus = remember { FocusRequester() }
  val firstArtistFocus = remember { FocusRequester() }
  val albumFocus = remember { FocusRequester() }
  val seekFocus = remember { FocusRequester() }
  var restorePanelHandleFocus by remember { mutableStateOf(false) }
  var restoreQueueButtonFocus by remember { mutableStateOf(false) }
  val creditSegments = track?.let(::displayCreditSegments).orEmpty()
  val hasArtistLinks = creditSegments.any { it.artist != null }
  val albumTitle = track?.album.orEmpty()
  fun closePanel() {
    showPanel = false
    restorePanelHandleFocus = true
  }
  fun closeQueue() {
    showQueue = false
    restoreQueueButtonFocus = true
  }
  BackHandler(enabled = showQueue) { closeQueue() }
  BackHandler(enabled = showPanel) { closePanel() }
  LaunchedEffect(showQueue) {
    if (showQueue) {
      withFrameNanos { }
      runCatching { queueFocus.requestFocus() }
    }
  }
  LaunchedEffect(restoreQueueButtonFocus) {
    if (!showQueue && restoreQueueButtonFocus) {
      withFrameNanos { }
      runCatching { queueButtonFocus.requestFocus() }
      restoreQueueButtonFocus = false
    }
  }
  LaunchedEffect(restorePanelHandleFocus, showPanel) {
    if (!showPanel && restorePanelHandleFocus) {
      withFrameNanos { }
      runCatching { panelDownFocus.requestFocus() }
      restorePanelHandleFocus = false
    }
  }
  LaunchedEffect(Unit) {
    withFrameNanos { }
    if (!showPanel && !showQueue) runCatching { firstFocus.requestFocus() }
  }
  MaterialTheme(
    colorScheme = MaterialTheme.colorScheme.copy(
      primary = accent,
      onPrimary = controlInk(accent),
      onSurface = ink,
      onSurfaceVariant = secondaryInk,
    ),
  ) {
  val scrimAlphas = remember(scrimTone, contrastScrim) {
    listOf(
      0f,
      0f,
      contrastScrim * 0.45f,
      contrastScrim * 0.80f,
      contrastScrim * 0.94f,
      contrastScrim,
    )
  }
  TvArtBackdrop(
    art,
    animated = true,
    active = playback.isPlaying,
    paletteKey = paletteKey,
    slot = LavaSlot.PLAYER,
    scrimInShader = true,
    scrimTone = scrimTone,
    scrimAlphas = scrimAlphas,
  ) {
    Column(
      Modifier.fillMaxSize().padding(start = 52.dp, end = 52.dp, top = 30.dp, bottom = 8.dp),
    ) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(
          onClick = onClose,
          modifier = Modifier
            .focusRequester(backFocus)
            .focusProperties {
              down = if (hasArtistLinks) {
                firstArtistFocus
              } else if (albumTitle.isNotBlank()) {
                albumFocus
              } else {
                seekFocus
              }
            }
            .tvFocusRing(CircleShape),
        ) {
          Icon(Icons.Filled.ArrowBack, contentDescription = "Close player", tint = headerInk)
        }
        Text("NOW PLAYING", fontSize = 15.sp, letterSpacing = 4.sp,
          color = headerInk,
          modifier = Modifier.padding(start = 12.dp))
        Spacer(Modifier.weight(1f))
        IconButton(
          onClick = { showQueue = true },
          enabled = controller != null && playback.mediaItemCount > 0,
          modifier = Modifier
            .focusRequester(queueButtonFocus)
            .focusProperties {
              left = backFocus
              down = if (hasArtistLinks) {
                firstArtistFocus
              } else if (albumTitle.isNotBlank()) {
                albumFocus
              } else {
                seekFocus
              }
            }
            .tvFocusRing(CircleShape),
        ) {
          Icon(Icons.Filled.QueueMusic, contentDescription = "Up next",
            tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        TvConnectionDot(state.connection)
        Text(state.catalog.library, fontSize = 15.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.padding(start = 8.dp))
      }
      if (preparing) {
        LinearProgressIndicator(
          modifier = Modifier.fillMaxWidth().height(2.dp),
          color = accent,
          trackColor = Color.Transparent,
        )
      }
      AnimatedContent(
        targetState = showPanel,
        modifier = Modifier.weight(1f),
        transitionSpec = {
          (slideInVertically(tween(260)) { it / 3 } + fadeIn(tween(220)))
            .togetherWith(slideOutVertically(tween(220)) { -it / 4 } + fadeOut(tween(160)))
        },
      ) { expanded ->
      if (expanded) {
        Column(Modifier.fillMaxSize()) {
        TvCompactPlayerSummary(
          art = art,
          title = title,
          artist = artist,
          album = track?.album.orEmpty(),
          quality = quality,
          explicit = track?.let { com.leaktechnologies.eternal.ui.main.isExplicit(it) } == true,
          modifier = Modifier.weight(0.28f),
        )
        TvPlayerPanelContent(
          track = track,
          client = client,
          host = state.host,
          token = state.token,
          online = state.connection == HostConnection.Online,
          playbackState = panelPlaybackState,
          lyrics = lyrics,
          lyricsLoading = lyricsLoading,
          lyricsError = lyricsError,
          firstFocus = panelFocus,
          onSeekLyrics = { positionMs -> controller?.seekTo(positionMs.coerceAtLeast(0)) },
          colourCodedLyrics = colourCodedLyrics,
          tab = panelTab,
          onTab = { panelTab = it },
          onClose = { closePanel() },
          onSetRating = { rating ->
            val id = track?.id
            if (id != null) {
              scope.launch(Dispatchers.IO) {
                runCatching { client.setRating(state.host, state.token, id, rating) }
                  .onSuccess { onRatingApplied(id, rating) }
              }
            }
          },
          modifier = Modifier.weight(0.62f),
        )
        }
      } else {
      Column(Modifier.fillMaxSize()) {
      BoxWithConstraints(Modifier.weight(1f)) {
        val artSize = minOf(maxHeight, maxWidth * 0.44f).coerceAtLeast(180.dp)
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Row(Modifier.fillMaxWidth().height(artSize), verticalAlignment = Alignment.Top) {
          if (art != null) {
            Box(
              Modifier.width(artSize).aspectRatio(1f)
                .clip(RoundedCornerShape(16.dp)).background(Color.Black.copy(alpha = 0.25f)),
              contentAlignment = Alignment.Center,
            ) {
              Image(bitmap = art, contentDescription = "Album artwork",
                contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
            }
          } else {
            Box(Modifier.width(artSize).aspectRatio(1f).background(
              MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(16.dp)),
              contentAlignment = Alignment.Center) {
              Icon(Icons.Filled.MusicNote, contentDescription = null,
                modifier = Modifier.size(72.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
          }
          Column(
            Modifier.padding(start = 52.dp).weight(1f).fillMaxHeight(),
          ) {
          Column(
            Modifier.weight(1f).fillMaxWidth(),
            verticalArrangement = Arrangement.Center,
          ) {
          BoxWithConstraints(Modifier.fillMaxWidth()) {
            val explicit = track?.let { com.leaktechnologies.eternal.ui.main.isExplicit(it) } == true
            val density = LocalDensity.current
            // Reserve room on the title line for the Explicit badge so it
            // matches the mini-player and other TV title rows.
            val badgeReserve = if (explicit) 24.dp else 0.dp
            val titleMaxWidth = (maxWidth - badgeReserve).coerceAtLeast(0.dp)
            val titleWidth = with(density) { titleMaxWidth.roundToPx() }
            val measurer = rememberTextMeasurer()
            val titleStyle = TextStyle(
              color = Color.White,
              fontSize = 38.sp,
              lineHeight = 44.sp,
              fontWeight = FontWeight.Bold,
              shadow = androidx.compose.ui.graphics.Shadow(
                color = glow.copy(alpha = 0.52f),
                offset = Offset(0f, 1f),
                blurRadius = 7f,
              ),
            )
            val measured = remember(title, titleWidth, titleStyle) {
              measurer.measure(
                AnnotatedString(title),
                style = titleStyle,
                constraints = Constraints(maxWidth = titleWidth),
                maxLines = Int.MAX_VALUE,
              )
            }
            if (measured.lineCount <= 1) {
              Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
              ) {
                Text(
                  title,
                  style = titleStyle,
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                  modifier = Modifier.widthIn(max = titleMaxWidth),
                )
                if (explicit) {
                  com.leaktechnologies.eternal.ui.main.ExplicitBadge(
                    modifier = Modifier.padding(start = 8.dp),
                    size = 16.dp,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                  )
                }
              }
            } else {
              val firstEnd = measured.getLineEnd(0, visibleEnd = false)
                .coerceIn(0, title.length)
              val firstLine = title.substring(0, firstEnd).trimEnd()
              val remainder = title.substring(firstEnd).trimStart()
              Column(Modifier.fillMaxWidth()) {
                Row(
                  Modifier.fillMaxWidth(),
                  verticalAlignment = Alignment.CenterVertically,
                ) {
                  Text(
                    firstLine,
                    style = titleStyle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.widthIn(max = titleMaxWidth),
                  )
                  if (explicit) {
                    com.leaktechnologies.eternal.ui.main.ExplicitBadge(
                      modifier = Modifier.padding(start = 8.dp),
                      size = 16.dp,
                      tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                  }
                }
                if (remainder.isNotEmpty()) {
                  val remainderWidth = remember(remainder, titleWidth, titleStyle) {
                    measurer.measure(
                      AnnotatedString(remainder),
                      style = titleStyle,
                      constraints = Constraints(),
                      maxLines = 1,
                    ).size.width
                  }
                  val scrolling = remainderWidth > titleWidth
                  val marquee = remember { Modifier.tvMarqueeFaster() }
                  Text(
                    remainder,
                    style = titleStyle,
                    maxLines = 1,
                    softWrap = false,
                    overflow = if (scrolling) TextOverflow.Clip else TextOverflow.Ellipsis,
                    modifier = Modifier.fillMaxWidth()
                      .then(if (scrolling) marquee else Modifier),
                  )
                }
              }
            }
          }
          val artistLabel = track?.let(::displayArtist).orEmpty().ifBlank { artist }
          if (creditSegments.isNotEmpty()) {
            Row(
              Modifier.fillMaxWidth().padding(top = 8.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              var artistLinkIndex = 0
              creditSegments.forEach { segment ->
                if (segment.artist == null) {
                  Text(
                    segment.text,
                    fontSize = 22.sp,
                    lineHeight = 28.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 2.dp),
                  )
                } else {
                  val isFirstArtist = artistLinkIndex == 0
                  artistLinkIndex++
                  TvPlayerLink(
                    segment.text,
                    scroll = true,
                    modifier = Modifier
                      .then(if (isFirstArtist) Modifier.focusRequester(firstArtistFocus) else Modifier)
                      .focusProperties {
                        up = backFocus
                        down = if (albumTitle.isNotBlank()) albumFocus else seekFocus
                      },
                  ) {
                    onOpenArtist(segment.artist)
                  }
                }
              }
            }
          } else if (artistLabel.isNotBlank()) {
            Text(
              artistLabel,
              fontSize = 22.sp,
              lineHeight = 28.sp,
              modifier = Modifier.padding(top = 8.dp),
            )
          }
          if (albumTitle.isNotBlank()) {
            Row(
              Modifier.fillMaxWidth().padding(top = 4.dp),
              verticalAlignment = Alignment.Top,
            ) {
              TvPlayerLink(
                albumTitle + (
                  if (showAlbumYear) track?.year?.let { " ($it)" } ?: "" else ""
                  ),
                fontSize = 20.sp,
                lineHeight = 26.sp,
                fontWeight = FontWeight.Bold,
                scroll = true,
                modifier = Modifier
                  .focusRequester(albumFocus)
                  .focusProperties {
                    up = if (hasArtistLinks) firstArtistFocus else backFocus
                    down = seekFocus
                  },
              ) { track?.let(onOpenAlbum) }
            }
          }
          }
          if (quality.isNotBlank()) {
            Row(
              Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              Icon(
                if (track?.localUri != null) Icons.Filled.PhoneAndroid else Icons.Filled.Computer,
                contentDescription = if (track?.localUri != null) "On this device" else "Desktop library",
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(16.dp),
              )
              Text(quality, fontSize = 15.sp, letterSpacing = 0.5.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = 7.dp))
              if (hiRes) {
                Text("HI-RES", fontSize = 12.sp, letterSpacing = 1.2.sp,
                  color = accent, modifier = Modifier.padding(start = 10.dp))
              }
            }
          }
          Column {
          TvSeekBar(
            positionMsState,
            playback.isPlaying,
            playback.mediaId,
            controller,
            accent,
            duration,
            glow,
            focusModifier = Modifier
              .focusRequester(seekFocus)
              .focusProperties {
                up = if (albumTitle.isNotBlank()) {
                  albumFocus
                } else if (hasArtistLinks) {
                  firstArtistFocus
                } else {
                  backFocus
                }
                down = firstFocus
              },
          )
          Row(
            Modifier.fillMaxWidth().padding(top = 18.dp).focusGroup(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.End,
          ) {
            IconButton(
              onClick = { controller?.let { it.shuffleModeEnabled = !playback.shuffle } },
              enabled = controller != null,
              modifier = Modifier
                .size(64.dp)
                .focusProperties {
                  up = seekFocus
                  down = panelDownFocus
                }
                .tvFocusRing(CircleShape),
            ) {
              Box(Modifier.size(34.dp), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.eternal_shuffle),
                  contentDescription = if (playback.shuffle) "Shuffle on" else "Shuffle off",
                  tint = if (playback.shuffle) accent else MaterialTheme.colorScheme.onSurfaceVariant,
                  modifier = Modifier.size(26.dp))
                if (playback.shuffle) {
                  Box(
                    Modifier.align(Alignment.BottomCenter).offset(y = 8.dp).size(4.dp)
                      .background(accent, CircleShape),
                  )
                }
              }
            }
            IconButton(
              onClick = { controller.previousOrRestart() },
              enabled = controller != null && playback.mediaId != null,
              modifier = Modifier
                .size(64.dp)
                .focusProperties {
                  up = seekFocus
                  down = panelDownFocus
                }
                .tvFocusRing(CircleShape),
            ) {
              Icon(Icons.Filled.SkipPrevious, contentDescription = "Previous",
                modifier = Modifier.size(30.dp))
            }
            Box(
              Modifier.padding(horizontal = 20.dp)
                .border(
                  2.dp,
                  if (playFocused) MaterialTheme.colorScheme.onSurface else Color.Transparent,
                  RoundedCornerShape(34.dp),
                )
                .padding(4.dp),
            ) {
              FilledIconButton(
                onClick = {
                  if (!preparing) {
                    if (playback.isPlaying) controller?.pause() else controller?.play()
                  }
                },
                enabled = controller != null && playback.mediaId != null,
                shape = RoundedCornerShape(30.dp),
                modifier = Modifier.focusRequester(firstFocus)
                  .focusProperties {
                    up = seekFocus
                    down = panelDownFocus
                  }
                  .onFocusChanged { playFocused = it.isFocused }
                  .width(112.dp).height(60.dp),
                colors = IconButtonDefaults.filledIconButtonColors(
                  containerColor = accent,
                  contentColor = background,
                ),
              ) {
                Icon(if (playback.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                  contentDescription = if (playback.isPlaying) "Pause" else "Play",
                  modifier = Modifier.size(36.dp))
              }
            }
            IconButton(
              onClick = { controller?.seekToNextMediaItem() },
              enabled = controller != null && playback.hasNext,
              modifier = Modifier
                .size(64.dp)
                .focusProperties {
                  up = seekFocus
                  down = panelDownFocus
                }
                .tvFocusRing(CircleShape),
            ) {
              Icon(Icons.Filled.SkipNext, contentDescription = "Next",
                modifier = Modifier.size(30.dp))
            }
            IconButton(
              onClick = {
                controller?.repeatMode =
                  when (playback.repeatMode) {
                    Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
                    Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
                    else -> Player.REPEAT_MODE_OFF
                  }
              },
              enabled = controller != null,
              modifier = Modifier
                .size(64.dp)
                .focusProperties {
                  up = seekFocus
                  down = panelDownFocus
                }
                .tvFocusRing(CircleShape),
            ) {
              Box(Modifier.size(34.dp), contentAlignment = Alignment.Center) {
                Icon(
                  painterResource(R.drawable.eternal_repeat),
                  contentDescription = when (playback.repeatMode) {
                    Player.REPEAT_MODE_ONE -> "Repeat one"
                    Player.REPEAT_MODE_ALL -> "Repeat all"
                    else -> "Repeat off"
                  },
                  tint = if (playback.repeatMode == Player.REPEAT_MODE_OFF)
                    MaterialTheme.colorScheme.onSurfaceVariant else accent,
                  modifier = Modifier.size(26.dp),
                )
                if (playback.repeatMode == Player.REPEAT_MODE_ONE) {
                  Text("1", fontSize = 9.sp, color = accent)
                }
                if (playback.repeatMode != Player.REPEAT_MODE_OFF) {
                  Box(
                    Modifier.align(Alignment.BottomCenter).offset(y = 8.dp).size(4.dp)
                      .background(accent, CircleShape),
                  )
                }
              }
            }
          }
          }
        }
      }
      }
      }
      Box(Modifier.fillMaxWidth().padding(top = 2.dp), contentAlignment = Alignment.Center) {
        IconButton(
          onClick = { panelTab = TvPlayerPanelTab.Info; showPanel = true },
          modifier = Modifier
            .size(44.dp)
            .focusRequester(panelDownFocus)
            .focusProperties { up = firstFocus }
            .tvFocusRing(CircleShape),
        ) {
          Icon(Icons.Filled.KeyboardArrowDown, contentDescription = "Open lyrics and info",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(26.dp))
        }
      }
      }
      }
      }
    }
    if (showQueue) {
      TvQueuePanel(
        controller,
        playback,
        queueFocus,
        catalogTracks = state.catalog.tracks,
        mixEnabled = mixEnabled,
        onToggleMix = onToggleMix,
        onClose = { closeQueue() },
      )
    }
  }
  }
}

private fun tvClock(ms: Long): String {
  val seconds = (ms / 1000).coerceAtLeast(0)
  return "${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}"
}

private const val TvSeekInterpolationMs = 100L

@Composable
private fun TvSeekBar(
  positionMsState: State<Long>,
  isPlaying: Boolean,
  mediaId: String?,
  controller: androidx.media3.session.MediaController?,
  accent: Color,
  duration: Long,
  glow: Color,
  focusModifier: Modifier = Modifier,
) {
  var focused by remember { mutableStateOf(false) }
  val trackColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.45f)
  val knobColor = MaterialTheme.colorScheme.onSurface
  var seekTarget by remember { mutableStateOf<Long?>(null) }
  val smoothPosition = remember { androidx.compose.runtime.mutableLongStateOf(0L) }
  LaunchedEffect(mediaId) { seekTarget = null; smoothPosition.longValue = positionMsState.value }
  // Observe position ticks without reading them in composition so the seek
  // bar redraws in place instead of recomposing the player twice a second.
  LaunchedEffect(positionMsState, mediaId) {
    snapshotFlow { positionMsState.value }.collect { position ->
      PerfAudit.tick()
      smoothPosition.longValue = position
      val target = seekTarget ?: return@collect
      if (kotlin.math.abs(position - target) < 1_500L) seekTarget = null
    }
  }
  LaunchedEffect(isPlaying, mediaId, duration) {
    val durationMs = duration.coerceAtLeast(0L)
    if (!isPlaying || durationMs <= 0L) return@LaunchedEffect
    // At 10 Hz the knob moves under half a pixel per step on a 1080p TV, but
    // the Canvas invalidates ten times a second instead of at every vsync.
    // The authoritative one-second snapshot still corrects drift or seeks.
    var lastTick = android.os.SystemClock.elapsedRealtime()
    while (true) {
      delay(TvSeekInterpolationMs)
      val now = android.os.SystemClock.elapsedRealtime()
      val deltaMs = (now - lastTick).coerceIn(0L, 250L)
      lastTick = now
      if (seekTarget == null) {
        val next = (smoothPosition.longValue + deltaMs).coerceAtMost(durationMs)
        if (next != smoothPosition.longValue) smoothPosition.longValue = next
      }
    }
  }
  fun seekBy(deltaMs: Long) {
    val base = seekTarget ?: positionMsState.value
    val target = (base + deltaMs).coerceIn(0L, duration.coerceAtLeast(0))
    seekTarget = target
    controller?.seekTo(target)
  }
  val durationFloor = duration.coerceAtLeast(0)
  val timeStyle = LocalTextStyle.current.copy(
    color = MaterialTheme.colorScheme.onSurfaceVariant,
    fontSize = 15.sp,
    shadow = androidx.compose.ui.graphics.Shadow(
      color = glow.copy(alpha = 0.52f),
      offset = Offset(0f, 1f),
      blurRadius = 7f,
    ),
  )
  val timeMeasurer = rememberTextMeasurer()
  val clockCache = remember(timeMeasurer, timeStyle) { TvClockLayoutCache() }
  val knobPath = remember { androidx.compose.ui.graphics.Path() }
  Column(Modifier.fillMaxWidth()) {
    Box(
      Modifier.fillMaxWidth().height(36.dp)
        .then(focusModifier)
        .onFocusChanged { focused = it.isFocused }
        .focusable()
        .onPreviewKeyEvent { event ->
          if (event.type != KeyEventType.KeyDown) {
            false
          } else {
            when (event.key) {
              Key.DirectionLeft -> { seekBy(-5_000); true }
              Key.DirectionRight -> { seekBy(5_000); true }
              else -> false
            }
          }
        }
        .border(
          if (focused) 1.dp else 0.dp,
          if (focused) accent else Color.Transparent,
          RoundedCornerShape(50),
        ),
      contentAlignment = Alignment.CenterStart,
    ) {
      androidx.compose.foundation.Canvas(Modifier.fillMaxWidth().height(24.dp)) {
        val livePosition = smoothPosition.longValue
        val position = (seekTarget ?: livePosition).coerceIn(0L, durationFloor)
        val fraction = if (duration > 0) position.toFloat() / duration.toFloat() else 0f
        val y = center.y
        val x = size.width * fraction.coerceIn(0f, 1f)
        val stroke = 3.dp.toPx()
        val shadow = glow.copy(alpha = 0.36f)
        drawLine(
          shadow,
          Offset(0f, y),
          Offset(size.width, y),
          stroke + 2.dp.toPx(),
          androidx.compose.ui.graphics.StrokeCap.Round,
        )
        drawLine(
          trackColor,
          Offset(0f, y),
          Offset(size.width, y),
          stroke,
          androidx.compose.ui.graphics.StrokeCap.Round,
        )
        if (x > 0f) {
          drawLine(
            accent,
            Offset(0f, y),
            Offset(x, y),
            stroke,
            androidx.compose.ui.graphics.StrokeCap.Round,
          )
        }
        val half = (if (focused) 14.dp else 10.dp).toPx() / 2f
        knobPath.reset()
        knobPath.moveTo(x, y - half)
        knobPath.lineTo(x + half, y)
        knobPath.lineTo(x, y + half)
        knobPath.lineTo(x - half, y)
        knobPath.close()
        drawPath(knobPath, if (focused) accent else knobColor)
      }
    }
    Box(
      Modifier.fillMaxWidth().height(20.dp).drawBehind {
        val livePosition = positionMsState.value
        val position = (seekTarget ?: livePosition).coerceIn(0L, durationFloor)
        // Position updates twice a second, but the two clock labels only change
        // when their whole-second value does. Reuse the measured layouts until
        // that key changes instead of re-measuring on every draw.
        val leftSeconds = position / 1_000L
        val rightSeconds = if (duration > 0) (duration - position).coerceAtLeast(0L) / 1_000L else 0L
        val noDurationBit = if (duration > 0) 0L else 0x8000_0000L
        val key = (leftSeconds shl 32) or ((rightSeconds and 0x7FFF_FFFFL) or noDurationBit)
        if (key != clockCache.key) {
          clockCache.key = key
          clockCache.left = timeMeasurer.measure(
            text = AnnotatedString(tvClock(position)),
            style = timeStyle,
          )
          clockCache.right = if (duration > 0) {
            timeMeasurer.measure(
              text = AnnotatedString("-${tvClock(duration - position)}"),
              style = timeStyle,
            )
          } else {
            null
          }
        }
        val left = clockCache.left ?: return@drawBehind
        drawText(left, topLeft = Offset(0f, (size.height - left.size.height) / 2f))
        clockCache.right?.let { right ->
          drawText(
            right,
            topLeft = Offset(size.width - right.size.width, (size.height - right.size.height) / 2f),
          )
        }
      },
    )
  }
}

private class TvClockLayoutCache {
  var key: Long = Long.MIN_VALUE
  var left: androidx.compose.ui.text.TextLayoutResult? = null
  var right: androidx.compose.ui.text.TextLayoutResult? = null
}

private fun tvSampleRate(hz: Int): String {
  val khz = hz / 1000.0
  return if (khz == khz.toInt().toDouble()) "${khz.toInt()} kHz" else "%.1f kHz".format(khz)
}

private fun tvQuality(track: CatalogTrack): String {
  val parts =
    buildList {
      track.format.trim().takeIf { it.isNotEmpty() }?.let { add(it.uppercase()) }
      track.bitDepth?.let { add("$it-bit") }
      if (track.bitDepth == null) {
        track.bitRateKbps?.takeIf { it > 0 }?.let { add("$it kbps") }
      }
      track.sampleRateHz?.let { add(tvSampleRate(it)) }
    }
  return parts.joinToString(" · ")
}

private fun tvIsHiRes(track: CatalogTrack): Boolean =
  (track.bitDepth ?: 0) >= 24 || (track.sampleRateHz ?: 0) > 48_000

private enum class TvPlayerPanelTab { Info, Lyrics, Credits }

@Composable
private fun TvPlayerLink(
  text: String,
  fontSize: androidx.compose.ui.unit.TextUnit = 22.sp,
  lineHeight: androidx.compose.ui.unit.TextUnit = 28.sp,
  fontWeight: FontWeight = FontWeight.Normal,
  scroll: Boolean = false,
  modifier: Modifier = Modifier,
  onClick: () -> Unit,
) {
  var focused by remember { mutableStateOf(false) }
  var marquee by remember(text) { mutableStateOf(false) }
  val scrolling = scroll && marquee
  Text(
    text,
    fontSize = fontSize,
    lineHeight = lineHeight,
    fontWeight = fontWeight,
    color = MaterialTheme.colorScheme.onSurfaceVariant,
    maxLines = if (scrolling) 1 else 2,
    softWrap = !scrolling,
    overflow = if (scrolling) TextOverflow.Clip else TextOverflow.Ellipsis,
    onTextLayout = { result ->
      if (scroll && !marquee && result.hasVisualOverflow) marquee = true
    },
    modifier = Modifier
      .onFocusChanged { focused = it.isFocused }
      .background(
        if (focused) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
        RoundedCornerShape(7.dp),
      )
      .border(
        if (focused) 2.dp else 0.dp,
        if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
        RoundedCornerShape(7.dp),
      )
      .then(modifier)
      .clickable(onClick = onClick)
      .padding(vertical = 2.dp)
      .then(if (scrolling) Modifier.tvMarquee() else Modifier),
  )
}

@Composable
private fun TvCompactPlayerSummary(
  art: ImageBitmap?,
  title: String,
  artist: String,
  album: String,
  quality: String,
  explicit: Boolean = false,
  modifier: Modifier = Modifier,
) {
  Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
    if (art != null) {
      Box(
        Modifier.size(120.dp).clip(RoundedCornerShape(12.dp))
          .background(Color.Black.copy(alpha = 0.25f)),
        contentAlignment = Alignment.Center,
      ) {
        Image(bitmap = art, contentDescription = "Album artwork",
          contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
      }
    } else {
      Box(Modifier.size(120.dp).background(
        MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(12.dp)),
        contentAlignment = Alignment.Center) {
        Icon(Icons.Filled.MusicNote, contentDescription = null,
          modifier = Modifier.size(42.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
      }
    }
    Column(Modifier.padding(start = 24.dp)) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        TvRolloverText(
          text = title,
          active = true,
          fontSize = 28.sp,
          lineHeight = 32.sp,
          fontWeight = FontWeight.Bold,
          color = Color.White,
          maxLines = 2,
          modifier = Modifier.weight(1f, fill = false),
          fillWidth = false,
        )
        if (explicit) {
          com.leaktechnologies.eternal.ui.main.ExplicitBadge(
            modifier = Modifier.padding(start = 8.dp),
            size = 16.dp,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
          )
        }
      }
      if (artist.isNotBlank()) {
        TvRolloverText(
          text = artist,
          active = true,
          fontSize = 17.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.padding(top = 4.dp),
        )
      }
      if (album.isNotBlank()) {
        TvRolloverText(
          text = album,
          active = true,
          fontSize = 17.sp,
          fontWeight = FontWeight.Bold,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.padding(top = 2.dp),
        )
      }
      if (quality.isNotBlank()) {
        Text(quality, fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.padding(top = 3.dp))
      }
    }
  }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TvLyricsPanel(
  trackId: String,
  lyrics: LyricsReply?,
  loading: Boolean,
  error: String?,
  playback: com.leaktechnologies.eternal.playback.PlaybackUi,
  localTrack: Boolean,
  colourCodedLyrics: Boolean,
  onSeek: (Long) -> Unit,
  modifier: Modifier = Modifier,
) {
  val document = lyrics?.document
  val status = lyrics?.status.orEmpty()
  when {
    loading -> Box(modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
      Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
        Text("Looking for lyrics...", fontSize = 18.sp)
      }
    }
    error != null -> TvLyricsMessage(error, modifier)
    localTrack -> TvLyricsMessage(
      "Lyrics for files stored on this device are not indexed yet.", modifier,
    )
    status == "instrumental" || document?.instrumental == true -> TvLyricsMessage(
      "Instrumental track - no lyrics.", modifier,
    )
    status == "unavailable" -> TvLyricsMessage(
      "Lyrics could not be loaded. The desktop may be offline.", modifier,
    )
    document == null || (document.plain.isBlank() && document.lines.isEmpty()) -> TvLyricsMessage(
      "No lyrics found for this track.", modifier,
    )
    document.synced && document.lines.isNotEmpty() -> key(trackId) {
      val listState = rememberLazyListState()
      val position = (playback.positionMs - document.offsetMs).coerceAtLeast(0)
      val active = document.lines.indexOfLast { it.startMs <= position }
      val activeLine = document.lines.getOrNull(active)
      val activeWord = if (activeLine != null && activeLine.words.isNotEmpty()) {
        activeLine.words.indexOfLast { it.startMs <= position }.coerceAtLeast(0)
      } else {
        -1
      }
      val activeIds = activeLine
        ?.let { document.expandPerformerIds(it.activePerformerIds(activeWord)) }
        .orEmpty()
      val performerColors = rememberPerformerColors(document)
      val showLegend = colourCodedLyrics &&
        document.performers.count { it.kind != "group" } >= 2
      var following by remember { mutableStateOf(true) }
      var resumeTick by remember { mutableIntStateOf(0) }
      LaunchedEffect(resumeTick) {
        if (resumeTick == 0) return@LaunchedEffect
        delay(1_200)
        following = true
      }
      LaunchedEffect(active, following) {
        if (!following || active < 0) return@LaunchedEffect
        val layout = listState.layoutInfo
        val viewportHeight =
          (layout.viewportEndOffset - layout.viewportStartOffset).coerceAtLeast(1)
        val line = layout.visibleItemsInfo.firstOrNull { it.index == active }
        if (line == null) {
          listState.animateScrollToItem((active - 1).coerceAtLeast(0))
          return@LaunchedEffect
        }
        val top = line.offset - layout.viewportStartOffset
        val bottom = top + line.size
        val upper = (viewportHeight * 0.55f).toInt()
        val lower = (viewportHeight * 0.18f).toInt()
        val delta = when {
          bottom > upper -> bottom - upper
          top < lower -> top - lower
          else -> 0
        }
        if (delta != 0) listState.animateScrollBy(delta.toFloat(), tween(180))
      }
      Row(modifier.fillMaxSize().padding(top = 8.dp)) {
        LazyColumn(
          state = listState,
          modifier = Modifier.weight(1f).fillMaxHeight(),
          verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
          itemsIndexed(document.lines, key = { index, _ -> "lyric-$index" }) { index, line ->
            val current = index == active
            val lineActiveWord = if (current && line.words.isNotEmpty()) {
              line.words.indexOfLast { it.startMs <= position }.coerceAtLeast(0)
            } else {
              -1
            }
            var focused by remember { mutableStateOf(false) }
            Row(
              Modifier
                .fillMaxWidth()
                .onFocusChanged {
                  focused = it.isFocused
                  if (it.isFocused) {
                    following = false
                    resumeTick++
                  }
                }
                .onPreviewKeyEvent { event ->
                  if (event.type == KeyEventType.KeyUp &&
                    (event.key == Key.DirectionCenter || event.key == Key.Enter)
                  ) {
                    following = true
                    onSeek(line.startMs + document.offsetMs)
                    true
                  } else {
                    false
                  }
                }
                .clickable(onClickLabel = "Jump to lyric") {
                  following = true
                  onSeek(line.startMs + document.offsetMs)
                }
                .background(
                  if (focused) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
                  RoundedCornerShape(8.dp),
                )
                .border(
                  if (focused) 2.dp else 0.dp,
                  if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
                  RoundedCornerShape(8.dp),
                )
                .padding(horizontal = 14.dp, vertical = 5.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              if (line.words.isNotEmpty()) {
                FlowRow(
                  modifier = Modifier.fillMaxWidth(),
                  horizontalArrangement = Arrangement.Start,
                  verticalArrangement = Arrangement.Center,
                ) {
                  line.words.forEachIndexed { wordIndex, word ->
                    val wordActive = current && wordIndex == lineActiveWord
                    val wordPerformerIds = word.performerIds.ifEmpty { line.performerIds }
                    val wordPerformerColor = if (colourCodedLyrics) {
                      wordPerformerIds.singleOrNull()?.let { performerColors[it] }
                    } else {
                      null
                    }
                    val color by animateColorAsState(
                      targetValue = wordPerformerColor
                        ?.let {
                          if (current) it.activeColor else it.color.copy(alpha = 0.62f)
                        }
                        ?: when {
                          wordActive -> MaterialTheme.colorScheme.primary
                          current -> MaterialTheme.colorScheme.onSurface
                          else -> MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.38f)
                        },
                      animationSpec = tween(120),
                      label = "lyric-word",
                    )
                    val activeBackground = MaterialTheme.colorScheme.primary.copy(alpha = 0.18f)
                    UnderlinedLyricText(
                      text = word.text.trimEnd(),
                      fontSize = 21.sp,
                      lineHeight = 28.sp,
                      fontWeight = if (wordActive) FontWeight.Bold else FontWeight.Normal,
                      color = color,
                      underlined = wordActive,
                      modifier = if (wordActive) {
                        Modifier.drawBehind {
                          drawRoundRect(
                            color = activeBackground,
                            cornerRadius = CornerRadius(4.dp.toPx()),
                          )
                        }
                      } else Modifier,
                    )
                    if (word.text.lastOrNull()?.isWhitespace() == true) {
                      Spacer(Modifier.width(2.dp))
                    }
                  }
                }
              } else {
                val linePerformerColor = if (colourCodedLyrics) {
                  line.performerIds.singleOrNull()?.let { performerColors[it] }
                } else {
                  null
                }
                val color by animateColorAsState(
                  targetValue = linePerformerColor
                    ?.let {
                      if (current) it.activeColor else it.color.copy(alpha = 0.62f)
                    }
                    ?: if (current) MaterialTheme.colorScheme.onSurface
                    else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.38f),
                  animationSpec = tween(120),
                  label = "lyric-line",
                )
                UnderlinedLyricText(
                  text = line.text.ifBlank { " " },
                  fontSize = 21.sp,
                  lineHeight = 28.sp,
                  fontWeight = FontWeight.Normal,
                  color = color,
                  underlined = current,
                )
              }
            }
          }
        }
        if (showLegend) {
          Box(
            Modifier.width(260.dp).fillMaxHeight().padding(start = 18.dp),
          ) {
            Column(
              Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            ) {
              PerformerLegend(
                document = document,
                colors = performerColors,
                activePerformerIds = activeIds,
              )
            }
          }
        }
      }
    }
    else -> Column(
      modifier
        .fillMaxSize()
        .verticalScroll(rememberScrollState())
        .padding(horizontal = 24.dp, vertical = 16.dp),
    ) {
      Text(
        document.plain.ifBlank { "No lyrics found for this track." },
        fontSize = 20.sp,
        lineHeight = 30.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
    }
  }
}

@Composable
private fun TvLyricsMessage(message: String, modifier: Modifier = Modifier) {
  Box(modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
    Text(
      message,
      fontSize = 20.sp,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      textAlign = androidx.compose.ui.text.style.TextAlign.Center,
    )
  }
}

@Composable
private fun TvPlayerPanelContent(
  track: CatalogTrack?,
  client: SyncClient,
  host: String,
  token: String,
  online: Boolean,
  playbackState: State<com.leaktechnologies.eternal.playback.PlaybackUi>,
  lyrics: LyricsReply?,
  lyricsLoading: Boolean,
  lyricsError: String?,
  firstFocus: FocusRequester,
  onSeekLyrics: (Long) -> Unit,
  colourCodedLyrics: Boolean,
  tab: TvPlayerPanelTab,
  onTab: (TvPlayerPanelTab) -> Unit,
  onClose: () -> Unit,
  onSetRating: (Int?) -> Unit,
  modifier: Modifier = Modifier,
) {
  val playback by playbackState
  val infoFocus = remember { FocusRequester() }
  val lyricsFocus = remember { FocusRequester() }
  val creditsFocus = remember { FocusRequester() }
  var tabFocusRequested by remember { mutableStateOf(false) }
  fun tabModifier(
    selected: Boolean,
    requester: FocusRequester,
    left: FocusRequester,
    right: FocusRequester,
  ): Modifier = Modifier
    .focusRequester(requester)
    .focusProperties {
      this.left = left
      this.right = right
      this.up = firstFocus
    }
    .onGloballyPositioned {
      if (selected && !tabFocusRequested) {
        tabFocusRequested = true
        runCatching { requester.requestFocus() }
      }
    }
    Column(
      modifier.fillMaxWidth()
        .clip(RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp))
        .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.94f))
        .border(
          1.dp,
          MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f),
          RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
        )
        .padding(horizontal = 24.dp, vertical = 10.dp),
    ) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(
          onClick = onClose,
          modifier = Modifier
            .size(40.dp)
            .focusRequester(firstFocus)
            .focusProperties {
              down = when (tab) {
                TvPlayerPanelTab.Info -> infoFocus
                TvPlayerPanelTab.Lyrics -> lyricsFocus
                TvPlayerPanelTab.Credits -> creditsFocus
              }
            }
            .tvFocusRing(CircleShape),
        ) {
          Icon(
            Icons.Filled.KeyboardArrowDown,
            contentDescription = "Close lyrics and info",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(24.dp),
          )
        }
        Text(
          "Track info",
          fontSize = 13.sp,
          fontWeight = FontWeight.Medium,
          letterSpacing = 0.4.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.9f),
          modifier = Modifier.padding(start = 8.dp),
        )
        Spacer(Modifier.weight(1f))
        Row(
          Modifier
            .clip(RoundedCornerShape(50))
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f))
            .padding(3.dp),
          horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
          TvPanelTabButton(
            label = "Info",
            selected = tab == TvPlayerPanelTab.Info,
            onClick = { onTab(TvPlayerPanelTab.Info) },
            modifier = tabModifier(
              selected = tab == TvPlayerPanelTab.Info,
              requester = infoFocus,
              left = firstFocus,
              right = lyricsFocus,
            ),
          )
          TvPanelTabButton(
            label = "Lyrics",
            selected = tab == TvPlayerPanelTab.Lyrics,
            onClick = { onTab(TvPlayerPanelTab.Lyrics) },
            modifier = tabModifier(
              selected = tab == TvPlayerPanelTab.Lyrics,
              requester = lyricsFocus,
              left = infoFocus,
              right = creditsFocus,
            ),
          )
          TvPanelTabButton(
            label = "Credits",
            selected = tab == TvPlayerPanelTab.Credits,
            onClick = { onTab(TvPlayerPanelTab.Credits) },
            modifier = tabModifier(
              selected = tab == TvPlayerPanelTab.Credits,
              requester = creditsFocus,
              left = lyricsFocus,
              right = firstFocus,
            ),
          )
        }
      }
      when (tab) {
        TvPlayerPanelTab.Info -> TvTrackInfoContent(
          track, playback, onSetRating, Modifier.weight(1f),
        )
        TvPlayerPanelTab.Lyrics -> TvLyricsPanel(
          trackId = track?.id.orEmpty(),
          lyrics = lyrics,
          loading = lyricsLoading,
          error = lyricsError,
          playback = playback,
          localTrack = track?.localUri != null,
          colourCodedLyrics = colourCodedLyrics,
          onSeek = onSeekLyrics,
          modifier = Modifier.weight(1f),
        )
        TvPlayerPanelTab.Credits -> TvCreditsContent(
          track = track,
          client = client,
          host = host,
          token = token,
          online = online,
          modifier = Modifier.weight(1f),
        )
      }
    }
}

@Composable
private fun TvPanelTabButton(
  label: String,
  selected: Boolean,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
) {
  TextButton(
    onClick = onClick,
    modifier = modifier.height(32.dp).tvFocusRing(RoundedCornerShape(50)),
    shape = RoundedCornerShape(50),
    colors = ButtonDefaults.textButtonColors(
      containerColor = if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
      contentColor = if (selected) MaterialTheme.colorScheme.onPrimaryContainer
      else MaterialTheme.colorScheme.onSurfaceVariant,
    ),
    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
  ) {
    Text(
      label,
      fontSize = 14.sp,
      fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
    )
  }
}

@Composable
private fun TvCreditsContent(
  track: CatalogTrack?,
  client: SyncClient,
  host: String,
  token: String,
  online: Boolean,
  modifier: Modifier = Modifier,
) {
  if (track == null) {
    Box(modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
      Text("Nothing playing.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    return
  }
  var credits by remember(track.id) { mutableStateOf<TrackCreditsReply?>(null) }
  var loading by remember(track.id) { mutableStateOf(false) }
  var error by remember(track.id) { mutableStateOf<String?>(null) }
  LaunchedEffect(track.id, online) {
    if (!online) {
      error = "MusicBrainz credits need the desktop connection."
      return@LaunchedEffect
    }
    if (credits != null &&
      credits?.status != "pending" &&
      credits?.status != "unavailable"
    ) {
      return@LaunchedEffect
    }
    if (credits == null) loading = true
    error = null
    var retryDelay = 1_200L
    repeat(10) {
      val result = runCatching {
        withContext(Dispatchers.IO) { client.trackCredits(host, token, track.id) }
      }
      result.onSuccess { reply ->
        credits = reply
      }.onFailure { failure ->
        if (failure is kotlinx.coroutines.CancellationException) throw failure
        error = failure.message ?: "MusicBrainz credits are unavailable."
        loading = false
        return@LaunchedEffect
      }
      val reply = credits
      if (reply != null && reply.status != "pending") {
        loading = false
        return@LaunchedEffect
      }
      loading = false
      delay(retryDelay)
      retryDelay = (retryDelay * 3 / 2).coerceAtMost(5_000L)
    }
    loading = false
  }
  Column(
    modifier = modifier.fillMaxWidth().padding(top = 14.dp)
      .verticalScroll(rememberScrollState()),
  ) {
    when {
      loading -> Text(
        "Loading MusicBrainz credits\u2026",
        fontSize = 16.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
      credits == null -> Text(
        error ?: "MusicBrainz credits have not been loaded yet.",
        fontSize = 16.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
      credits?.status == "pending" -> Text(
        credits?.message?.ifBlank { "Fetching MusicBrainz credits\u2026" }
          ?: "Fetching MusicBrainz credits\u2026",
        fontSize = 16.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
      credits?.status != "found" -> Text(
        credits?.message?.ifBlank {
          if (credits?.status == "unavailable") "MusicBrainz is unavailable right now."
          else "MusicBrainz has no credits for this recording."
        } ?: "MusicBrainz has no credits for this recording.",
        fontSize = 16.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
      else -> {
        val reply = credits ?: return@Column
        TvInfoRow(
          "Performed by",
          reply.performers.distinct().joinToString(" \u00b7 ").ifBlank { displayArtist(track) },
        )
        val grouped = reply.credits.groupBy { creditRoleLabel(it.role) }
        grouped.entries
          .sortedWith(compareBy({ creditRoleOrder(it.key) }, { it.key }))
          .forEach { (role, entries) ->
            val names = entries.map { entry ->
              if (entry.detail.isBlank()) entry.name else "${entry.name} (${entry.detail})"
            }.distinct()
            TvInfoRow(role, names.joinToString(" \u00b7 "))
          }
        if (reply.releaseTitle.isNotBlank()) TvInfoRow("Release", reply.releaseTitle)
        if (reply.label.isNotBlank()) TvInfoRow("Label", reply.label)
        if (reply.releaseDate.isNotBlank()) TvInfoRow("Release date", reply.releaseDate)
        if (reply.country.isNotBlank()) {
          val country = if (reply.countryName.isBlank()) reply.country
          else "${reply.country} (${reply.countryName})"
          TvInfoRow("Country", country)
        }
        if (reply.releaseType.isNotBlank()) TvInfoRow("Release type", reply.releaseType)
        if (reply.barcode.isNotBlank()) TvInfoRow("Barcode", reply.barcode)
        if (track.composer?.isNotBlank() == true &&
          grouped.keys.none { it.contains("composer", ignoreCase = true) }
        ) {
          TvInfoRow("Composer (tags)", track.composer)
        }
        Text(
          "Credits: ${reply.attribution.ifBlank { "MusicBrainz" }}",
          fontSize = 12.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.75f),
          modifier = Modifier.padding(top = 12.dp),
        )
      }
    }
  }
}

@Composable
private fun TvTrackInfoContent(
  track: CatalogTrack?,
  playback: com.leaktechnologies.eternal.playback.PlaybackUi,
  onSetRating: (Int?) -> Unit,
  modifier: Modifier = Modifier,
) {
  if (track == null) {
    Box(modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
      Text("Nothing playing.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    return
  }
  var rating by remember(track.id) { mutableStateOf(track.rating) }
  LaunchedEffect(track.rating) {
    if (rating == null && track.rating != null) rating = track.rating
  }
  Column(
    modifier = modifier.fillMaxWidth().padding(top = 8.dp)
      .verticalScroll(rememberScrollState()),
  ) {
    Row(Modifier.fillMaxWidth()) {
      Column(Modifier.weight(1f)) {
        TvInfoRow("Artist", displayArtist(track).ifBlank { "Unknown artist" })
        TvInfoRow("Album", track.album.ifBlank { "Unknown album" })
        TvInfoRow("Album artist", displayAlbumArtist(track).ifBlank { "Unknown artist" })
        if (com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
          TvInfoRow("Explicit", "Yes")
        }
        TvInfoRow("Source", if (track.localUri != null) "On this device" else "Desktop library")
        track.trackNumber?.takeIf { it > 0 }?.let { number ->
          val disc = discNumber(track)
          TvInfoRow("Track", if (disc > 1) "Disc $disc, track $number" else "$number")
        }
        TvInfoRow("Format", track.format.ifBlank { "Unknown" })
      }
      Spacer(Modifier.width(32.dp))
      Column(Modifier.weight(1f)) {
        track.bitDepth?.let { TvInfoRow("Bit depth", "$it-bit") }
        track.sampleRateHz?.let { TvInfoRow("Sample rate", tvSampleRate(it)) }
        track.bitRateKbps?.takeIf { it > 0 }?.let { TvInfoRow("Bitrate", "$it kbps") }
        track.channels?.let { TvInfoRow("Channels", if (it == 1) "1 channel" else "$it channels") }
        val duration = playback.durationMs.takeIf { it > 0 } ?: track.durationMs ?: 0
        if (duration > 0) TvInfoRow("Duration", tvClock(duration))
        TvInfoRow(
          "Play count",
          track.playCount?.let { if (it == 1) "1 play" else "$it plays" } ?: "Not played yet",
        )
      }
    }
    Box(
      Modifier.fillMaxWidth().padding(top = 10.dp).height(1.dp)
        .background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f)),
    )
    TvRatingRow(rating, Modifier.padding(top = 6.dp)) { value ->
      rating = value
      onSetRating(value)
    }
  }
}

@Composable
private fun TvRatingRow(
  rating: Int?,
  modifier: Modifier = Modifier,
  onSet: (Int?) -> Unit,
) {
  Row(
    modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 2.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Text(
      "Rating",
      fontSize = 12.sp,
      letterSpacing = 0.3.sp,
      color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.72f),
      modifier = Modifier.width(112.dp),
    )
    val shown = rating ?: 0
    repeat(5) { index ->
      val fullValue = (index + 1) * 20
      val halfValue = fullValue - 10
      val filled = shown >= fullValue
      val halfFilled = !filled && shown >= halfValue
      IconButton(
        onClick = {
          val next = when {
            shown == fullValue -> halfValue
            shown == halfValue -> null
            else -> fullValue
          }
          onSet(next)
        },
        modifier = Modifier.size(32.dp).tvFocusRing(CircleShape),
      ) {
        Box(contentAlignment = Alignment.Center) {
          if (!halfFilled) {
            Icon(
              if (filled) Icons.Filled.Star else Icons.Filled.StarBorder,
              contentDescription = null,
              tint = if (filled) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
              modifier = Modifier.size(20.dp),
            )
          } else {
            Icon(
              Icons.Filled.Star,
              contentDescription = null,
              tint = MaterialTheme.colorScheme.primary,
              modifier = Modifier.size(20.dp).drawWithContent {
                clipRect(right = size.width / 2f) { this@drawWithContent.drawContent() }
              },
            )
            Icon(
              Icons.Filled.StarBorder,
              contentDescription = null,
              tint = MaterialTheme.colorScheme.onSurfaceVariant,
              modifier = Modifier.size(20.dp).drawWithContent {
                clipRect(left = size.width / 2f) { this@drawWithContent.drawContent() }
              },
            )
          }
        }
      }
    }
    val stars = shown / 20.0
    val starsLabel = if (shown % 20 == 0) String.format("%d", shown / 20) else String.format("%.1f", stars)
    Text(
      if (shown <= 0) "Not rated" else "$starsLabel / 5",
      fontSize = 12.sp,
      color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.72f),
      modifier = Modifier.padding(start = 8.dp),
    )
  }
}

@Composable
private fun TvInfoRow(label: String, value: String) {
  Row(
    Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 5.dp),
    verticalAlignment = Alignment.Top,
  ) {
    Text(
      label,
      fontSize = 12.sp,
      lineHeight = 16.sp,
      letterSpacing = 0.3.sp,
      color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.72f),
      modifier = Modifier.width(112.dp).padding(top = 2.dp),
    )
    Text(
      value,
      fontSize = 16.sp,
      lineHeight = 20.sp,
      fontWeight = FontWeight.Medium,
      color = MaterialTheme.colorScheme.onSurface,
    )
  }
}

@Composable
private fun TvQueuePanel(
  controller: androidx.media3.session.MediaController?,
  playback: com.leaktechnologies.eternal.playback.PlaybackUi,
  firstFocus: FocusRequester,
  catalogTracks: List<CatalogTrack> = emptyList(),
  mixEnabled: Boolean = false,
  onToggleMix: () -> Unit = {},
  onClose: () -> Unit,
) {
  val count = controller?.mediaItemCount ?: 0
  var queueMenu by remember { mutableStateOf<TvContextSpec?>(null) }
  val catalogById = remember(catalogTracks) { catalogTracks.associateBy { it.id } }
  LaunchedEffect(Unit) { runCatching { firstFocus.requestFocus() } }
  Box(
    Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.62f))
      .padding(horizontal = 110.dp, vertical = 48.dp),
  ) {
    Column(
      Modifier.fillMaxSize().clip(RoundedCornerShape(22.dp))
        .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.96f))
        .padding(26.dp),
    ) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onClose, modifier = Modifier.focusRequester(firstFocus).tvFocusRing(CircleShape)) {
          Icon(Icons.Filled.ArrowBack, contentDescription = "Close up next")
        }
        Text("UP NEXT", fontSize = 18.sp, letterSpacing = 3.sp,
          fontWeight = FontWeight.SemiBold,
          modifier = Modifier.padding(start = 10.dp))
        Spacer(Modifier.weight(1f))
        Text("${(playback.currentIndex + 1).coerceAtLeast(0)} / $count",
          fontSize = 15.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
      }
      Row(
        modifier = Modifier.fillMaxWidth().padding(top = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          "Continue with Mix after this queue",
          fontSize = 15.sp,
          color = MaterialTheme.colorScheme.onSurface,
          modifier = Modifier.weight(1f),
        )
        Button(
          onClick = onToggleMix,
          modifier = Modifier.tvFocusRing(RoundedCornerShape(18.dp)),
        ) {
          Text(if (mixEnabled) "On" else "Off")
        }
      }
      if (count == 0) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
          Text("Nothing queued.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
      } else {
        LazyColumn(
          modifier = Modifier.weight(1f),
          contentPadding = PaddingValues(top = 14.dp, bottom = 8.dp),
          verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
          items(count) { index ->
            val item = controller?.getMediaItemAt(index)
            val metadata = item?.mediaMetadata
            val title = metadata?.title?.toString().orEmpty().ifBlank { "Track ${index + 1}" }
            val artist = metadata?.artist?.toString().orEmpty()
            val explicit = item?.mediaId?.let(catalogById::get)?.let { track ->
              com.leaktechnologies.eternal.ui.main.isExplicit(track)
            } == true
            TvQueueRow(
              controller = controller,
              index = index,
              current = playback.currentIndex == index,
              title = title,
              artist = artist,
              explicit = explicit,
              onClose = onClose,
              onContext = {
                if (controller != null) {
                  queueMenu = buildTvQueueContextSpec(
                    title = title,
                    subtitle = artist,
                    index = index,
                    currentIndex = playback.currentIndex,
                    count = controller.mediaItemCount,
                    onPlayNow = {
                      controller.seekToDefaultPosition(index)
                      controller.play()
                      onClose()
                    },
                    onMoveUp = { controller.moveMediaItem(index, index - 1) },
                    onMoveDown = { controller.moveMediaItem(index, index + 1) },
                    onRemove = { controller.removeMediaItem(index) },
                  )
                }
              },
            )
          }
        }
      }
    }
  }
  queueMenu?.let { spec ->
    TvContextMenuDialog(spec = spec, onDismiss = { queueMenu = null })
  }
}

@Composable
private fun TvQueueRow(
  controller: androidx.media3.session.MediaController?,
  index: Int,
  current: Boolean,
  title: String,
  artist: String,
  explicit: Boolean,
  onClose: () -> Unit,
  onContext: () -> Unit,
) {
  var focused by remember { mutableStateOf(false) }
  Row(
    Modifier.fillMaxWidth()
      .clip(RoundedCornerShape(10.dp))
      .background(
        if (current) MaterialTheme.colorScheme.primary.copy(alpha = 0.16f)
        else if (focused) MaterialTheme.colorScheme.surfaceVariant
        else Color.Transparent,
      )
      .border(
        if (focused) 2.dp else 0.dp,
        if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
        RoundedCornerShape(10.dp),
      )
      .onFocusChanged { focused = it.isFocused }
      .tvContextClickable(
        onClick = {
          controller?.seekToDefaultPosition(index)
          controller?.play()
          onClose()
        },
        onLongClick = onContext,
      )
      .padding(horizontal = 14.dp, vertical = 12.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Box(Modifier.width(34.dp), contentAlignment = Alignment.Center) {
      if (current) {
        Icon(Icons.Filled.PlayArrow, contentDescription = "Playing",
          tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(18.dp))
      } else {
        Text("${index + 1}", fontSize = 14.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant)
      }
    }
    Column(Modifier.weight(1f).padding(start = 8.dp)) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        TvRolloverText(
          text = title,
          active = focused,
          fontSize = 18.sp,
          modifier = Modifier.weight(1f, fill = false),
          fillWidth = false,
        )
        if (explicit) {
          com.leaktechnologies.eternal.ui.main.ExplicitBadge(
            modifier = Modifier.padding(start = 6.dp),
            size = 14.dp,
          )
        }
      }
      if (artist.isNotBlank()) {
        TvRolloverText(
          text = artist,
          active = focused,
          fontSize = 14.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
      }
    }
    if (current) {
      Text("PLAYING", fontSize = 11.sp, letterSpacing = 1.4.sp,
        color = MaterialTheme.colorScheme.primary)
    }
  }
}
