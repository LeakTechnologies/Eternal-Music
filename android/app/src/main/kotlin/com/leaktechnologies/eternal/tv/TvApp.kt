package com.leaktechnologies.eternal.tv

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.util.Log
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import android.os.Bundle
import android.speech.RecognizerIntent
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.blur
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.compose.ui.text.TextStyle
import androidx.compose.foundation.text.KeyboardOptions
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.leaktechnologies.eternal.R
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.Discovery
import com.leaktechnologies.eternal.data.DisplaySettings
import com.leaktechnologies.eternal.data.PlayEvent
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.perf.PerfAudit
import com.leaktechnologies.eternal.playback.PlaybackService
import com.leaktechnologies.eternal.playback.PlaybackUi
import com.leaktechnologies.eternal.playback.ReportPlayback
import com.leaktechnologies.eternal.playback.previousOrRestart
import com.leaktechnologies.eternal.playback.rememberPlaybackUiState
import com.leaktechnologies.eternal.ui.main.ArtistPortraitSurface
import com.leaktechnologies.eternal.ui.main.ArtistPlayWindow
import com.leaktechnologies.eternal.ui.main.LocalArtistPortraitRevision
import com.leaktechnologies.eternal.ui.main.LocalWinterFrost
import com.leaktechnologies.eternal.ui.main.CatalogAlbum
import com.leaktechnologies.eternal.ui.main.CatalogArtist
import com.leaktechnologies.eternal.ui.main.ClientUiState
import com.leaktechnologies.eternal.ui.main.HostConnection
import com.leaktechnologies.eternal.ui.main.MainScreenViewModel
import com.leaktechnologies.eternal.ui.main.MixContinuationEffect
import com.leaktechnologies.eternal.ui.main.orderedPlaylists
import com.leaktechnologies.eternal.ui.main.newReleaseHighlightAlbums
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import com.leaktechnologies.eternal.ui.main.StreamQuality
import com.leaktechnologies.eternal.ui.main.TrackArtwork
import com.leaktechnologies.eternal.ui.main.UpdateUiState
import com.leaktechnologies.eternal.ui.main.albumArtworkFallbackId
import com.leaktechnologies.eternal.ui.main.albumCount
import com.leaktechnologies.eternal.ui.main.prefetchArtwork
import com.leaktechnologies.eternal.ui.main.blend
import com.leaktechnologies.eternal.ui.main.catalogAlbums
import com.leaktechnologies.eternal.ui.main.catalogArtistMatches
import com.leaktechnologies.eternal.ui.main.catalogArtists
import com.leaktechnologies.eternal.ui.main.catalogName
import com.leaktechnologies.eternal.ui.main.catalogSortKey
import com.leaktechnologies.eternal.ui.main.controlInk
import com.leaktechnologies.eternal.ui.main.displayArtist
import com.leaktechnologies.eternal.ui.main.LocalAlternateTitleMode
import com.leaktechnologies.eternal.ui.main.trackDisplayTitle
import com.leaktechnologies.eternal.ui.main.mediaItem
import com.leaktechnologies.eternal.ui.main.playerBackdrop
import com.leaktechnologies.eternal.ui.main.playerInk
import com.leaktechnologies.eternal.ui.main.playerSurface
import com.leaktechnologies.eternal.ui.main.readableAccent
import com.leaktechnologies.eternal.ui.main.resolveVoiceQuery
import com.leaktechnologies.eternal.ui.main.recentTrackPlaysById
import com.leaktechnologies.eternal.ui.main.albumKey
import com.leaktechnologies.eternal.ui.main.rememberArtwork
import com.leaktechnologies.eternal.ui.main.rememberArtworkPalette
import com.leaktechnologies.eternal.ui.main.songCount
import com.leaktechnologies.eternal.ui.theme.EternalWordmarkFamily
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice
import kotlinx.coroutines.launch

internal val LocalTvContextMenuOpen = staticCompositionLocalOf<MutableState<Boolean>> {
  mutableStateOf(false)
}

private enum class TvSection(val label: String) {
  Home("Home"),
  Albums("Albums"),
  Artists("Artists"),
  Songs("Songs"),
  Playlists("Playlists"),
}

/**
 * The mark has three source tones: dark, mid and light. Map them to three
 * ordered theme tones so the logo keeps its structure instead of becoming a
 * single-colour silhouette.
 */
@Composable
private fun ThemedMark(modifier: Modifier = Modifier) {
  val context = LocalContext.current
  val primary = MaterialTheme.colorScheme.primary
  val light = MaterialTheme.colorScheme.onSurface
  val dark = MaterialTheme.colorScheme.background
  val image = remember(context, primary, light, dark) {
    themedMarkBitmap(context, listOf(primary, light, dark))
  }
  Image(bitmap = image, contentDescription = "Eternal", modifier = modifier)
}

@Composable
private fun TvSearchPill(
  voiceActive: Boolean,
  onClick: () -> Unit,
  onLongClick: () -> Unit,
  modifier: Modifier = Modifier,
) {
  val angle = remember { Animatable(0f) }
  LaunchedEffect(voiceActive) {
    if (voiceActive) {
      while (true) {
        angle.snapTo(0f)
        angle.animateTo(360f, tween(1_600, easing = LinearEasing))
      }
    } else {
      angle.snapTo(0f)
    }
  }
  val scheme = MaterialTheme.colorScheme
  Box(
    modifier
      .clip(CircleShape)
      .combinedClickable(onClick = onClick, onLongClick = onLongClick),
  ) {
    if (voiceActive) {
      Box(
        Modifier.matchParentSize().graphicsLayer { rotationZ = angle.value }.background(
          Brush.sweepGradient(
            listOf(scheme.primary, scheme.secondary, scheme.tertiary, scheme.primary),
          ),
          CircleShape,
        ),
      )
    }
    Box(
      Modifier.fillMaxSize().padding(if (voiceActive) 3.dp else 0.dp)
        .clip(CircleShape).background(Color.White),
    ) {
      Row(
        Modifier.fillMaxSize().padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Icon(Icons.Filled.Search, contentDescription = null, tint = Color.Black, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(6.dp))
        Text("Search", color = Color.Black, fontSize = 14.sp, fontWeight = FontWeight.Medium)
      }
    }
  }
}

private fun themedMarkBitmap(context: Context, tones: List<Color>): ImageBitmap {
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

private val TvRailWidth = 172.dp

// Production TV lava holds 30 fps (OD-036). Seeking and clock updates are
// decoupled from the lava cadence so playback does not redraw the player tree
// at every display refresh.
private const val TvLavaTargetFps = 30

/** A selection whose queue is still being built or whose media item is not yet active. */
private data class TvPendingPlayback(
  val track: CatalogTrack,
  val requestId: Long,
)

/**
 * The TV monitor briefly reports Checking during its periodic probe. Only a
 * confirmed Offline state after a working session shows the transient overlay,
 * and only once per outage episode, so reconnecting every sixty seconds cannot
 * repeat the notice.
 */
internal fun shouldAnnounceTvOffline(
  connection: HostConnection?,
  everOnline: Boolean,
  alreadyAnnounced: Boolean,
): Boolean = connection == HostConnection.Offline && everOnline && !alreadyAnnounced

/**
 * The first TV shell. It deliberately reuses the phone's connection, catalog and
 * playback service instead of creating a second media stack.
 */
@Composable
fun TvRoot(
  fontChoice: FontChoice,
  themeChoice: ThemeChoice,
  onFontChoiceChange: (FontChoice) -> Unit,
  onThemeChoiceChange: (ThemeChoice) -> Unit,
) {
  remember { PerfAudit.mark("root-enter") }
  val viewModel: MainScreenViewModel = viewModel()
  remember { PerfAudit.mark("viewmodel-ready") }
  val state by viewModel.state.collectAsStateWithLifecycle()
  val update by viewModel.update.collectAsStateWithLifecycle()
  val context = androidx.compose.ui.platform.LocalContext.current
  var controller by remember { mutableStateOf<MediaController?>(null) }
  LaunchedEffect(Unit) { PerfAudit.mark("root-composed") }
  LaunchedEffect(state::class) {
    PerfAudit.mark("state-${state::class.simpleName}")
  }

  DisposableEffect(context) {
    val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
    val future = MediaController.Builder(context, token).buildAsync()
    future.addListener(
      {
        runCatching {
          controller = future.get()
          PerfAudit.mark("controller-ready")
        }
      },
      ContextCompat.getMainExecutor(context),
    )
    onDispose {
      controller?.release()
      MediaController.releaseFuture(future)
    }
  }
  LifecycleResumeEffect(viewModel) {
    viewModel.startMonitoring()
    onPauseOrDispose {
      viewModel.stopMonitoring()
      // Leaving the app (including switching TV inputs or opening another
      // full-screen source) must not keep Eternal audible in the background.
      controller?.pause()
    }
  }
  val playbackState = rememberPlaybackUiState(controller)
  val client = remember(context) { SyncClient { ConnectionStore(context).load()?.tlsPin } }
  val displaySettings = remember(context) { DisplaySettings(context) }

  val connection = when (val current = state) {
    is ClientUiState.Connected -> current.connection
    is ClientUiState.Offline -> HostConnection.Offline
    else -> null
  }
  var everOnline by remember { mutableStateOf(false) }
  var outageNoticeShown by remember { mutableStateOf(false) }
  var connectionLost by remember { mutableStateOf(false) }
  LaunchedEffect(connection) {
    if (connection == HostConnection.Online) {
      everOnline = true
      outageNoticeShown = false
      connectionLost = false
    } else if (shouldAnnounceTvOffline(connection, everOnline, outageNoticeShown)) {
      outageNoticeShown = true
      connectionLost = true
      delay(5_000)
      connectionLost = false
    }
  }

  val lavaController = remember { LavaController() }
  CompositionLocalProvider(
    LocalWinterFrost provides false,
    LocalLavaController provides lavaController,
    LocalArtistPortraitRevision provides (
      (state as? ClientUiState.Connected)?.catalog?.artworkRevision ?: 0L
    ),
  ) {
  Box(Modifier.fillMaxSize().background(lavaController.current.background)) {
  val lavaNow = lavaController.current
  // The one persistent lava view for every TV screen and the player.
  TvLavaBackground(
    colors = lavaNow.colors,
    background = lavaNow.background,
    active = lavaNow.active,
    renderWidth = lavaNow.renderWidth,
    renderHeight = lavaNow.renderHeight,
    speed = lavaNow.speed,
    dim = lavaNow.dim,
    detail = lavaNow.detail,
    scrimTone = lavaNow.scrimTone,
    scrimAlphas = lavaNow.scrimAlphas,
    targetFps = TvLavaTargetFps,
    onGlInfo = { PerfAudit.mark("gl-ready") },
  )
  when (val current = state) {
    is ClientUiState.Connected -> TvLibraryScreen(
      state = current,
      client = client,
      controller = controller,
      playbackState = playbackState,
      viewModel = viewModel,
      fontChoice = fontChoice,
      themeChoice = themeChoice,
      onFontChoiceChange = onFontChoiceChange,
      onThemeChoiceChange = onThemeChoiceChange,
      winterFrost = false,
      onWinterFrostChange = {},
      update = update,
    )
    is ClientUiState.Offline -> TvOfflineScreen(
      state = current,
      onRetry = viewModel::retryRestore,
      onPairAnother = viewModel::forget,
    )
    is ClientUiState.Restoring -> TvStatusScreen(
      title = "Connecting to your desktop",
      detail = current.host,
      onRetry = viewModel::retryRestore,
    )
    is ClientUiState.Connecting -> TvStatusScreen(
      title = "Pairing with your desktop",
      detail = current.host,
      onRetry = null,
    )
    is ClientUiState.NeedsPairing -> TvPairingScreen(
      viewModel = viewModel,
      message = current.message,
    )
    is ClientUiState.Failed -> TvPairingScreen(
      viewModel = viewModel,
      message = current.message,
    )
    // Cold start must not open the pairing surface (and its discovery sockets)
    // before the saved session has been read. That was extra first-frame work
    // and a visible flash for an already-paired TV.
    is ClientUiState.Disconnected -> TvStatusScreen(
      title = "Starting Eternal",
      detail = "",
      onRetry = null,
    )
    else -> TvPairingScreen(viewModel = viewModel, message = "")
  }
  AnimatedVisibility(
    visible = connectionLost,
    enter = slideInVertically(animationSpec = tween(220)) { -it } + fadeIn(tween(160)),
    exit = slideOutVertically(animationSpec = tween(220)) { -it } + fadeOut(tween(160)),
    modifier = Modifier
      .align(Alignment.TopCenter)
      .padding(top = 24.dp)
      .zIndex(20f),
  ) {
    Surface(
      color = MaterialTheme.colorScheme.errorContainer,
      contentColor = MaterialTheme.colorScheme.onErrorContainer,
      shape = RoundedCornerShape(14.dp),
      border = BorderStroke(1.dp, MaterialTheme.colorScheme.error.copy(alpha = 0.55f)),
      shadowElevation = 8.dp,
      modifier = Modifier.widthIn(max = 540.dp),
    ) {
      Row(
        Modifier.padding(horizontal = 22.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
      ) {
        Icon(Icons.Filled.Warning, contentDescription = null, modifier = Modifier.size(26.dp))
        Column {
          Text("Desktop connection lost", fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
          Text(
            "Playback may stop until the desktop reconnects.",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onErrorContainer.copy(alpha = 0.78f),
          )
        }
      }
    }
  }
  val readyUpdate = update as? UpdateUiState.Ready
  if (readyUpdate != null) {
    AlertDialog(
      onDismissRequest = { viewModel.clearUpdate() },
      title = { Text("Update ready") },
      text = { Text("The update was verified. Android will ask you to confirm installation.") },
      confirmButton = {
        TextButton(onClick = {
          val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(readyUpdate.uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
          runCatching { context.startActivity(intent) }
          viewModel.clearUpdate()
        }) { Text("Install") }
      },
      dismissButton = {
        TextButton(onClick = { viewModel.clearUpdate() }) { Text("Cancel") }
      },
    )
  }
  }
  }
}

@Composable
private fun TvPairingScreen(viewModel: MainScreenViewModel, message: String) {
  val discovery = remember { Discovery() }
  val discovered by discovery.hosts.collectAsStateWithLifecycle()
  DisposableEffect(discovery) {
    discovery.start()
    onDispose { discovery.stop() }
  }
  var host by rememberSaveable { mutableStateOf(viewModel.savedHost) }
  var code by rememberSaveable { mutableStateOf("") }
  val hostFocus = remember { FocusRequester() }
  val codeFocus = remember { FocusRequester() }
  LaunchedEffect(discovered) {
    if (host.isBlank() && discovered.isNotEmpty()) {
      val first = discovered.first()
      host = "https://${first.host}:${first.port}"
    }
  }
  // Do not open the TV's on-screen keyboard on entry. It pans the whole
  // pairing surface and hides the title before the user has chosen a field.
  Box(Modifier.fillMaxSize()) {
  TvLibraryLavaBackground()
  Column(
    Modifier.fillMaxSize().padding(horizontal = 96.dp, vertical = 56.dp),
    verticalArrangement = Arrangement.Top,
  ) {
    Row(verticalAlignment = Alignment.CenterVertically) {
      ThemedMark(Modifier.size(52.dp))
      Text("ETERNAL", fontSize = 28.sp, fontFamily = EternalWordmarkFamily,
        color = MaterialTheme.colorScheme.primary, letterSpacing = 6.sp,
        modifier = Modifier.padding(start = 14.dp))
    }
    Text("Your music, on the biggest screen.", fontSize = 48.sp, fontWeight = FontWeight.Bold,
      color = MaterialTheme.colorScheme.onBackground, modifier = Modifier.padding(top = 18.dp))
    Text("Pair with the desktop that hosts your library.", fontSize = 22.sp,
      color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 10.dp))

    Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())) {
    if (message.isNotBlank()) {
      Text(message, color = MaterialTheme.colorScheme.error, fontSize = 18.sp,
        modifier = Modifier.padding(top = 18.dp))
    }

    if (discovered.isNotEmpty()) {
      Text("Found on this network", fontSize = 18.sp, fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 28.dp))
      LazyColumn(Modifier.fillMaxWidth().heightIn(max = 180.dp)) {
        itemsIndexed(discovered, key = { _, item -> "${item.host}:${item.port}" }) { index, item ->
          val selected = host == "https://${item.host}:${item.port}"
          Row(
            Modifier.fillMaxWidth()
              .padding(vertical = 4.dp)
              .border(
                if (selected) 2.dp else 1.dp,
                if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline,
                RoundedCornerShape(10.dp),
              )
              .clickable {
                host = "https://${item.host}:${item.port}"
                codeFocus.requestFocus()
              }
              .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Icon(Icons.Filled.Computer, contentDescription = null)
            Column(Modifier.padding(start = 14.dp)) {
              Text(item.name, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
              Text(if (item.library.isBlank()) item.host else item.library,
                color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 16.sp)
            }
          }
        }
      }
    }

    Row(Modifier.fillMaxWidth().padding(top = 28.dp), horizontalArrangement = Arrangement.spacedBy(20.dp)) {
      OutlinedTextField(
        value = host,
        onValueChange = { host = it },
        label = { Text("Desktop address") },
        singleLine = true,
        textStyle = TextStyle(fontSize = 20.sp),
        modifier = Modifier.weight(1f).focusRequester(hostFocus),
      )
      OutlinedTextField(
        value = code,
        onValueChange = { value -> code = value.filter(Char::isDigit).take(6) },
        label = { Text("Pairing code") },
        singleLine = true,
        textStyle = TextStyle(fontSize = 20.sp),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
        modifier = Modifier.width(220.dp).focusRequester(codeFocus),
      )
    }
    Button(
      onClick = { viewModel.connect(host, code, "Android TV") },
      enabled = host.isNotBlank() && code.length == 6,
      modifier = Modifier.padding(top = 22.dp).height(58.dp).tvFocusRing(RoundedCornerShape(20.dp)),
    ) {
      Text("Connect", fontSize = 20.sp)
    }
    }
  }
  }
}

@Composable
private fun TvStatusScreen(title: String, detail: String, onRetry: (() -> Unit)?) {
  Box(Modifier.fillMaxSize()) {
    TvLibraryLavaBackground()
    Box(Modifier.fillMaxSize().padding(64.dp), contentAlignment = Alignment.Center) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
      CircularProgressIndicator()
      Text(title, fontSize = 30.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(top = 24.dp))
      Text(detail, fontSize = 18.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 8.dp))
      if (onRetry != null) {
        Button(onClick = onRetry, modifier = Modifier.padding(top = 24.dp).tvFocusRing(RoundedCornerShape(20.dp))) { Text("Retry") }
      }
    }
    }
  }
}

