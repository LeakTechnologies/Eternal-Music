package com.leaktechnologies.eternal.wearapp

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Bundle
import android.util.Base64
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive

private val Paper = Color(0xFFF4F7F5)
private val Ink = Color(0xFF0B1F1C)
private val Teal = Color(0xFF00A88F)
private val Muted = Color(0xFF5E6F69)

class WearMainActivity : ComponentActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    setContent {
      val client = remember { WearRemoteClient(applicationContext) }
      val state by client.state.collectAsStateWithLifecycle()
      val browse by client.browse.collectAsStateWithLifecycle()
      var showBrowse by rememberSaveable { mutableStateOf(false) }
      var browseSection by rememberSaveable { mutableStateOf("root") }
      var browseStack by remember { mutableStateOf(listOf<String>()) }
      DisposableEffect(client) {
        onDispose { client.close() }
      }
      LaunchedEffect(client) {
        while (isActive) {
          client.requestState()
          delay(1500)
        }
      }
      LaunchedEffect(showBrowse, browseSection) {
        if (showBrowse) client.requestBrowse(browseSection)
      }
      BackHandler(enabled = showBrowse) {
        if (browseStack.isNotEmpty()) {
          browseSection = browseStack.last()
          browseStack = browseStack.dropLast(1)
        } else {
          showBrowse = false
        }
      }
      if (showBrowse) {
        BrowseScreen(
          page = browse?.takeIf { it.section == browseSection },
          onBack = {
            if (browseStack.isNotEmpty()) {
              browseSection = browseStack.last()
              browseStack = browseStack.dropLast(1)
            } else {
              showBrowse = false
            }
          },
          onOpen = { item ->
            when (item.kind) {
              "track" -> client.playTrack(item.id, browseSection)
              "play_section" -> client.playSection(item.id)
              else -> {
                browseStack = browseStack + browseSection
                browseSection = item.id
              }
            }
          },
        )
      } else {
        RemoteScreen(
          state = state,
          onPlayPause = client::playPause,
          onPrevious = client::previous,
          onNext = client::next,
          onShuffle = client::toggleShuffle,
          onRepeat = client::cycleRepeat,
          onBrowse = {
            browseSection = "root"
            browseStack = emptyList()
            showBrowse = true
          },
          onOpenArtist = { id ->
            browseSection = id
            browseStack = emptyList()
            showBrowse = true
          },
          onOpenAlbum = { id ->
            browseSection = id
            browseStack = emptyList()
            showBrowse = true
          },
        )
      }
    }
  }
}