@Composable
private fun TvOfflineScreen(
  state: ClientUiState.Offline,
  onRetry: () -> Unit,
  onPairAnother: () -> Unit,
) {
  Box(Modifier.fillMaxSize()) {
    TvLibraryLavaBackground()
    Box(Modifier.fillMaxSize().padding(64.dp), contentAlignment = Alignment.Center) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
      Text("Desktop unavailable", fontSize = 38.sp, fontWeight = FontWeight.Bold)
      Text(state.host, fontSize = 20.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 12.dp))
      Text(state.message, fontSize = 18.sp, color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 10.dp))
      Row(horizontalArrangement = Arrangement.spacedBy(16.dp), modifier = Modifier.padding(top = 28.dp)) {
        Button(onClick = onRetry, modifier = Modifier.tvFocusRing(RoundedCornerShape(20.dp))) {
          Icon(Icons.Filled.Refresh, contentDescription = null)
          Spacer(Modifier.width(8.dp)); Text("Retry")
        }
        OutlinedButton(onClick = onPairAnother, modifier = Modifier.tvFocusRing(RoundedCornerShape(20.dp))) { Text("Pair another desktop") }
      }
    }
  }
  }
}

@Composable
private fun TvPlaybackReporter(
  controller: MediaController?,
  playbackState: State<PlaybackUi>,
  tracks: List<CatalogTrack>,
  onRecent: (CatalogTrack) -> Unit,
  onCompleted: (CatalogTrack) -> Unit,
  onPresenceStart: (CatalogTrack) -> Unit,
  onPresenceHeartbeat: (CatalogTrack, Boolean, Long, Long, Long?) -> Unit,
  onPresenceEnd: (CatalogTrack, String, Long, Long) -> Unit,
) {
  val mediaId by remember(playbackState) {
    derivedStateOf { playbackState.value.mediaId }
  }
  val track = remember(tracks, mediaId) { tracks.firstOrNull { it.id == mediaId } }
  ReportPlayback(
    controller = controller,
    mediaId = mediaId,
    track = track,
    onRecent = onRecent,
    onCompleted = { completed, _ -> onCompleted(completed) },
    onPresenceStart = onPresenceStart,
    onPresenceHeartbeat = onPresenceHeartbeat,
    onPresenceEnd = onPresenceEnd,
  )
}

@Composable
private fun TvLibraryScreen(
  state: ClientUiState.Connected,
  client: SyncClient,
  controller: MediaController?,
  playbackState: State<PlaybackUi>,
  viewModel: MainScreenViewModel,
  fontChoice: FontChoice,
  themeChoice: ThemeChoice,
  onFontChoiceChange: (FontChoice) -> Unit,
  onThemeChoiceChange: (ThemeChoice) -> Unit,
  winterFrost: Boolean,
  onWinterFrostChange: (Boolean) -> Unit,
  update: UpdateUiState,
) {
  val albums = remember(state.catalog.tracks) { catalogAlbums(state.catalog.tracks) }
  LaunchedEffect(Unit) { PerfAudit.mark("library-composed") }
  val context = LocalContext.current
  val displaySettings = remember(context) { DisplaySettings(context) }
  var showAlbumYear by remember { mutableStateOf(displaySettings.showAlbumYear) }
  var colourCodedLyrics by remember { mutableStateOf(displaySettings.colourCodedLyrics) }
  var ignoreLeadingArtistArticles by remember {
    mutableStateOf(displaySettings.ignoreLeadingArtistArticles)
  }
  var showDesktopAddress by remember { mutableStateOf(displaySettings.showDesktopAddress) }
  var alternateTitleMode by remember { mutableStateOf(displaySettings.alternateTitleMode) }
  val hiddenArtists by viewModel.hiddenArtists.collectAsStateWithLifecycle()
  val artistPlayWindow by viewModel.artistPlayWindow.collectAsStateWithLifecycle()
  val mixContinue by viewModel.mixContinue.collectAsStateWithLifecycle()
  val hiddenArtistKeys = remember(hiddenArtists) { hiddenArtists.map(::catalogName).toSet() }
  val artists = remember(state.catalog.tracks, hiddenArtistKeys, ignoreLeadingArtistArticles) {
    catalogArtists(state.catalog.tracks, ignoreLeadingArtistArticles)
      .filterNot { it.key in hiddenArtistKeys }
  }
  val songs = remember(state.catalog.tracks) {
    state.catalog.tracks.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.title })
  }
  // Position ticks every 500 ms while audio is playing. Read only the media id
  // in this screen so the library tree is not recomposed on every tick.
  val mediaId by remember(playbackState) {
    derivedStateOf { playbackState.value.mediaId }
  }
  val playlists = orderedPlaylists(state.catalog.playlists)
  val tracksById = remember(state.catalog.tracks) { state.catalog.tracks.associateBy { it.id } }
  val nowTrack = remember(mediaId, state.catalog.tracks) {
    mediaId?.let { id -> state.catalog.tracks.firstOrNull { it.id == id } }
  }
  val nowArt = rememberArtwork(
    client, state.host, state.token, nowTrack?.id.orEmpty(), 256, nowTrack?.localUri,
    nowTrack?.let { albumArtworkFallbackId(it, state.catalog.tracks) },
  )
  val nowPalette = rememberArtworkPalette(nowArt, nowTrack?.let { albumKey(it).stableId })
  var stablePalette by remember { mutableStateOf<com.leaktechnologies.eternal.ui.main.ArtworkPalette?>(null) }
  LaunchedEffect(nowPalette) { if (nowPalette != null) stablePalette = nowPalette }
  val lavaPalette = nowPalette ?: stablePalette
  val voiceArtistNames = remember(artists) { artists.map { it.name }.distinct() }
  val voiceAlbumTitles = remember(albums) { albums.map { it.title }.distinct() }
  val voiceTrackTitles = remember(state.catalog.tracks) {
    state.catalog.tracks.map { it.title }.distinct()
  }
  TvPlaybackReporter(
    controller = controller,
    playbackState = playbackState,
    tracks = state.catalog.tracks,
    onRecent = { viewModel.recordPlay(state.host, it) },
    onCompleted = { viewModel.recordCompletedPlay(state.host, it) },
    onPresenceStart = { viewModel.startPlaybackPresence(state.host, it) },
    onPresenceHeartbeat = { track, playing, positionMs, audibleMs, _ ->
      viewModel.heartbeatPlaybackPresence(state.host, track, playing, positionMs, audibleMs)
    },
    onPresenceEnd = { track, reason, positionMs, audibleMs ->
      viewModel.endPlaybackPresence(state.host, track, reason, positionMs, audibleMs)
    },
  )
  var sawNetworkOutage by remember { mutableStateOf(false) }
  var resumeAfterOutage by remember { mutableStateOf(false) }
  LaunchedEffect(state.connection, controller) {
    if (state.connection != HostConnection.Online) {
      if (playbackState.value.isPlaying || controller?.playWhenReady == true) {
        resumeAfterOutage = true
      }
      sawNetworkOutage = true
    } else if (controller != null && sawNetworkOutage) {
      if (resumeAfterOutage) {
        controller.prepare()
        controller.play()
      }
      sawNetworkOutage = false
      resumeAfterOutage = false
    }
  }
  var section by rememberSaveable { mutableStateOf(TvSection.Home) }
  var detailStack by remember { mutableStateOf<List<TvDetail>>(emptyList()) }
  val detail = detailStack.lastOrNull()
  var showPlayer by remember { mutableStateOf(false) }
  var pendingPlayback by remember { mutableStateOf<TvPendingPlayback?>(null) }
  var playbackRequest by remember { mutableLongStateOf(0L) }
  val playbackScope = rememberCoroutineScope()
  val mixPlayback by remember(playbackState) {
    derivedStateOf { playbackState.value.copy(positionMs = 0L) }
  }
  MixContinuationEffect(
    controller = controller,
    playback = mixPlayback,
    state = state,
    client = client,
    mixEnabled = mixContinue,
    queueReady = pendingPlayback == null,
    toMediaItem = { mediaItem(client, state.host, it, StreamQuality.Original) },
    onNotice = { },
  )
  LaunchedEffect(controller, mediaId) {
    if (showPlayer &&
      pendingPlayback == null &&
      mediaId == null &&
      controller?.currentMediaItem == null
    ) {
      showPlayer = false
    }
  }
  LaunchedEffect(mediaId, pendingPlayback) {
    val pending = pendingPlayback ?: return@LaunchedEffect
    if (mediaId == pending.track.id) {
      Log.i(
        "EternalTvPerf",
        "request=${pending.requestId} media-id=confirmed track=${pending.track.id}",
      )
      PerfAudit.mark("player-media-confirmed")
      pendingPlayback = null
    }
  }
  var contextMenu by remember { mutableStateOf<TvContextSpec?>(null) }
  val contextMenuOpen = remember { mutableStateOf(false) }
  var playlistCreateTracks by remember { mutableStateOf<List<CatalogTrack>?>(null) }
  var addSongsPlaylist by remember { mutableStateOf<CatalogPlaylist?>(null) }
  var searchOpen by remember { mutableStateOf(false) }
  var searchQuery by remember { mutableStateOf("") }
  var voiceActive by remember { mutableStateOf(false) }
  val voiceScope = rememberCoroutineScope()
  val searchFocus = remember { FocusRequester() }
  LaunchedEffect(searchOpen) {
    if (searchOpen) runCatching { searchFocus.requestFocus() }
  }
  val voiceLauncher = rememberLauncherForActivityResult(
    ActivityResultContracts.StartActivityForResult(),
  ) { result ->
    voiceActive = false
    if (result.resultCode == Activity.RESULT_OK) {
      val transcripts = result.data
        ?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)
        ?.map { it.trim() }
        ?.filter { it.isNotEmpty() }
        .orEmpty()
      if (transcripts.isNotEmpty()) {
        voiceScope.launch {
          val resolved = withContext(Dispatchers.Default) {
            resolveVoiceQuery(
              transcripts = transcripts,
              artistNames = voiceArtistNames,
              albumTitles = voiceAlbumTitles,
              trackTitles = voiceTrackTitles,
            )
          }
          searchQuery = resolved ?: transcripts.first()
          searchOpen = true
        }
      }
    }
  }
  fun launchVoiceSearch() {
    voiceActive = true
    val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
      putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
      putExtra(RecognizerIntent.EXTRA_PROMPT, "Search Eternal")
      putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 5)
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        // Bias the recognizer toward the spellings the library actually has.
        // This is only a hint; the transcript resolver still handles devices
        // and recognizers that ignore it.
        putStringArrayListExtra(
          RecognizerIntent.EXTRA_BIASING_STRINGS,
          ArrayList(voiceArtistNames.take(100)),
        )
      }
    }
    runCatching { voiceLauncher.launch(intent) }
      .onFailure { voiceActive = false }
  }
  val firstFocus = remember { FocusRequester() }
  // The library/content requester must not be shared with the full player:
  // both surfaces stay composed while the player is open, and a requester can
  // only belong to one live focus target. A separate requester also gives the
  // slide time to attach before the player takes focus.
  val playerFocus = remember { FocusRequester() }
  val stateHolder = rememberSaveableStateHolder()
  BackHandler(enabled = contextMenu == null &&
    (showPlayer || detailStack.isNotEmpty() || (!searchOpen && section != TvSection.Home))) {
    when {
      showPlayer -> showPlayer = false
      detailStack.isNotEmpty() -> detailStack = detailStack.dropLast(1)
      else -> section = TvSection.Home
    }
  }
  BackHandler(enabled = searchOpen && contextMenu == null &&
    detailStack.isEmpty() && !showPlayer) {
    searchOpen = false
  }
  LaunchedEffect(section, detail, showPlayer, searchOpen) {
    if (!searchOpen && !showPlayer) runCatching { firstFocus.requestFocus() }
  }
  LaunchedEffect(showPlayer) {
    if (showPlayer) {
      PerfAudit.mark("player-open-requested")
      // The slide is 420 ms; focus the player after its content is attached.
      delay(460)
      runCatching { playerFocus.requestFocus() }
      PerfAudit.mark("player-focus-ready")
    } else {
      PerfAudit.mark("player-closed")
    }
  }

  fun play(track: CatalogTrack, queue: List<CatalogTrack>, shuffle: Boolean = false) {
    val mediaController = controller ?: return
    if (queue.isEmpty() || state.connection != HostConnection.Online) return
    val baseIndex = queue.indexOfFirst { it.id == track.id }.coerceAtLeast(0)
    val playQueue = if (shuffle) listOf(track) + queue.filter { it.id != track.id }.shuffled() else queue
    val index = if (shuffle) 0 else baseIndex
    val requestId = ++playbackRequest
    pendingPlayback = TvPendingPlayback(track, requestId)
    showPlayer = true
    PerfAudit.mark("play-request")
    Log.i(
      "EternalTvPerf",
      "request=$requestId selected track=${track.id} queue=${queue.size}",
    )
    // The player is visible immediately from the selected catalog row. The
    // queue and artwork finish behind that frame rather than delaying it.
    playbackScope.launch {
      val fallback = albumArtworkFallbackId(track, state.catalog.tracks)
      runCatching {
        prefetchArtwork(
          client, state.host, state.token, track.id, 960, track.localUri,
          fallback, context, state.catalog.artworkRevision,
        )
      }
      runCatching {
        prefetchArtwork(
          client, state.host, state.token, track.id, 256, track.localUri,
          fallback, context, state.catalog.artworkRevision,
        )
      }
    }
    playbackScope.launch {
      // Start the bounded queue window in one publish. Mapping all 1,389
      // tracks delayed playback, but starting with only the selected item and
      // replacing the queue while it played audibly restarted the song. A
      // 100-item window is cheap to build and keeps the selected index fixed.
      val window = tvPlaybackWindow(index, playQueue.size)
      val items = withContext(Dispatchers.Default) {
        playQueue.subList(window.start, window.end).map {
          mediaItem(client, state.host, it, StreamQuality.Original)
        }
      }
      if (requestId != playbackRequest) return@launch
      mediaController.shuffleModeEnabled = shuffle
      // A paused transport must not carry over to the newly selected item.
      // Pause the old item before replacing the queue so it cannot briefly
      // resume while the new stream loads; playback starts after the swap.
      mediaController.playWhenReady = false
      mediaController.setMediaItems(items, window.selectedIndex, 0L)
      mediaController.prepare()
      mediaController.play()
      mediaController.playWhenReady = true
      Log.w(
        "EternalTvPerf",
        "request=$requestId controller queue started index=${window.selectedIndex} items=${items.size}",
      )
    }
  }

  fun openArtist(name: String) {
    val requested = name.trim()
    if (requested.isEmpty()) return
    val local = artists.firstOrNull { catalogName(it.name) == catalogName(requested) }
    detailStack = detailStack + TvDetail.Artist(
      local ?: CatalogArtist(catalogName(requested), requested, emptyList()),
    )
  }

  fun notify(message: String) {
    if (message.isNotBlank()) runCatching {
      Toast.makeText(context, message, Toast.LENGTH_SHORT).show()
    }
  }

  fun playNext(track: CatalogTrack) {
    val player = controller ?: return
    if (state.connection != HostConnection.Online) return
    val item = mediaItem(client, state.host, track, StreamQuality.Original)
    if (!player.shuffleModeEnabled) {
      if (player.repeatMode == Player.REPEAT_MODE_ONE) {
        player.repeatMode = Player.REPEAT_MODE_ALL
      }
      val current = player.currentMediaItemIndex
      if (current == C.INDEX_UNSET) {
        player.setMediaItem(item)
        player.prepare()
      } else {
        player.addMediaItem(current + 1, item)
      }
      notify("\"${track.title}\" will play next.")
      return
    }
    val future = player.sendCustomCommand(
      PlaybackService.PLAY_NEXT_COMMAND,
      Bundle().apply {
        putBundle(PlaybackService.PLAY_NEXT_ITEM_KEY, item.toBundle())
        putString(PlaybackService.PLAY_NEXT_URI_KEY, item.localConfiguration?.uri?.toString())
      },
    )
    future.addListener(
      {
        val result = runCatching { future.get() }.getOrNull()
        if (result?.resultCode == androidx.media3.session.SessionResult.RESULT_SUCCESS) {
          notify("\"${track.title}\" will play next.")
        } else {
          notify("Could not add \"${track.title}\" to Play Next.")
        }
      },
      ContextCompat.getMainExecutor(context),
    )
  }

  fun addToQueue(tracks: List<CatalogTrack>) {
    val player = controller ?: return
    if (tracks.isEmpty() || state.connection != HostConnection.Online) return
    player.addMediaItems(
      tracks.map { mediaItem(client, state.host, it, StreamQuality.Original) },
    )
    notify(if (tracks.size == 1) "Added to queue." else "Added ${tracks.size} songs to queue.")
  }

  fun openPlaylistPicker(tracks: List<CatalogTrack>) {
    if (tracks.isEmpty()) return
    val choices = orderedPlaylists(state.catalog.playlists)
      .filter { !it.smart && !it.localOnly }
    val pickerActions = buildList {
      add(
        TvContextAction(
          label = "New playlist\u2026",
          icon = { Icon(Icons.Filled.Add, contentDescription = null) },
          separatorAfter = choices.isNotEmpty(),
        ) {
          contextMenu = null
          contextMenuOpen.value = false
          playlistCreateTracks = tracks
        },
      )
      choices.forEach { playlist ->
        add(
          TvContextAction(
            label = playlist.name,
            icon = { Icon(Icons.Filled.QueueMusic, contentDescription = null) },
          ) {
            contextMenu = null
            contextMenuOpen.value = false
            viewModel.addToPlaylist(playlist.id, tracks) { error ->
              notify(
                error ?: if (tracks.size == 1) {
                  "Added to ${playlist.name}."
                } else {
                  "Added ${tracks.size} songs to ${playlist.name}."
                },
              )
            }
          },
        )
      }
    }
    contextMenu = TvContextSpec(
      title = "Save to playlist",
      subtitle = songCount(tracks.size),
      actions = pickerActions,
    )
    contextMenuOpen.value = true
  }

  val menuActions = TvContextMenuActions(
    open = {
      contextMenu = it
      contextMenuOpen.value = true
    },
    play = { track, queue, shuffle -> play(track, queue, shuffle) },
    playNext = ::playNext,
    addToQueue = ::addToQueue,
    openArtist = ::openArtist,
    openAlbumForTrack = { track ->
      albums.firstOrNull { it.key.stableId == albumKey(track).stableId }?.let { album ->
        detailStack = detailStack + TvDetail.Album(album)
      }
    },
    saveToPlaylist = ::openPlaylistPicker,
    createPlaylist = { tracks ->
      if (tracks.isNotEmpty()) playlistCreateTracks = tracks
    },
    addSongsToPlaylist = { playlist, _ -> addSongsPlaylist = playlist },
    setArtistHidden = { name, hidden -> viewModel.setArtistHidden(name, hidden) },
  )

  val hasPlayer = pendingPlayback != null || mediaId != null
  val playerInset by animateDpAsState(
    targetValue = if (hasPlayer && !showPlayer) 88.dp else 0.dp,
    animationSpec = tween(260),
    label = "tv-player-inset",
  )
  val lavaBackground = MaterialTheme.colorScheme.background
  val lavaPrimary = MaterialTheme.colorScheme.primary
  val nowLavaColors = remember(lavaPalette, lavaBackground, lavaPrimary) {
    val vibrant = com.leaktechnologies.eternal.ui.main.playerBackdrop(lavaPalette?.vibrant, lavaBackground)
    val muted = com.leaktechnologies.eternal.ui.main.playerBackdrop(lavaPalette?.muted, lavaBackground)
    val accent = com.leaktechnologies.eternal.ui.main.readableAccent(
      lavaPalette?.muted?.blend(Color.White, 0.55f) ?: lavaPrimary, lavaBackground
    )
    lavaPalette?.colors.orEmpty().take(8).ifEmpty { listOf(vibrant, muted, accent) }
  }
  Box(Modifier.fillMaxSize()) {
  TvLibraryLavaBackground(
    active = !showPlayer && detail == null,
    paletteColors = nowLavaColors,
    paletteBackground = lavaBackground,
  )
  CompositionLocalProvider(
    LocalTvContextMenuActions provides menuActions,
    LocalTvContextMenuOpen provides contextMenuOpen,
    LocalAlternateTitleMode provides alternateTitleMode,
  ) {
  // The shared lava host sits behind all screens. Hide the library while the
  // full player is open so its rows cannot show through the transparent player
  // backdrop.
  val libraryAlpha by androidx.compose.animation.core.animateFloatAsState(
    targetValue = if (showPlayer) 0f else 1f,
    animationSpec = androidx.compose.animation.core.tween(if (showPlayer) 180 else 260),
    label = "library-alpha",
  )
  Row(Modifier.fillMaxSize().alpha(libraryAlpha)) {
    TvRail(
      section = section,
      settingsSelected = detail is TvDetail.Settings,
      connection = state.connection,
      host = state.host,
      showDesktopAddress = showDesktopAddress,
      voiceActive = voiceActive,
      onSearch = { searchOpen = true },
      onVoiceSearch = { launchVoiceSearch() },
      onSection = {
        // A section choice is a top-level navigation action. Leave search the
        // same way Back does instead of keeping its results over the section.
        searchOpen = false
        section = it
        detailStack = emptyList()
      },
      onSettings = { detailStack = detailStack + TvDetail.Settings },
    )
    Column(Modifier.weight(1f).fillMaxHeight().padding(bottom = playerInset)) {
      if (detail != null) {
        val detailKey =
          when (val current = detail) {
            is TvDetail.Album -> "album:${current.album.key.stableId}"
            is TvDetail.Artist -> "artist:${current.artist.key}"
            is TvDetail.Playlist -> "playlist:${current.playlist.id}"
            is TvDetail.RankedShelf -> "ranked:${current.kind}:${current.title}"
            TvDetail.Settings -> "settings"
            null -> "none"
          }
        Box(Modifier.weight(1f)) {
          stateHolder.SaveableStateProvider(detailKey) {
            when (val current = detail) {
              is TvDetail.Album -> TvAlbumDetail(
                album = current.album,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                showAlbumYear = showAlbumYear,
                onBack = { detailStack = detailStack.dropLast(1) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
                onOpenArtist = ::openArtist,
              )
              is TvDetail.Artist -> TvArtistDetail(
                artist = current.artist,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                onBack = { detailStack = detailStack.dropLast(1) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
                onOpenAlbum = { album -> detailStack = detailStack + TvDetail.Album(album) },
                onOpenArtist = ::openArtist,
              )
              is TvDetail.Playlist -> TvPlaylistDetail(
                playlist = current.playlist,
                allTracks = state.catalog.tracks,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                onBack = { detailStack = detailStack.dropLast(1) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
              )
              is TvDetail.RankedShelf -> TvRankedShelfDetail(
                detail = current,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                onBack = { detailStack = detailStack.dropLast(1) },
                onOpenAlbum = { album -> detailStack = detailStack + TvDetail.Album(album) },
                onOpenArtist = { artist -> detailStack = detailStack + TvDetail.Artist(artist) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
                onHideArtist = { artist -> viewModel.setArtistHidden(artist.name, true) },
              )
              TvDetail.Settings -> TvSettingsScreen(
                state = state,
                firstFocus = firstFocus,
                fontChoice = fontChoice,
                themeChoice = themeChoice,
                onFontChoiceChange = onFontChoiceChange,
                onThemeChoiceChange = onThemeChoiceChange,
                showAlbumYear = showAlbumYear,
                onShowAlbumYearChange = { checked ->
                  showAlbumYear = checked
                  displaySettings.showAlbumYear = checked
                },
                colourCodedLyrics = colourCodedLyrics,
                onColourCodedLyricsChange = { checked ->
                  colourCodedLyrics = checked
                  displaySettings.colourCodedLyrics = checked
                },
                winterFrost = winterFrost,
                onWinterFrostChange = onWinterFrostChange,
                showDesktopAddress = showDesktopAddress,
                onShowDesktopAddressChange = { checked ->
                  showDesktopAddress = checked
                  displaySettings.showDesktopAddress = checked
                },
                ignoreLeadingArtistArticles = ignoreLeadingArtistArticles,
                onIgnoreLeadingArtistArticlesChange = { checked ->
                  ignoreLeadingArtistArticles = checked
                  displaySettings.ignoreLeadingArtistArticles = checked
                },
                alternateTitleMode = alternateTitleMode,
                onAlternateTitleModeChange = { mode ->
                  alternateTitleMode = mode
                  displaySettings.alternateTitleMode = mode
                },
                artistPlayWindow = artistPlayWindow,
                onArtistPlayWindowChange = { window -> viewModel.setArtistPlayWindow(window) },
                hiddenArtists = hiddenArtists,
                onUnhideArtist = { artist -> viewModel.setArtistHidden(artist, false) },
                update = update,
                onUpdate = { viewModel.checkForUpdate() },
                onBack = { detailStack = detailStack.dropLast(1) },
                onReconnect = viewModel::retryRestore,
                onPairAnother = viewModel::forget,
              )
              null -> {}
            }
          }
        }
      } else {
        Row(
          verticalAlignment = Alignment.CenterVertically,
          modifier = Modifier.fillMaxWidth().padding(start = 24.dp, top = 18.dp, end = 24.dp, bottom = 0.dp),
        ) {
          Column {
            Text(
              when (section) {
                TvSection.Home -> "Your Library"
                TvSection.Albums -> "Albums"
                TvSection.Artists -> "Artists"
                TvSection.Songs -> "Songs"
                TvSection.Playlists -> "Playlists"
              },
              fontSize = 20.sp,
              fontWeight = FontWeight.Bold,
            )
            Text(
              when (section) {
                TvSection.Home -> "${state.catalog.tracks.size} songs \u00b7 " +
                  "${albums.size} albums \u00b7 ${artists.size} artists"
                TvSection.Albums -> albumCount(albums.size)
                TvSection.Artists -> "${artists.size} artists"
                TvSection.Songs -> songCount(songs.size)
                TvSection.Playlists -> "${playlists.size} playlists"
              },
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              fontSize = 13.sp,
              modifier = Modifier.padding(top = 1.dp),
            )
          }
          if (section == TvSection.Home) {
            Spacer(Modifier.width(16.dp))
            Button(
              onClick = { songs.randomOrNull()?.let { play(it, songs, shuffle = true) } },
              enabled = songs.isNotEmpty(),
              modifier = Modifier.height(36.dp),
            ) {
              Icon(painterResource(R.drawable.eternal_shuffle), contentDescription = null,
                modifier = Modifier.size(20.dp))
              Spacer(Modifier.width(8.dp))
              Text("Shuffle all")
            }
          }
          Spacer(Modifier.weight(1f))
          Row(
            Modifier.align(Alignment.Top),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Text(
              state.catalog.library.ifBlank { "Music" },
              fontSize = 14.sp,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.width(10.dp))
            TvConnectionDot(state.connection)
          }
        }
        Box(Modifier.weight(1f)) {
          if (searchOpen) {
            TvSearchPanel(
              query = searchQuery,
              onQuery = { searchQuery = it },
              tracks = state.catalog.tracks,
              client = client,
              host = state.host,
              token = state.token,
              firstFocus = searchFocus,
              onOpenAlbum = { album ->
                detailStack = detailStack + TvDetail.Album(album)
              },
              onOpenArtist = { artist ->
                detailStack = detailStack + TvDetail.Artist(artist)
              },
              onPlay = { track, queue -> play(track, queue, false) },
            )
          } else {
          stateHolder.SaveableStateProvider("section:${section}") {
            when (section) {
              TvSection.Home -> TvHomeSection(
                viewModel = viewModel,
                albums = albums,
                artists = artists,
                playlists = playlists,
                tracksById = tracksById,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                onOpenAlbum = { album -> detailStack = detailStack + TvDetail.Album(album) },
                onOpenArtist = { artist -> detailStack = detailStack + TvDetail.Artist(artist) },
                onOpenPlaylist = { playlist -> detailStack = detailStack + TvDetail.Playlist(playlist) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
                onExpandShelf = { shelf -> detailStack = detailStack + shelf },
              )
              TvSection.Albums -> TvAlbumGrid(
                albums = albums,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                onOpen = { album -> detailStack = detailStack + TvDetail.Album(album) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
              )
              TvSection.Artists -> TvArtistGrid(
                artists = artists,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                onOpen = { artist -> detailStack = detailStack + TvDetail.Artist(artist) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
                onHide = { artist -> viewModel.setArtistHidden(artist.name, true) },
              )
              TvSection.Songs -> TvSongList(
                songs = songs,
                firstFocus = firstFocus,
                onPlay = { track -> play(track, songs) },
              )
              TvSection.Playlists -> TvPlaylistList(
                playlists = playlists,
                tracksById = tracksById,
                client = client,
                host = state.host,
                token = state.token,
                firstFocus = firstFocus,
                onOpen = { playlist -> detailStack = detailStack + TvDetail.Playlist(playlist) },
                onPlay = { track, queue, shuffle -> play(track, queue, shuffle) },
              )
            }
          }
        }
        }
      }
    }
  }
  }
    if (hasPlayer) {
      TvPlayerHost(
        expanded = showPlayer,
        state = state,
        client = client,
        controller = controller,
        playbackState = playbackState,
        pendingTrack = pendingPlayback?.track,
        firstFocus = playerFocus,
        showAlbumYear = showAlbumYear,
        colourCodedLyrics = colourCodedLyrics,
        onOpen = { showPlayer = true },
        onClose = { showPlayer = false },
        mixEnabled = mixContinue,
        onToggleMix = viewModel::toggleMixContinue,
        onOpenArtist = { name ->
          showPlayer = false
          openArtist(name)
        },
        onOpenAlbum = { track ->
          val album = albums.firstOrNull { group -> group.tracks.any { it.id == track.id } }
          if (album != null) {
            showPlayer = false
            detailStack = detailStack + TvDetail.Album(album)
          }
        },
        onRatingApplied = viewModel::setRating,
      )
    }
  contextMenu?.let { spec ->
    TvContextMenuDialog(
      spec = spec,
      onDismiss = {
        contextMenu = null
        contextMenuOpen.value = false
      },
    )
  }
  playlistCreateTracks?.let { tracks ->
    TvCreatePlaylistDialog(
      trackCount = tracks.size,
      onDismiss = { playlistCreateTracks = null },
      onCreate = { name ->
        playlistCreateTracks = null
        viewModel.createPlaylist(name, tracks) { error ->
          notify(error ?: "Created playlist \u201c$name\u201d.")
        }
      },
    )
  }
  addSongsPlaylist?.let { playlist ->
    TvAddSongsDialog(
      playlistName = playlist.name,
      tracks = state.catalog.tracks,
      onDismiss = { addSongsPlaylist = null },
      onAdd = { selected ->
        addSongsPlaylist = null
        viewModel.addToPlaylist(playlist.id, selected) { error ->
          notify(
            error ?: if (selected.size == 1) {
              "Added 1 song to ${playlist.name}."
            } else {
              "Added ${selected.size} songs to ${playlist.name}."
            },
          )
        }
      },
    )
  }
}
}

@Composable
private fun TvSearchPanel(
  query: String,
  onQuery: (String) -> Unit,
  tracks: List<CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onOpenAlbum: (CatalogAlbum) -> Unit,
  onOpenArtist: (CatalogArtist) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit,
) {
  val term = query.trim()
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  val albums = remember(tracks, term) {
    if (term.isBlank()) emptyList()
    else catalogAlbums(tracks).filter {
      it.title.contains(term, true) || it.artist.contains(term, true)
    }.take(8)
  }
  val artists = remember(tracks, term) {
    if (term.isBlank()) emptyList()
    else catalogArtists(tracks).filter { catalogArtistMatches(it, term) }.take(8)
  }
  val songs = remember(tracks, term) {
    if (term.isBlank()) emptyList()
    else tracks.filter { track ->
      listOf(track.title, track.artist, track.album, track.albumArtist)
        .any { it.contains(term, true) }
    }.take(12)
  }
  Column(Modifier.fillMaxSize().padding(horizontal = 28.dp, vertical = 8.dp)) {
    OutlinedTextField(
      value = query,
      onValueChange = onQuery,
      singleLine = true,
      textStyle = TextStyle(fontSize = 20.sp),
      leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
      placeholder = { Text("Search songs, albums and artists") },
      keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
      modifier = Modifier
        .fillMaxWidth(0.62f)
        .focusRequester(firstFocus)
        .onPreviewKeyEvent { event ->
          if (event.type == KeyEventType.KeyDown &&
            (event.key == Key.Backspace || event.key == Key.Delete)
          ) {
            onQuery(query.dropLast(1))
            true
          } else {
            false
          }
        },
    )
    if (term.isBlank()) {
      Text(
        "Type a song, album or artist.",
        modifier = Modifier.padding(top = 18.dp),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
      )
    } else {
      LazyColumn(Modifier.weight(1f).padding(top = 8.dp)) {
        if (artists.isEmpty() && albums.isEmpty() && songs.isEmpty()) {
          item { Text("No results in this library.", color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
        if (artists.isNotEmpty()) {
          item { Text("Artists", fontSize = 16.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(vertical = 6.dp)) }
          items(artists, key = { "search-artist:${it.key}" }) { artist ->
            Row(
              Modifier.fillMaxWidth().tvFocusRing(RoundedCornerShape(8.dp))
                .tvContextClickable(
                  onClick = { if (!contextMenuOpen.value) onOpenArtist(artist) },
                  onLongClick = { showTvArtistMenu(menuActions, artist) },
                )
                .padding(vertical = 6.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              ArtistPortraitSurface(
                client, host, token, artist.name,
                artist.tracks.firstOrNull()?.id.orEmpty(),
                artist.tracks.firstOrNull()?.localUri,
                Modifier.size(52.dp), CircleShape, cachedOnly = true,
              )
              Column(Modifier.weight(1f).padding(start = 14.dp)) {
                Text(artist.name, fontSize = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(songCount(artist.tracks.size), fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
              }
            }
          }
        }
        if (albums.isNotEmpty()) {
          item { Text("Albums", fontSize = 16.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(vertical = 6.dp)) }
          items(albums, key = { "search-album:${it.key.stableId}" }) { album ->
            Row(
              Modifier.fillMaxWidth().tvFocusRing(RoundedCornerShape(8.dp))
                .tvContextClickable(
                  onClick = { if (!contextMenuOpen.value) onOpenAlbum(album) },
                  onLongClick = { showTvAlbumMenu(menuActions, album) },
                )
                .padding(vertical = 6.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              TvArtwork(client, host, token, album.tracks.first().id, 52.dp, RoundedCornerShape(6.dp), album.tracks.first().localUri)
              Column(Modifier.weight(1f).padding(start = 14.dp)) {
                Text(album.title, fontSize = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(album.artist, fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
              }
            }
          }
        }
        if (songs.isNotEmpty()) {
          item { Text("Songs", fontSize = 16.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(vertical = 6.dp)) }
          items(songs, key = { "search-song:${it.id}" }) { track ->
            Row(
              Modifier.fillMaxWidth().tvFocusRing(RoundedCornerShape(8.dp))
                .tvContextClickable(
                  onClick = { if (!contextMenuOpen.value) onPlay(track, songs) },
                  onLongClick = { showTvTrackMenu(menuActions, track, songs) },
                )
                .padding(vertical = 6.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              TvArtwork(client, host, token, track.id, 52.dp, RoundedCornerShape(6.dp), track.localUri)
              Column(Modifier.weight(1f).padding(start = 14.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                  Text(
                    track.title,
                    fontSize = 18.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                  )
                  if (com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
                    com.leaktechnologies.eternal.ui.main.ExplicitBadge(modifier = Modifier.padding(start = 6.dp), size = 13.dp)
                  }
                }
                Text(displayArtist(track), fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
              }
            }
          }
        }
      }
    }
  }
}

/** A low-contrast, theme-derived field for library browsing surfaces. */
@Composable
private fun TvLibraryLavaBackground(
  active: Boolean = true,
  paletteColors: List<Color>? = null,
  paletteBackground: Color? = null,
) {
  val scheme = MaterialTheme.colorScheme
  val themeBackground = scheme.background
  val background = paletteBackground ?: themeBackground
  val colors = remember(
    paletteColors, paletteBackground,
    scheme.primary, scheme.secondary, scheme.tertiary,
    scheme.primaryContainer, scheme.secondaryContainer, scheme.tertiaryContainer,
    themeBackground,
  ) {
    val base = paletteColors?.takeIf { it.isNotEmpty() } ?: listOf(
      scheme.primary,
      scheme.secondary,
      scheme.tertiary,
      scheme.primaryContainer,
      scheme.secondaryContainer,
      scheme.tertiaryContainer,
    )
    base.map { lerp(it, background, if (paletteColors == null) 0.45f else 0.10f) }
  }
  // Use a lower-cost field for library browsing surfaces on TV. The same fixed
  // resolution is used by detail/player overlays so slot changes never resize
  // the shared TextureView buffer; target FPS is capped separately.
  LavaBase(
    colors = colors,
    background = background,
    active = active,
    speed = 0.55f,
    dim = 0f,
    detail = 1f,
    renderWidth = TvLavaRenderWidth,
    renderHeight = TvLavaRenderHeight,
  )
  Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.10f)))
}

@Composable
private fun TvRail(
  section: TvSection,
  settingsSelected: Boolean,
  connection: HostConnection,
  host: String,
  showDesktopAddress: Boolean,
  voiceActive: Boolean,
  onSearch: () -> Unit,
  onVoiceSearch: () -> Unit,
  onSection: (TvSection) -> Unit,
  onSettings: () -> Unit,
) {
  Column(
    Modifier.width(TvRailWidth).fillMaxHeight().background(MaterialTheme.colorScheme.surfaceVariant)
      .padding(start = 14.dp, end = 14.dp, top = 12.dp),
  ) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
      ThemedMark(Modifier.size(40.dp))
      Spacer(Modifier.width(6.dp))
      TvSearchPill(
        voiceActive = voiceActive,
        onClick = onSearch,
        onLongClick = onVoiceSearch,
        modifier = Modifier.weight(1f).height(36.dp),
      )
    }
    Spacer(Modifier.height(8.dp))
    TvRailItem(TvSection.Home, section == TvSection.Home) { onSection(TvSection.Home) }
    Spacer(Modifier.height(4.dp))
    TvSection.entries.filter { it != TvSection.Home }.forEach { item ->
      TvRailItem(item, item == section) { onSection(item) }
    }
    Spacer(Modifier.weight(1f))
    // Connection state and Settings form one compact group at the bottom of
    // the rail: separator above the state, Settings directly below the address.
    HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f))
    Spacer(Modifier.height(8.dp))
    TvConnectionStatus(connection, host, showDesktopAddress)
    Spacer(Modifier.height(2.dp))
    TvRailRow("Settings", Icons.Filled.Settings, settingsSelected, onSettings)
    Spacer(Modifier.height(8.dp))
  }
}

@Composable
private fun TvConnectionStatus(
  connection: HostConnection,
  host: String,
  showAddress: Boolean,
) {
  val color = when (connection) {
    HostConnection.Online -> Color(0xFF53C76A)
    HostConnection.Checking -> Color(0xFFFFC857)
    HostConnection.Offline -> Color(0xFFE57373)
  }
  val label = when (connection) {
    HostConnection.Online -> "Online"
    HostConnection.Checking -> "Checking"
    HostConnection.Offline -> "Offline"
  }
  Column(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 6.dp)) {
    Row(verticalAlignment = Alignment.CenterVertically) {
      Box(Modifier.size(8.dp).background(color, CircleShape))
      Spacer(Modifier.width(6.dp))
      Text(
        label,
        fontSize = 12.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 1,
      )
    }
    if (showAddress && host.isNotBlank()) {
      Text(
        host.removePrefix("https://").removePrefix("http://").trimEnd('/'),
        fontSize = 10.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.8f),
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(top = 2.dp),
      )
    }
  }
}

@Composable
private fun TvRailItem(section: TvSection, selected: Boolean, onClick: () -> Unit) {
  val icon = when (section) {
    TvSection.Home -> Icons.Filled.Home
    TvSection.Albums -> Icons.Filled.Album
    TvSection.Artists -> Icons.Filled.Person
    TvSection.Songs -> Icons.Filled.MusicNote
    TvSection.Playlists -> Icons.Filled.QueueMusic
  }
  TvRailRow(section.label, icon, selected, onClick)
}

@Composable
private fun TvRailRow(
  label: String,
  icon: androidx.compose.ui.graphics.vector.ImageVector,
  selected: Boolean,
  onClick: () -> Unit,
) {
  var focused by remember { mutableStateOf(false) }
  Row(
    Modifier.fillMaxWidth()
      .padding(vertical = 1.dp)
      .background(
        if (selected) MaterialTheme.colorScheme.primaryContainer
        else if (focused) MaterialTheme.colorScheme.surface
        else Color.Transparent,
        RoundedCornerShape(10.dp),
      )
      .border(
        if (focused) 2.dp else 0.dp,
        if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
        RoundedCornerShape(10.dp),
      )
      .onFocusChanged { focused = it.isFocused }
      .clickable(onClick = onClick)
      .padding(horizontal = 10.dp, vertical = 6.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Icon(
      icon,
      contentDescription = null,
      modifier = Modifier.size(20.dp),
      tint = if (selected) MaterialTheme.colorScheme.onPrimaryContainer
      else MaterialTheme.colorScheme.onSurfaceVariant,
    )
    Text(label, fontSize = 14.sp, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
      modifier = Modifier.padding(start = 8.dp),
      color = if (selected) MaterialTheme.colorScheme.onPrimaryContainer
      else MaterialTheme.colorScheme.onSurface)
  }
}

/**
 * Recent-play history changes five seconds into every track. Collect it in
 * its own recompose scope so the full player, rail and library lava host do
 * not recompose behind the open player.
 */
@Composable
private fun TvHomeSection(
  viewModel: MainScreenViewModel,
  albums: List<CatalogAlbum>,
  artists: List<CatalogArtist>,
  playlists: List<CatalogPlaylist>,
  tracksById: Map<String, CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onOpenAlbum: (CatalogAlbum) -> Unit,
  onOpenArtist: (CatalogArtist) -> Unit,
  onOpenPlaylist: (CatalogPlaylist) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
  onExpandShelf: (TvDetail.RankedShelf) -> Unit = {},
) {
  val recent by viewModel.recent.collectAsStateWithLifecycle()
  val playHistory by viewModel.playHistory.collectAsStateWithLifecycle()
  val recentTrackPlays by viewModel.recentTrackPlays.collectAsStateWithLifecycle()
  val artistPlayWindow by viewModel.artistPlayWindow.collectAsStateWithLifecycle()
  TvHomeScreen(
    albums = albums,
    artists = artists,
    playlists = playlists,
    tracksById = tracksById,
    recentTracks = recent,
    recentTrackIds = playHistory.sortedByDescending { it.playedAt }.map { it.trackId },
    playHistory = playHistory,
    recentTrackPlays = recentTrackPlays,
    artistPlayWindow = artistPlayWindow,
    client = client,
    host = host,
    token = token,
    firstFocus = firstFocus,
    onOpenAlbum = onOpenAlbum,
    onOpenArtist = onOpenArtist,
    onOpenPlaylist = onOpenPlaylist,
    onPlay = onPlay,
    onExpandShelf = onExpandShelf,
  )
}

@Composable
private fun TvHomeScreen(
  albums: List<CatalogAlbum>,
  artists: List<CatalogArtist>,
  playlists: List<CatalogPlaylist>,
  tracksById: Map<String, CatalogTrack>,
  recentTracks: List<CatalogTrack>,
  recentTrackIds: List<String> = emptyList(),
  playHistory: List<PlayEvent> = emptyList(),
  recentTrackPlays: Map<String, Int> = emptyMap(),
  artistPlayWindow: ArtistPlayWindow = ArtistPlayWindow.Month,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onOpenAlbum: (CatalogAlbum) -> Unit,
  onOpenArtist: (CatalogArtist) -> Unit,
  onOpenPlaylist: (CatalogPlaylist) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
  onExpandShelf: (TvDetail.RankedShelf) -> Unit = {},
) {
  val menuActions = LocalTvContextMenuActions.current
  val nowMs = remember(tracksById, playHistory, recentTrackPlays) { System.currentTimeMillis() }
  val recentByTrack = remember(tracksById, playHistory, host, artistPlayWindow, recentTrackPlays, nowMs) {
    recentTrackPlaysById(
      tracks = tracksById.values.toList(),
      playHistory = playHistory,
      host = host,
      window = artistPlayWindow,
      now = nowMs,
      hostTrackPlays = recentTrackPlays,
    )
  }
  fun playlistScore(playlist: CatalogPlaylist) =
    playlist.trackIds.sumOf { tracksById[it]?.playCount ?: 0 }
  val recentShelf = remember(recentTracks, recentTrackIds, tracksById) {
    val fromHistory = recentTrackIds.mapNotNull { tracksById[it] }
    val fromRecent = recentTracks.mapNotNull { tracksById[it.id] ?: it }
    val merged = (fromHistory + fromRecent).distinctBy { it.id }
    if (merged.isNotEmpty()) merged.take(12)
    else tracksById.values.sortedWith(compareByDescending<CatalogTrack> { it.playCount ?: 0 }.thenBy { catalogSortKey(it.title) }).take(12)
  }
  val rankedTracks = remember(tracksById, recentByTrack) {
    rankTvTracksByPlays(tracksById.values, recentByTrack, limit = null)
  }
  val topTracks = remember(rankedTracks) { rankedTracks.take(TV_HOME_SHELF_LIMIT) }
  val rankedArtists = remember(artists, recentByTrack) {
    rankTvArtistsByPlays(artists, recentByTrack, limit = null)
  }
  val topArtists = remember(rankedArtists) { rankedArtists.take(TV_HOME_SHELF_LIMIT) }
  val rankedAlbums = remember(albums, recentByTrack) {
    rankTvAlbumsByPlays(albums, recentByTrack, limit = null)
  }
  val topAlbums = remember(rankedAlbums) { rankedAlbums.take(TV_HOME_SHELF_LIMIT) }
  val topPlaylists = remember(playlists, tracksById) {
    playlists.sortedWith(compareByDescending<CatalogPlaylist> { playlistScore(it) }
      .thenBy { it.name }).take(12)
  }
  val allNewReleaseAlbums = remember(albums, nowMs) {
    val byKey = albums.associateBy { it.key.stableId }
    newReleaseHighlightAlbums(albums.flatMap { it.tracks }, nowMs, limit = Int.MAX_VALUE)
      .mapNotNull { group -> group.firstOrNull()?.let { byKey[albumKey(it).stableId] } }
      .distinctBy { it.key.stableId }
  }
  val newReleaseAlbums = remember(allNewReleaseAlbums) {
    allNewReleaseAlbums.take(com.leaktechnologies.eternal.ui.main.HOME_NEW_RELEASE_LIMIT)
  }
  val firstShelf = when {
    newReleaseAlbums.isNotEmpty() -> "newrelease"
    recentShelf.isNotEmpty() -> "recent"
    topTracks.isNotEmpty() -> "songs"
    topArtists.isNotEmpty() -> "artists"
    topAlbums.isNotEmpty() -> "albums"
    topPlaylists.isNotEmpty() -> "playlists"
    else -> ""
  }
  val hasArtistPlays = artists.any { (it.tracks.sumOf { track -> track.playCount ?: 0 }) > 0 }
  val hasAlbumPlays = albums.any { (it.tracks.sumOf { track -> track.playCount ?: 0 }) > 0 }
  val songShelfTitle = if (artistPlayWindow == ArtistPlayWindow.AllTime) "Most played songs" else "Popular songs"
  val artistShelfTitle = if (hasArtistPlays) {
    if (artistPlayWindow == ArtistPlayWindow.AllTime) "Most played artists" else "Popular artists"
  } else "Artists"
  val albumShelfTitle = if (hasAlbumPlays) {
    if (artistPlayWindow == ArtistPlayWindow.AllTime) "Most played albums" else "Popular albums"
  } else "Albums"
  val listState = rememberLazyListState()
  val scope = rememberCoroutineScope()
  var focusedShelf by remember { mutableStateOf<String?>(null) }
  val shelfOrder = remember(newReleaseAlbums.isNotEmpty(), recentShelf.isNotEmpty(), topTracks.isNotEmpty(), topArtists.isNotEmpty(), topAlbums.isNotEmpty(), topPlaylists.isNotEmpty()) {
    buildList {
      if (newReleaseAlbums.isNotEmpty()) add("newrelease")
      if (recentShelf.isNotEmpty()) add("recent")
      if (topTracks.isNotEmpty()) add("songs")
      if (topArtists.isNotEmpty()) add("artists")
      if (topAlbums.isNotEmpty()) add("albums")
      if (topPlaylists.isNotEmpty()) add("playlists")
    }
  }
  fun scrollToShelf(name: String) {
    if (focusedShelf == name) return
    focusedShelf = name
    scope.launch {
      listState.animateScrollToItem(shelfOrder.indexOf(name).coerceAtLeast(0))
    }
  }
  LazyColumn(
    state = listState,
    modifier = Modifier.fillMaxSize(),
    contentPadding = PaddingValues(vertical = 6.dp),
    verticalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    if (newReleaseAlbums.isNotEmpty()) item {
      TvShelf(
        title = "New releases",
        onMore = {
          onExpandShelf(
            TvDetail.RankedShelf(
              kind = TvRankedShelfKind.NewReleases,
              title = "New releases",
              albums = allNewReleaseAlbums,
            )
          )
        },
      ) {
        TvAlbumShelf(
          newReleaseAlbums,
          client, host, token,
          if (firstShelf == "newrelease") firstFocus else null,
          onOpen = onOpenAlbum,
          onContext = { album -> showTvAlbumMenu(menuActions, album) },
          onShelfFocus = { scrollToShelf("newrelease") },
        )
      }
    }
    if (recentShelf.isNotEmpty()) item {
      TvShelf("Recently played") {
        TvTrackShelf(recentShelf, client, host, token,
          if (firstShelf == "recent") firstFocus else null,
          onPlay = { track, queue -> onPlay(track, queue, false) },
          onContext = { track -> showTvTrackMenu(menuActions, track, recentShelf) },
          onShelfFocus = { scrollToShelf("recent") })
      }
    }
    if (topTracks.isNotEmpty()) item {
      TvShelf(
        title = songShelfTitle,
        onMore = {
          onExpandShelf(
            TvDetail.RankedShelf(
              kind = TvRankedShelfKind.PopularSongs,
              title = songShelfTitle,
              tracks = rankedTracks,
            )
          )
        },
      ) {
        TvTrackShelf(topTracks, client, host, token,
          if (firstShelf == "songs") firstFocus else null,
          onPlay = { track, queue -> onPlay(track, queue, false) },
          onContext = { track -> showTvTrackMenu(menuActions, track, topTracks) },
          onShelfFocus = { scrollToShelf("songs") })
      }
    }
    if (topArtists.isNotEmpty()) item {
      TvShelf(
        title = artistShelfTitle,
        onMore = {
          onExpandShelf(
            TvDetail.RankedShelf(
              kind = TvRankedShelfKind.PopularArtists,
              title = artistShelfTitle,
              artists = rankedArtists,
            )
          )
        },
      ) {
        TvArtistShelf(topArtists, client, host, token,
          if (firstShelf == "artists") firstFocus else null, onOpenArtist,
          onContext = { artist -> showTvArtistMenu(menuActions, artist) },
          onShelfFocus = { scrollToShelf("artists") })
      }
    }
    if (topAlbums.isNotEmpty()) item {
      TvShelf(
        title = albumShelfTitle,
        onMore = {
          onExpandShelf(
            TvDetail.RankedShelf(
              kind = TvRankedShelfKind.PopularAlbums,
              title = albumShelfTitle,
              albums = rankedAlbums,
            )
          )
        },
      ) {
        TvAlbumShelf(topAlbums, client, host, token,
          if (firstShelf == "albums") firstFocus else null, onOpenAlbum,
          onContext = { album -> showTvAlbumMenu(menuActions, album) },
          onShelfFocus = { scrollToShelf("albums") })
      }
    }
    if (topPlaylists.isNotEmpty()) item {
      TvShelf("Playlists") {
        TvPlaylistShelf(topPlaylists, client, host, token,
          if (firstShelf == "playlists") firstFocus else null, onOpenPlaylist,
          onContext = { playlist ->
            val tracks = playlist.trackIds.mapNotNull(tracksById::get)
            showTvPlaylistMenu(menuActions, playlist, tracks)
          },
          onShelfFocus = { scrollToShelf("playlists") })
      }
    }
    if (topArtists.isEmpty() && topAlbums.isEmpty() && topPlaylists.isEmpty()) item {
      Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Text("Your library is empty.", color = MaterialTheme.colorScheme.onSurfaceVariant)
      }
    }
  }
}

@Composable
private fun TvShelf(
  title: String,
  onMore: (() -> Unit)? = null,
  content: @Composable () -> Unit,
) {
  Column {
    Row(
      Modifier
        .fillMaxWidth()
        .padding(horizontal = 24.dp, vertical = 1.dp)
        .then(
          if (onMore != null) {
            Modifier.tvFocusRing(RoundedCornerShape(8.dp)).clickable(onClick = onMore)
          } else {
            Modifier
          },
        ),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Text(
        title,
        fontSize = 15.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.weight(1f),
      )
      if (onMore != null) {
        Text(
          "More",
          color = MaterialTheme.colorScheme.primary,
          fontSize = 13.sp,
          fontWeight = FontWeight.SemiBold,
          modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
        )
      }
    }
    content()
  }
}

@Composable
private fun TvTrackShelf(
  tracks: List<CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester?,
  onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit,
  onContext: (CatalogTrack) -> Unit = {},
  onShelfFocus: () -> Unit = {},
) {
  val contextMenuOpen = LocalTvContextMenuOpen.current
  LazyRow(
    contentPadding = PaddingValues(horizontal = 24.dp),
    horizontalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    items(tracks, key = { it.id }) { track ->
      var focused by remember { mutableStateOf(false) }
      Column(
        Modifier.width(160.dp)
          .border(if (focused) 2.dp else 0.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent, RoundedCornerShape(12.dp))
          .onFocusChanged {
            focused = it.isFocused
            if (it.isFocused) onShelfFocus()
          }
          .let { if (firstFocus != null && track == tracks.first()) it.focusRequester(firstFocus) else it }
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onPlay(track, tracks) },
            onLongClick = { onContext(track) },
          )
          .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        TvArtwork(client, host, token, track.id, 140.dp,
          RoundedCornerShape(10.dp), track.localUri)
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 6.dp)) {
          TvRolloverText(
            text = trackDisplayTitle(track, LocalAlternateTitleMode.current),
            active = focused,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
            modifier = Modifier.weight(1f, fill = false),
            fillWidth = false,
          )
          if (com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
            com.leaktechnologies.eternal.ui.main.ExplicitBadge(modifier = Modifier.padding(start = 4.dp), size = 12.dp)
          }
        }
        TvRolloverText(
          text = displayArtist(track),
          active = focused,
          fontSize = 12.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          textAlign = TextAlign.Center,
        )
      }
    }
  }
}

@Composable
private fun TvArtistShelf(
  artists: List<CatalogArtist>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester?,
  onOpen: (CatalogArtist) -> Unit,
  onContext: (CatalogArtist) -> Unit = {},
  onShelfFocus: () -> Unit = {},
) {
  val contextMenuOpen = LocalTvContextMenuOpen.current
  LazyRow(
    contentPadding = PaddingValues(horizontal = 24.dp),
    horizontalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    items(artists, key = { it.key }) { artist ->
      var focused by remember { mutableStateOf(false) }
      Column(
        Modifier.width(144.dp)
          .border(if (focused) 2.dp else 0.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent, RoundedCornerShape(12.dp))
          .onFocusChanged {
            focused = it.isFocused
            if (it.isFocused) onShelfFocus()
          }
          .let { if (firstFocus != null && artist == artists.first()) it.focusRequester(firstFocus) else it }
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onOpen(artist) },
            onLongClick = { onContext(artist) },
          )
          .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        ArtistPortraitSurface(client, host, token, artist.name,
          artist.tracks.first().id, artist.tracks.first().localUri,
          Modifier.size(116.dp), RoundedCornerShape(12.dp), cachedOnly = false)
        TvRolloverText(
          text = artist.name,
          active = focused,
          fontSize = 17.sp,
          fontWeight = FontWeight.SemiBold,
          textAlign = TextAlign.Center,
          modifier = Modifier.padding(top = 6.dp),
        )
        Text(songCount(artist.tracks.size), fontSize = 12.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant)
      }
    }
  }
}

@Composable
private fun TvAlbumShelf(
  albums: List<CatalogAlbum>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester?,
  onOpen: (CatalogAlbum) -> Unit,
  onContext: (CatalogAlbum) -> Unit = {},
  onShelfFocus: () -> Unit = {},
) {
  val contextMenuOpen = LocalTvContextMenuOpen.current
  LazyRow(
    contentPadding = PaddingValues(horizontal = 24.dp),
    horizontalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    items(albums, key = { it.key.stableId }) { album ->
      var focused by remember { mutableStateOf(false) }
      Column(
        Modifier.width(160.dp)
          .border(if (focused) 2.dp else 0.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent, RoundedCornerShape(12.dp))
          .onFocusChanged {
            focused = it.isFocused
            if (it.isFocused) onShelfFocus()
          }
          .let { if (firstFocus != null && album == albums.first()) it.focusRequester(firstFocus) else it }
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onOpen(album) },
            onLongClick = { onContext(album) },
          )
          .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        TvArtwork(client, host, token, album.tracks.first().id, 140.dp,
          RoundedCornerShape(10.dp), album.tracks.first().localUri)
        TvRolloverText(
          text = album.title,
          active = focused,
          fontSize = 17.sp,
          fontWeight = FontWeight.SemiBold,
          textAlign = TextAlign.Center,
          modifier = Modifier.padding(top = 6.dp),
        )
        TvRolloverText(
          text = album.artist,
          active = focused,
          fontSize = 12.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          textAlign = TextAlign.Center,
        )
      }
    }
  }
}