@Composable
private fun RemoteScreen(
  state: WatchState,
  onPlayPause: () -> Unit,
  onPrevious: () -> Unit,
  onNext: () -> Unit,
  onShuffle: () -> Unit,
  onRepeat: () -> Unit,
  onBrowse: () -> Unit,
  onOpenArtist: (String) -> Unit,
  onOpenAlbum: (String) -> Unit,
) {
  var browseDrag by remember { mutableFloatStateOf(0f) }
  val browseThreshold = with(LocalDensity.current) { 40.dp.toPx() }
  BoxWithConstraints(
    Modifier.fillMaxSize().background(Color.White).pointerInput(browseThreshold) {
      detectVerticalDragGestures(
        onDragStart = { browseDrag = 0f },
        onVerticalDrag = { change, amount ->
          browseDrag += amount
          change.consume()
        },
        onDragEnd = {
          if (browseDrag <= -browseThreshold) onBrowse()
          browseDrag = 0f
        },
        onDragCancel = { browseDrag = 0f },
      )
    },
    contentAlignment = Alignment.Center,
  ) {
    // Match the diagonal in assets/branding/eternal-mark-square.svg.
    // Keep the front focused on transport; the future reverse owns extra actions.
    Canvas(Modifier.fillMaxSize()) {
      val slash = Path().apply {
        moveTo(0f, 0f)
        lineTo(size.width, 0f)
        lineTo(size.width, size.height * (457.526f / 1080f))
        lineTo(0f, size.height * (787.715f / 1080f))
        close()
      }
      drawPath(slash, Color(0xFF03A89A))
    }
    val markSize = maxHeight * 0.155f
    val markBackground = parseWatchColor(state.markBackground, Paper)
    Box(
      modifier = Modifier.align(Alignment.TopCenter)
        .padding(top = maxHeight * 0.095f)
        .size(markSize)
        .clip(CircleShape)
        .background(markBackground),
      contentAlignment = Alignment.Center,
    ) {
      EternalMark(
        primary = parseWatchColor(state.markPrimary, Teal),
        ink = parseWatchColor(state.markInk, Ink),
        background = markBackground,
        modifier = Modifier.fillMaxSize().padding(markSize * 0.18f),
      )
    }
    Column(
      modifier = Modifier.align(Alignment.TopCenter)
        .padding(top = maxHeight * 0.285f)
        .fillMaxWidth(0.78f).height(maxHeight * 0.25f),
      horizontalAlignment = Alignment.CenterHorizontally,
      verticalArrangement = Arrangement.Center,
    ) {
      Text(
        state.title.ifBlank { "Nothing playing" },
        color = Ink,
        fontSize = 17.sp,
        lineHeight = 19.sp,
        fontWeight = FontWeight.Bold,
        textAlign = TextAlign.Center,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
      )
      if (state.artist.isNotBlank()) {
        Text(
          state.artist,
          color = Ink,
          fontSize = 11.sp,
          textAlign = TextAlign.Center,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.padding(top = 3.dp).then(
            if (state.artistId.isNotBlank()) Modifier.clickable { onOpenArtist(state.artistId) }
            else Modifier,
          ),
        )
      }
      if (state.album.isNotBlank()) {
        Text(
          state.album,
          color = Muted,
          fontSize = 10.sp,
          textAlign = TextAlign.Center,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          modifier = Modifier.padding(top = 1.dp).then(
            if (state.albumId.isNotBlank()) Modifier.clickable { onOpenAlbum(state.albumId) }
            else Modifier,
          ),
        )
      }
    }
    Row(
      modifier = Modifier.align(Alignment.TopCenter)
        .padding(top = maxHeight * 0.565f),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      SmallTransportButton(
        icon = Icons.Filled.Shuffle,
        description = if (state.shuffleOn) "Shuffle on" else "Shuffle off",
        enabled = state.connected,
        tint = if (state.shuffleOn) Teal else Muted,
        onClick = onShuffle,
      )
      SmallTransportButton(
        icon = Icons.Filled.SkipPrevious,
        description = "Previous",
        enabled = state.connected && state.hasPrevious,
        tint = Ink,
        onClick = onPrevious,
      )
      FilledIconButton(
        onClick = onPlayPause,
        enabled = state.connected,
        shape = RoundedCornerShape(24.dp),
        modifier = Modifier.padding(horizontal = 2.dp).width(60.dp).height(48.dp),
        colors = IconButtonDefaults.filledIconButtonColors(
          containerColor = Ink,
          contentColor = Color.White,
        ),
      ) {
        Icon(
          if (state.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
          contentDescription = if (state.isPlaying) "Pause" else "Play",
          modifier = Modifier.size(28.dp),
        )
      }
      SmallTransportButton(
        icon = Icons.Filled.SkipNext,
        description = "Next",
        enabled = state.connected && state.hasNext,
        tint = Ink,
        onClick = onNext,
      )
      SmallTransportButton(
        icon = if (state.repeatMode == "one") Icons.Filled.RepeatOne else Icons.Filled.Repeat,
        description = when (state.repeatMode) {
          "one" -> "Repeat one"
          "all" -> "Repeat all"
          else -> "Repeat off"
        },
        enabled = state.connected,
        tint = if (state.repeatMode == "off") Muted else Teal,
        onClick = onRepeat,
      )
    }
    Text(
      if (state.connected) "${formatTime(state.positionMs)} / ${formatTime(state.durationMs)}"
      else "Open Eternal on your phone",
      color = Muted,
      fontSize = 10.sp,
      textAlign = TextAlign.Center,
      modifier = Modifier.align(Alignment.TopCenter)
        .padding(top = maxHeight * 0.815f).fillMaxWidth(0.7f),
    )
    if (state.connected) {
      Text(
        "Library",
        color = Teal,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        textAlign = TextAlign.Center,
        modifier = Modifier.align(Alignment.TopCenter)
          .padding(top = maxHeight * 0.875f)
          .clickable(onClick = onBrowse),
      )
    }
  }
}

@Composable
private fun SmallTransportButton(
  icon: ImageVector,
  description: String,
  enabled: Boolean,
  tint: Color,
  onClick: () -> Unit,
) {
  Box(
    Modifier.size(32.dp).clip(CircleShape).clickable(enabled = enabled, onClick = onClick),
    contentAlignment = Alignment.Center,
  ) {
    Icon(
      icon,
      contentDescription = description,
      tint = if (enabled) tint else Muted.copy(alpha = 0.45f),
      modifier = Modifier.size(18.dp),
    )
  }
}

@Composable
private fun BrowseScreen(
  page: WatchBrowsePage?,
  onBack: () -> Unit,
  onOpen: (WatchBrowseItem) -> Unit,
) {
  Column(Modifier.fillMaxSize().background(Paper)) {
    Row(
      modifier = Modifier.fillMaxWidth().padding(start = 8.dp, top = 18.dp, end = 8.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      IconButton(onClick = onBack, modifier = Modifier.size(40.dp)) {
        Text("\u2039", color = Ink, fontSize = 26.sp, fontWeight = FontWeight.Bold)
      }
      val headerArt = remember(page?.artwork) {
        page?.artwork?.let(::artworkThumbnail)
      }
      if (headerArt != null) {
        Image(
          bitmap = headerArt,
          contentDescription = null,
          contentScale = ContentScale.Crop,
          modifier = Modifier.size(36.dp).clip(RoundedCornerShape(8.dp)),
        )
        Spacer(Modifier.width(8.dp))
      }
      Text(
        page?.title ?: "Library",
        color = Ink,
        fontSize = 16.sp,
        fontWeight = FontWeight.Bold,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.weight(1f),
      )
    }
    if (page == null) {
      Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(color = Teal, strokeWidth = 2.dp)
      }
    } else if (page.items.isEmpty()) {
      Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Text("Nothing here yet", color = Muted, fontSize = 13.sp)
      }
    } else {
      LazyColumn(Modifier.fillMaxSize().padding(horizontal = 8.dp)) {
        items(page.items) { item ->
          val art = remember(item.artwork) { artworkThumbnail(item.artwork) }
          Row(
            Modifier.fillMaxWidth()
              .clickable { onOpen(item) }
              .padding(horizontal = 8.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            if (art != null) {
              Image(
                bitmap = art,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.size(42.dp).clip(RoundedCornerShape(8.dp)),
              )
              Spacer(Modifier.width(9.dp))
            }
            Column(Modifier.weight(1f)) {
              Text(
                item.label,
                color = Ink,
                fontSize = 13.sp,
                fontWeight = if (item.kind == "play_section") FontWeight.Bold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
              )
              if (item.subtitle.isNotBlank()) {
                Text(
                  item.subtitle,
                  color = Muted,
                  fontSize = 10.sp,
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                )
              }
            }
          }
          Box(Modifier.fillMaxWidth().height(1.dp).background(Color(0x220B1F1C)))
        }
      }
    }
  }
}
private fun artworkThumbnail(encoded: String): ImageBitmap? {
  if (encoded.isBlank()) return null
  return runCatching {
    val bytes = Base64.decode(encoded, Base64.NO_WRAP)
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
  }.getOrNull()
}

@Composable
private fun EternalMark(
  primary: Color,
  ink: Color,
  background: Color,
  modifier: Modifier = Modifier,
) {
  val context = LocalContext.current
  val tones = remember(context, primary, ink, background) {
    themedMarkBitmap(context, listOf(primary, ink, background))
  }
  Image(bitmap = tones, contentDescription = "Eternal", modifier = modifier)
}

private fun themedMarkBitmap(
  context: android.content.Context,
  tones: List<Color>,
): ImageBitmap {
  val source = BitmapFactory.decodeResource(context.resources, R.drawable.eternal_mark)
  val output = Bitmap.createBitmap(source.width, source.height, Bitmap.Config.ARGB_8888)
  val ordered = tones.sortedBy { it.luminance() }
  val dark = ordered.first().toArgb()
  val mid = ordered[ordered.size / 2].toArgb()
  val light = ordered.last().toArgb()
  val pixels = IntArray(source.width * source.height)
  source.getPixels(pixels, 0, source.width, 0, 0, source.width, source.height)
  for (index in pixels.indices) {
    val pixel = pixels[index]
    val alpha = pixel ushr 24 and 0xff
    if (alpha == 0) continue
    val red = pixel shr 16 and 0xff
    val green = pixel shr 8 and 0xff
    val blue = pixel and 0xff
    val luminance = (0.2126f * red + 0.7152f * green + 0.0722f * blue) / 255f
    val tone = when {
      luminance < 0.2f -> dark
      luminance > 0.8f -> light
      else -> mid
    }
    pixels[index] = (alpha shl 24) or (tone and 0x00ffffff)
  }
  output.setPixels(pixels, 0, output.width, 0, 0, output.width, output.height)
  return output.asImageBitmap()
}

private fun parseWatchColor(value: String, fallback: Color): Color =
  runCatching { Color(android.graphics.Color.parseColor(value)) }.getOrDefault(fallback)

private fun formatTime(ms: Long): String {
  val seconds = (ms / 1000).coerceAtLeast(0)
  return "${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}"
}