@Composable
private fun TvPlaylistShelf(
  playlists: List<CatalogPlaylist>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester?,
  onOpen: (CatalogPlaylist) -> Unit,
  onContext: (CatalogPlaylist) -> Unit = {},
  onShelfFocus: () -> Unit = {},
) {
  val contextMenuOpen = LocalTvContextMenuOpen.current
  LazyRow(
    contentPadding = PaddingValues(horizontal = 24.dp),
    horizontalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    items(playlists, key = { it.id }) { playlist ->
      var focused by remember { mutableStateOf(false) }
      Column(
        Modifier.width(160.dp)
          .border(if (focused) 2.dp else 0.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent, RoundedCornerShape(12.dp))
          .onFocusChanged {
            focused = it.isFocused
            if (it.isFocused) onShelfFocus()
          }
          .let { if (firstFocus != null && playlist == playlists.first()) it.focusRequester(firstFocus) else it }
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onOpen(playlist) },
            onLongClick = { onContext(playlist) },
          )
          .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        TvPlaylistArtwork(client, host, token, playlist, 140.dp, RoundedCornerShape(10.dp))
        TvRolloverText(
          text = playlist.name,
          active = focused,
          fontSize = 17.sp,
          fontWeight = FontWeight.SemiBold,
          textAlign = TextAlign.Center,
          modifier = Modifier.padding(top = 6.dp),
        )
        Text(songCount(playlist.trackIds.size), fontSize = 12.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant)
      }
    }
  }
}

@Composable
private fun TvPlaylistList(
  playlists: List<CatalogPlaylist>,
  tracksById: Map<String, CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onOpen: (CatalogPlaylist) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
) {
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  if (playlists.isEmpty()) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
      Text("No playlists in this library.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    return
  }
  val listState = rememberLazyListState()
  val focusIndex = listState.firstVisibleItemIndex
  LazyColumn(
    state = listState,
    contentPadding = PaddingValues(horizontal = 28.dp, vertical = 8.dp),
    verticalArrangement = Arrangement.spacedBy(2.dp),
  ) {
    itemsIndexed(playlists, key = { _, playlist -> playlist.id }) { index, playlist ->
      var focused by remember { mutableStateOf(false) }
      Row(
        Modifier.fillMaxWidth()
          .let { if (index == focusIndex) it.focusRequester(firstFocus) else it }
          .onFocusChanged { focused = it.isFocused }
          .background(
            if (focused) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
            RoundedCornerShape(8.dp),
          )
          .border(
            if (focused) 2.dp else 0.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
            RoundedCornerShape(8.dp),
          )
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onOpen(playlist) },
            onLongClick = {
              val tracks = playlist.trackIds.mapNotNull(tracksById::get)
              showTvPlaylistMenu(menuActions, playlist, tracks)
            },
          )
          .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        TvPlaylistArtwork(client, host, token, playlist, 84.dp, RoundedCornerShape(8.dp))
        Column(Modifier.weight(1f).padding(start = 18.dp)) {
          TvRolloverText(
            text = playlist.name,
            active = focused,
            fontSize = 20.sp,
            fontWeight = FontWeight.SemiBold,
          )
          Text(
            songCount(playlist.trackIds.size) + " \u00b7 " +
              (if (playlist.pinned) "Pinned \u00b7 " else "") +
              if (playlist.smart) "Smart playlist" else "Playlist",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 2.dp),
          )
        }
      }
    }
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun Modifier.tvContextClickable(
  onClick: () -> Unit,
  onLongClick: () -> Unit,
): Modifier = combinedClickable(
  onClick = onClick,
  onLongClick = onLongClick,
)

@Composable
private fun TvRankedShelfDetail(
  detail: TvDetail.RankedShelf,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onBack: () -> Unit,
  onOpenAlbum: (CatalogAlbum) -> Unit,
  onOpenArtist: (CatalogArtist) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
  onHideArtist: (CatalogArtist) -> Unit,
) {
  Column(Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 10.dp)) {
    Row(verticalAlignment = Alignment.CenterVertically) {
      IconButton(onClick = onBack, modifier = Modifier.tvFocusRing(CircleShape)) {
        Icon(Icons.Filled.ArrowBack, contentDescription = "Back to Home")
      }
      Text(
        detail.title,
        fontSize = 22.sp,
        fontWeight = FontWeight.Bold,
        modifier = Modifier.padding(start = 8.dp),
      )
    }
    Box(Modifier.weight(1f)) {
      when (detail.kind) {
        TvRankedShelfKind.PopularSongs -> TvRankedTrackGrid(
          tracks = detail.tracks,
          client = client,
          host = host,
          token = token,
          firstFocus = firstFocus,
          onPlay = { track, queue -> onPlay(track, queue, false) },
        )
        TvRankedShelfKind.PopularArtists -> TvArtistGrid(
          artists = detail.artists,
          client = client,
          host = host,
          token = token,
          firstFocus = firstFocus,
          onOpen = onOpenArtist,
          onPlay = onPlay,
          onHide = onHideArtist,
        )
        TvRankedShelfKind.PopularAlbums -> TvAlbumGrid(
          albums = detail.albums,
          client = client,
          host = host,
          token = token,
          firstFocus = firstFocus,
          onOpen = onOpenAlbum,
          onPlay = onPlay,
        )
        TvRankedShelfKind.NewReleases -> TvAlbumGrid(
          albums = detail.albums,
          client = client,
          host = host,
          token = token,
          firstFocus = firstFocus,
          onOpen = onOpenAlbum,
          onPlay = onPlay,
        )
      }
    }
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TvRankedTrackGrid(
  tracks: List<CatalogTrack>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onPlay: (CatalogTrack, List<CatalogTrack>) -> Unit,
) {
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  if (tracks.isEmpty()) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
      Text("No played tracks in this library.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    return
  }
  val gridState = rememberLazyGridState()
  val focusIndex = gridState.firstVisibleItemIndex
  LazyVerticalGrid(
    state = gridState,
    columns = GridCells.Fixed(4),
    contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp),
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    verticalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    itemsIndexed(tracks, key = { _, track -> track.id }) { index, track ->
      var focused by remember { mutableStateOf(false) }
      Column(
        Modifier.fillMaxWidth()
          .border(
            if (focused) 3.dp else 1.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
            RoundedCornerShape(12.dp),
          )
          .onFocusChanged { focused = it.isFocused }
          .let { if (index == focusIndex) it.focusRequester(firstFocus) else it }
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onPlay(track, tracks) },
            onLongClick = { showTvTrackMenu(menuActions, track, tracks) },
          )
          .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        TvArtwork(
          client,
          host,
          token,
          track.id,
          168.dp,
          RoundedCornerShape(10.dp),
          track.localUri,
        )
        Row(
          verticalAlignment = Alignment.CenterVertically,
          modifier = Modifier.padding(top = 6.dp),
        ) {
          TvRolloverText(
            text = trackDisplayTitle(track, LocalAlternateTitleMode.current),
            active = focused,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
            modifier = Modifier.weight(1f, fill = false),
            fillWidth = false,
          )
          if (com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
            com.leaktechnologies.eternal.ui.main.ExplicitBadge(
              modifier = Modifier.padding(start = 4.dp),
              size = 12.dp,
            )
          }
        }
        TvRolloverText(
          text = displayArtist(track),
          active = focused,
          fontSize = 13.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          textAlign = TextAlign.Center,
        )
      }
    }
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TvAlbumGrid(
  albums: List<CatalogAlbum>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onOpen: (CatalogAlbum) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
) {
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  if (albums.isEmpty()) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
      Text("No albums in this library.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    return
  }
  val gridState = rememberLazyGridState()
  val focusIndex = gridState.firstVisibleItemIndex
  LazyVerticalGrid(
    state = gridState,
    columns = GridCells.Fixed(4),
    contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp),
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    verticalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    itemsIndexed(albums, key = { _, album -> album.key.stableId }) { index, album ->
      var focused by remember { mutableStateOf(false) }
      Column(
        Modifier.fillMaxWidth()
          .border(
            if (focused) 3.dp else 1.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
            RoundedCornerShape(12.dp),
          )
          .onFocusChanged { focused = it.isFocused }
          .let { if (index == focusIndex) it.focusRequester(firstFocus) else it }
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onOpen(album) },
            onLongClick = { showTvAlbumMenu(menuActions, album) },
          )
          .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        TvArtwork(client, host, token, album.tracks.first().id, 224.dp,
          RoundedCornerShape(10.dp), album.tracks.first().localUri)
        TvRolloverText(
          text = album.title,
          active = focused,
          fontSize = 18.sp,
          lineHeight = 20.sp,
          fontWeight = FontWeight.SemiBold,
          textAlign = TextAlign.Center,
          modifier = Modifier.padding(top = 8.dp),
        )
        TvRolloverText(
          text = album.artist,
          active = focused,
          fontSize = 15.sp,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          textAlign = TextAlign.Center,
        )
      }
    }
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TvArtistGrid(
  artists: List<CatalogArtist>,
  client: SyncClient,
  host: String,
  token: String,
  firstFocus: FocusRequester,
  onOpen: (CatalogArtist) -> Unit,
  onPlay: (CatalogTrack, List<CatalogTrack>, Boolean) -> Unit,
  onHide: (CatalogArtist) -> Unit,
) {
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  if (artists.isEmpty()) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
      Text("No artists in this library.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    return
  }
  val gridState = rememberLazyGridState()
  val focusIndex = gridState.firstVisibleItemIndex
  LazyVerticalGrid(
    state = gridState,
    // Four columns let the names wrap to two readable lines while the cards
    // still fill the rail and leave room for a second row.
    columns = GridCells.Fixed(4),
    contentPadding = PaddingValues(horizontal = 24.dp, vertical = 10.dp),
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    verticalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    itemsIndexed(artists, key = { _, artist -> artist.key }) { index, artist ->
      var focused by remember { mutableStateOf(false) }
      Column(
        Modifier.fillMaxWidth()
          .border(
            if (focused) 3.dp else 1.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
            RoundedCornerShape(12.dp),
          )
          .onFocusChanged { focused = it.isFocused }
          .let { if (index == focusIndex) it.focusRequester(firstFocus) else it }
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onOpen(artist) },
            onLongClick = { showTvArtistMenu(menuActions, artist) },
          )
          .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
      ) {
        ArtistPortraitSurface(client, host, token, artist.name,
          artist.tracks.first().id, artist.tracks.first().localUri,
          Modifier.fillMaxWidth(), RoundedCornerShape(12.dp), cachedOnly = false)
        TvRolloverText(
          text = artist.name,
          active = focused,
          fontSize = 20.sp,
          lineHeight = 22.sp,
          fontWeight = FontWeight.SemiBold,
          textAlign = TextAlign.Center,
          modifier = Modifier.padding(top = 6.dp),
        )
      }
    }
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TvSongList(
  songs: List<CatalogTrack>,
  firstFocus: FocusRequester,
  onPlay: (CatalogTrack) -> Unit,
) {
  val menuActions = LocalTvContextMenuActions.current
  val contextMenuOpen = LocalTvContextMenuOpen.current
  if (songs.isEmpty()) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
      Text("No songs in this library.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    return
  }
  val listState = rememberLazyListState()
  val focusIndex = listState.firstVisibleItemIndex
  LazyColumn(
    state = listState,
    contentPadding = PaddingValues(horizontal = 36.dp, vertical = 20.dp),
    verticalArrangement = Arrangement.spacedBy(4.dp),
  ) {
    itemsIndexed(songs, key = { _, track -> track.id }) { index, track ->
      var focused by remember { mutableStateOf(false) }
      Row(
        Modifier.fillMaxWidth()
          .let { if (index == focusIndex) it.focusRequester(firstFocus) else it }
          .onFocusChanged { focused = it.isFocused }
          .background(
            if (focused) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
            RoundedCornerShape(8.dp),
          )
          .border(
            if (focused) 2.dp else 0.dp,
            if (focused) MaterialTheme.colorScheme.primary else Color.Transparent,
            RoundedCornerShape(8.dp),
          )
          .tvContextClickable(
            onClick = { if (!contextMenuOpen.value) onPlay(track) },
            onLongClick = { showTvTrackMenu(menuActions, track, songs) },
          )
          .padding(horizontal = 18.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Column(Modifier.weight(1f)) {
          Row(verticalAlignment = Alignment.CenterVertically) {
            TvRolloverText(
              text = trackDisplayTitle(track, LocalAlternateTitleMode.current),
              active = focused,
              fontSize = 20.sp,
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
            text = listOf(displayArtist(track), track.album)
              .filter { it.isNotBlank() }.joinToString(" \u00b7 "),
            active = focused,
            fontSize = 15.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
        }
        track.durationMs?.takeIf { it > 0 }?.let {
          Text("${it / 60000}:${((it / 1000) % 60).toString().padStart(2, '0')}",
            fontSize = 15.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
      }
    }
  }
}

/**
 * One player host with a collapsed and an expanded state. The collapsed bar is
 * not a separate surface with its own visibility: both states read the same
 * selected/pending track and playlist state, so opening the player is one
 * transition rather than a mini-player disappearing behind another screen.
 */
@Composable
private fun TvPlayerHost(
  expanded: Boolean,
  state: ClientUiState.Connected,
  client: SyncClient,
  controller: MediaController?,
  playbackState: State<PlaybackUi>,
  pendingTrack: CatalogTrack?,
  firstFocus: FocusRequester,
  showAlbumYear: Boolean,
  colourCodedLyrics: Boolean,
  onOpen: () -> Unit,
  onClose: () -> Unit,
  mixEnabled: Boolean,
  onToggleMix: () -> Unit,
  onOpenArtist: (String) -> Unit,
  onOpenAlbum: (CatalogTrack) -> Unit,
  onRatingApplied: (String, Int?) -> Unit,
) {
  Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
    // The dock is the persistent collapsed state. It remains behind the
    // expanded surface, so closing the player never inserts a new bar or
    // switches artwork requests.
    if (!expanded) {
      TvNowPlaying(
        state = state,
        client = client,
        controller = controller,
        playbackState = playbackState,
        pendingTrack = pendingTrack,
        onOpen = onOpen,
        // Keep the collapsed dock in the content column, leaving the rail and
        // its Settings row uncovered while the player is active.
        modifier = Modifier.padding(start = TvRailWidth).fillMaxWidth(),
      )
    }
    AnimatedVisibility(
      visible = expanded,
      enter = slideInVertically(animationSpec = tween(320)) { it } + fadeIn(tween(180)),
      exit = slideOutVertically(animationSpec = tween(260)) { it } + fadeOut(tween(140)),
    ) {
      TvFullPlayer(
        state = state,
        client = client,
        controller = controller,
        playbackState = playbackState,
        pendingTrack = pendingTrack,
        firstFocus = firstFocus,
        showAlbumYear = showAlbumYear,
        colourCodedLyrics = colourCodedLyrics,
        onOpenArtist = onOpenArtist,
        onOpenAlbum = onOpenAlbum,
        onRatingApplied = onRatingApplied,
        mixEnabled = mixEnabled,
        onToggleMix = onToggleMix,
        onClose = onClose,
      )
    }
  }
}

@Composable
private fun TvNowPlayingClock(
  playbackState: State<PlaybackUi>,
  pendingTrack: CatalogTrack?,
  durationMs: Long,
) {
  val positionMs by remember(playbackState, pendingTrack) {
    derivedStateOf { if (pendingTrack != null) 0L else playbackState.value.positionMs }
  }
  Text(
    if (durationMs > 0) "${formatTvTime(positionMs)} / ${formatTvTime(durationMs)}" else "",
    fontSize = 14.sp,
    color = MaterialTheme.colorScheme.onSurfaceVariant,
    modifier = Modifier.padding(end = 12.dp),
  )
}

@Composable
private fun TvNowPlayingProgress(
  playbackState: State<PlaybackUi>,
  pendingTrack: CatalogTrack?,
  durationMs: Long,
  accent: Color,
) {
  val positionMs by remember(playbackState, pendingTrack) {
    derivedStateOf { if (pendingTrack != null) 0L else playbackState.value.positionMs }
  }
  val fraction =
    if (durationMs > 0) {
      (positionMs.toFloat() / durationMs).coerceIn(0f, 1f)
    } else 0f
  Box(
    Modifier.fillMaxWidth().height(2.dp)
      .background(MaterialTheme.colorScheme.outline.copy(alpha = 0.25f)),
  ) {
    Box(
      Modifier.fillMaxWidth(fraction).fillMaxHeight()
        .background(accent),
    )
  }
}

@Composable
private fun TvNowPlaying(
  state: ClientUiState.Connected,
  client: SyncClient,
  controller: MediaController?,
  playbackState: State<PlaybackUi>,
  pendingTrack: CatalogTrack? = null,
  onOpen: () -> Unit,
  modifier: Modifier = Modifier,
  lavaActive: Boolean = true,
) {
  // Position ticks must not recompose the whole dock over the library.
  val playback by remember(playbackState) {
    derivedStateOf { playbackState.value.copy(positionMs = 0L) }
  }
  val track = pendingTrack ?: state.catalog.tracks.firstOrNull { it.id == playback.mediaId }
  if (track == null) return
  val metadata = controller?.currentMediaItem?.mediaMetadata
  val preparing = pendingTrack != null
  val durationMs = if (preparing) track.durationMs ?: 0 else playback.durationMs
  val albumArtworkTrackId = track?.let { albumArtworkFallbackId(it, state.catalog.tracks) }
  val art = rememberArtwork(
    client, state.host, state.token, track?.id.orEmpty(), 256, track?.localUri,
    albumArtworkTrackId,
  )
  val paletteKey = track?.let { albumKey(it).stableId }
  val palette = rememberArtworkPalette(art, paletteKey)
  val background = MaterialTheme.colorScheme.background
  val themePrimary = MaterialTheme.colorScheme.primary
  val vibrant = remember(palette, background) { playerBackdrop(palette?.vibrant, background) }
  val muted = remember(palette, background) { playerBackdrop(palette?.muted, background) }
  val accent = remember(palette, background, themePrimary) {
    readableAccent(
      palette?.muted?.blend(Color.White, 0.55f) ?: themePrimary,
      background,
    )
  }
  val lavaColors = remember(palette, vibrant, muted, accent) {
    // Keep the field to sleeve colours. The window background and a white
    // highlight would take a disproportionate share of the four centres and
    // wash the bar out on bright artwork.
    palette?.colors.orEmpty().take(8).ifEmpty { listOf(vibrant, muted, accent) }
  }
  val miniSurface = remember(palette, background) { playerSurface(palette?.muted, background) }
  val miniInk = remember(miniSurface) { playerInk(miniSurface) }
  val miniSecondary = remember(miniSurface) {
    readableAccent(miniSurface.blend(Color.White, 0.88f), miniSurface, minimum = 6f)
  }
  val miniScrimTone = remember(miniSurface, background) { miniSurface.blend(background, 0.35f) }
  val miniScrim = remember(palette) {
    (artworkContrastAlpha(palette) + 0.08f).coerceAtMost(0.58f)
  }
  // Leave the shared lava field visible through the dock so the mini-player
  // shows the same animated track-coloured background as the library.
  val miniGradient = remember(miniScrimTone, accent, muted) {
    listOf(
      miniScrimTone.copy(alpha = 0.42f),
      miniScrimTone.blend(accent, 0.22f).copy(alpha = 0.30f),
      miniScrimTone.blend(muted, 0.16f).copy(alpha = 0.36f),
    )
  }
  val miniScrimAlpha = remember(miniScrim) {
    (miniScrim * 0.45f).coerceIn(0.10f, 0.26f)
  }
  Surface(
    color = Color.Transparent,
    modifier = Modifier.fillMaxWidth().height(88.dp).then(modifier),
  ) {
    Box(Modifier.fillMaxSize()) {
      if (art != null) {
        Image(
          bitmap = art,
          contentDescription = null,
          contentScale = androidx.compose.ui.layout.ContentScale.Crop,
          modifier = Modifier.matchParentSize().alpha(0.16f),
        )
      }
      Box(
        Modifier.matchParentSize().background(
          Brush.horizontalGradient(miniGradient),
        ),
      )
      Box(
        Modifier.matchParentSize().background(miniScrimTone.copy(alpha = miniScrimAlpha)),
      )
      Column(Modifier.fillMaxSize()) {
      TvNowPlayingProgress(playbackState, pendingTrack, durationMs, accent)
      Row(
        Modifier.fillMaxWidth().weight(1f).padding(horizontal = 24.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Row(
          Modifier.weight(1f).fillMaxHeight().clickable { onOpen() },
          verticalAlignment = Alignment.CenterVertically,
        ) {
          if (track != null) {
            TrackArtwork(
              client = client,
              host = state.host,
              token = state.token,
              trackId = track.id,
              size = 60.dp,
              localUri = track.localUri,
            )
          } else {
            Box(
              Modifier.size(60.dp).background(
                MaterialTheme.colorScheme.surface, RoundedCornerShape(8.dp),
              ),
              contentAlignment = Alignment.Center,
            ) {
              Icon(Icons.Filled.MusicNote, contentDescription = null)
            }
          }
          Column(Modifier.padding(start = 14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
              TvRolloverText(
                text = track?.title ?: metadata?.title?.toString().orEmpty().ifBlank { "Now playing" },
                active = true,
                fontSize = 18.sp,
                fontWeight = FontWeight.SemiBold,
                color = Color.White,
                modifier = Modifier.weight(1f, fill = false),
                fillWidth = false,
              )
              if (track != null && com.leaktechnologies.eternal.ui.main.isExplicit(track)) {
                com.leaktechnologies.eternal.ui.main.ExplicitBadge(
                  modifier = Modifier.padding(start = 6.dp),
                  size = 14.dp,
                  tint = Color.White.copy(alpha = 0.82f),
                )
              }
            }
            val artist = track?.let(::displayArtist)
              ?: metadata?.artist?.toString().orEmpty()
            if (artist.isNotBlank()) {
              TvRolloverText(
                text = artist,
                active = true,
                fontSize = 13.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
              )
            }
          }
        }
        TvNowPlayingClock(playbackState, pendingTrack, durationMs)
        IconButton(
          onClick = { controller?.let { it.shuffleModeEnabled = !playback.shuffle } },
          enabled = controller != null,
          modifier = Modifier.size(44.dp),
        ) {
          Box(Modifier.size(34.dp), contentAlignment = Alignment.Center) {
            Icon(
              painterResource(R.drawable.eternal_shuffle),
              contentDescription = if (playback.shuffle) "Shuffle on" else "Shuffle off",
              tint = if (playback.shuffle) accent
              else MaterialTheme.colorScheme.onSurfaceVariant,
              modifier = Modifier.size(22.dp),
            )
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
          enabled = controller != null,
          modifier = Modifier.size(44.dp),
        ) {
          Icon(Icons.Filled.SkipPrevious, contentDescription = "Previous",
            modifier = Modifier.size(24.dp))
        }
        FilledIconButton(
          onClick = {
            if (playback.isPlaying) controller?.pause()
            else controller?.play()
          },
          enabled = controller != null && !preparing,
          shape = RoundedCornerShape(22.dp),
          modifier = Modifier.padding(horizontal = 6.dp).width(72.dp).height(44.dp),
          colors = IconButtonDefaults.filledIconButtonColors(
            containerColor = accent,
            contentColor = controlInk(accent),
          ),
        ) {
          if (preparing) {
            CircularProgressIndicator(
              modifier = Modifier.size(22.dp),
              strokeWidth = 2.dp,
              color = controlInk(accent),
            )
          } else {
            Icon(
              if (playback.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
              contentDescription = if (playback.isPlaying) "Pause" else "Play",
              modifier = Modifier.size(24.dp),
            )
          }
        }
        IconButton(
          onClick = { controller?.seekToNextMediaItem() },
          enabled = controller != null && playback.hasNext,
          modifier = Modifier.size(44.dp),
        ) {
          Icon(Icons.Filled.SkipNext, contentDescription = "Next",
            modifier = Modifier.size(24.dp))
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
          modifier = Modifier.size(44.dp),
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
                MaterialTheme.colorScheme.onSurfaceVariant
              else accent,
              modifier = Modifier.size(22.dp),
            )
            if (playback.repeatMode == Player.REPEAT_MODE_ONE) {
              Text("1", fontSize = 8.sp, color = MaterialTheme.colorScheme.primary)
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

private fun formatTvTime(ms: Long): String {
  val total = (ms / 1000).coerceAtLeast(0)
  return "${total / 60}:${(total % 60).toString().padStart(2, '0')}"
}
