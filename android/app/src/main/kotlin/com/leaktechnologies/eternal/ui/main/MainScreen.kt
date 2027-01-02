package com.leaktechnologies.eternal.ui.main

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import android.media.AudioManager
import android.media.MediaMetadataRetriever
import android.os.Bundle
import android.provider.Settings
import androidx.activity.compose.BackHandler

import android.graphics.BitmapFactory
import android.graphics.Color as AndroidColor
import android.graphics.drawable.ColorDrawable
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.util.Log
import android.util.LruCache
import android.net.Uri
import android.os.Build
import java.io.File
import java.security.MessageDigest
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.layout.onSizeChanged
import android.content.res.Configuration
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.alpha
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.Bluetooth
import androidx.compose.material.icons.filled.Cast
import androidx.compose.material.icons.filled.Category
import androidx.compose.material.icons.filled.Smartphone
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.OfflinePin
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlaylistAdd
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.StarBorder
import androidx.compose.material3.FilterChip
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.IconButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import com.leaktechnologies.eternal.R
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.core.content.ContextCompat
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaController
import androidx.media3.session.SessionResult
import androidx.media3.session.SessionToken
import androidx.palette.graphics.Palette
import com.leaktechnologies.eternal.BuildConfig
import com.leaktechnologies.eternal.LavaLabActivity
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.Discovery
import com.leaktechnologies.eternal.data.AlternateTitleMode
import com.leaktechnologies.eternal.data.DisplaySettings
import com.leaktechnologies.eternal.data.PlaylistQuickAddStore
import com.leaktechnologies.eternal.data.RecentCollection
import com.leaktechnologies.eternal.data.LyricsDocument
import com.leaktechnologies.eternal.data.LyricsLine
import com.leaktechnologies.eternal.data.LyricsReply
import com.leaktechnologies.eternal.data.OfflineLibraryStore
import com.leaktechnologies.eternal.data.PlayEvent
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.data.SyncTls
import com.leaktechnologies.eternal.data.TrackCredit
import com.leaktechnologies.eternal.data.TrackCreditsReply
import com.leaktechnologies.eternal.data.activePerformerIds
import com.leaktechnologies.eternal.data.expandPerformerIds
import com.leaktechnologies.eternal.data.preferredSecureRoute
import com.leaktechnologies.eternal.data.vpnTransportActive
import com.leaktechnologies.eternal.ui.theme.PerformerColor
import com.leaktechnologies.eternal.data.routeKind
import com.leaktechnologies.eternal.data.routeKindLabel
import com.leaktechnologies.eternal.playback.MediaSessionControl
import com.leaktechnologies.eternal.playback.PLAYBACK_QUEUE_ORDER_KEY
import com.leaktechnologies.eternal.playback.previousOrRestart
import com.leaktechnologies.eternal.playback.PlaybackService
import com.leaktechnologies.eternal.playback.PlaybackUi
import com.leaktechnologies.eternal.playback.ReportPlayback
import com.leaktechnologies.eternal.playback.rememberPlaybackUi
import com.leaktechnologies.eternal.playback.upcomingQueueOrder
import com.leaktechnologies.eternal.ui.theme.EternalWordmarkFamily
import com.leaktechnologies.eternal.ui.theme.EternalMark
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice
import com.leaktechnologies.eternal.ui.theme.ThemePickerDialog
import com.leaktechnologies.eternal.ui.theme.EternalTheme

internal enum class StreamQuality(val label: String, val query: String) {
  Original("Original", "original"),
  Mobile("Mobile", "mobile"),
}

/** A deliberate start, not a mistaken tap, before a play enters local history. */

internal enum class RootMode(val label: String, val icon: ImageVector) {
  Home("Home", Icons.Filled.Home),
  Search("Search", Icons.Filled.Search),
  Songs("Songs", Icons.Filled.MusicNote),
  Albums("Albums", Icons.Filled.Album),
  Artists("Artists", Icons.Filled.Person),
  Genres("Genres", Icons.Filled.Category),
  Playlists("Playlists", Icons.Filled.QueueMusic),
}

private data class EternalBottomDestination(
  val label: String,
  val icon: ImageVector,
  val selected: Boolean,
  val onClick: () -> Unit,
)

@Composable
private fun EternalBottomBar(destinations: List<EternalBottomDestination>) {
  val haptic = LocalHapticFeedback.current
  Surface(color = MaterialTheme.colorScheme.surface, tonalElevation = 0.dp) {
    Column(Modifier.fillMaxWidth().navigationBarsPadding()) {
      HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f))
      Row(Modifier.fillMaxWidth()) {
        destinations.forEach { destination ->
          Column(
            Modifier
              .weight(1f)
              .heightIn(min = 60.dp)
              .selectable(
                selected = destination.selected,
                role = Role.Tab,
                onClick = {
                  if (!destination.selected) {
                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                  }
                  destination.onClick()
                },
              )
              .padding(top = 4.dp, bottom = 5.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
          ) {
            Box(
              Modifier
                .width(20.dp)
                .height(2.dp)
                .background(
                  if (destination.selected) MaterialTheme.colorScheme.primary
                  else Color.Transparent,
                  RoundedCornerShape(1.dp),
                ),
            )
            Spacer(Modifier.height(3.dp))
            Icon(
              imageVector = destination.icon,
              contentDescription = null,
              modifier = Modifier.size(23.dp),
              tint = if (destination.selected) MaterialTheme.colorScheme.primary
              else MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.height(2.dp))
            Text(
              text = destination.label,
              fontSize = 12.sp,
              fontWeight = if (destination.selected) FontWeight.SemiBold else FontWeight.Normal,
              color = if (destination.selected) MaterialTheme.colorScheme.primary
              else MaterialTheme.colorScheme.onSurfaceVariant,
            )
          }
        }
      }
    }
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MainScreen(
  initialHost: String = "",
  initialCode: String = "",
  fontChoice: FontChoice = FontChoice.Default,
  themeChoice: ThemeChoice = ThemeChoice.EternalDark,
  openPlayerRequest: Int = 0,
  onFontChoiceChange: (FontChoice) -> Unit = {},
  onThemeChoiceChange: (ThemeChoice) -> Unit = {},
  modifier: Modifier = Modifier,
  viewModel: MainScreenViewModel = viewModel(),
) {
  val state by viewModel.state.collectAsStateWithLifecycle()
  val recent by viewModel.recent.collectAsStateWithLifecycle()
  val recentPlayTimes by viewModel.recentPlayTimes.collectAsStateWithLifecycle()
  val recentCollections by viewModel.recentCollections.collectAsStateWithLifecycle()
  val playHistory by viewModel.playHistory.collectAsStateWithLifecycle()
  val recentTrackPlays by viewModel.recentTrackPlays.collectAsStateWithLifecycle()
  val artistPlayWindow by viewModel.artistPlayWindow.collectAsStateWithLifecycle()
  val savedRoutes by viewModel.routes.collectAsStateWithLifecycle()
  val offlineNotice by viewModel.offlineNotice.collectAsStateWithLifecycle()
  val mixContinue by viewModel.mixContinue.collectAsStateWithLifecycle()
  val downloadStatus by viewModel.downloadStatus.collectAsStateWithLifecycle()
  val autoDownloadPlaylists by viewModel.autoDownloadPlaylists.collectAsStateWithLifecycle()
  val previouslyDownloaded by viewModel.previouslyDownloaded.collectAsStateWithLifecycle()
  val offlinePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) {
    viewModel.importOfflineFiles(it)
  }
  val context = LocalContext.current
  val displaySettings = remember(context) { DisplaySettings(context) }
  var showAlbumYear by remember { mutableStateOf(displaySettings.showAlbumYear) }
  var featureCreditStyle by remember { mutableStateOf(displaySettings.featureCreditStyle) }
  LaunchedEffect(featureCreditStyle) {
    CreditDisplayPreferences.applyPreference(featureCreditStyle)
  }
  var ignoreLeadingArtistArticles by remember {
    mutableStateOf(displaySettings.ignoreLeadingArtistArticles)
  }
  var colourCodedLyrics by remember { mutableStateOf(displaySettings.colourCodedLyrics) }
  var alternateTitleMode by remember { mutableStateOf(displaySettings.alternateTitleMode) }
  var mediaController by remember { mutableStateOf<MediaController?>(null) }
  var controllerAttempt by remember { mutableIntStateOf(0) }
  var controllerFailure by remember { mutableStateOf<String?>(null) }
  DisposableEffect(context, controllerAttempt) {
    val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
    val future = MediaController.Builder(context, token).buildAsync()
    controllerFailure = null
    future.addListener(
      {
        runCatching { future.get() }
          .onSuccess { mediaController = it }
          .onFailure {
            controllerFailure = it.message ?: "The player service did not start."
          }
      },
      ContextCompat.getMainExecutor(context),
    )
    onDispose {
      mediaController?.release()
      mediaController = null
      MediaController.releaseFuture(future)
    }
  }
  LaunchedEffect(controllerFailure, controllerAttempt) {
    if (controllerFailure != null && controllerAttempt < 4) {
      delay(1_500)
      controllerAttempt += 1
    }
  }
  LifecycleResumeEffect(viewModel) {
    viewModel.startMonitoring()
    onPauseOrDispose { viewModel.stopMonitoring() }
  }
  val update by viewModel.update.collectAsStateWithLifecycle()
  val displayName by viewModel.displayName.collectAsStateWithLifecycle()
  val hiddenArtists by viewModel.hiddenArtists.collectAsStateWithLifecycle()
  var host by rememberSaveable { mutableStateOf(initialHost.ifBlank { viewModel.savedHost }) }
  var code by rememberSaveable { mutableStateOf(initialCode) }
  var autoAttempted by rememberSaveable { mutableStateOf(false) }
  var pairingOverride by rememberSaveable { mutableStateOf(false) }
  var confirmForget by remember { mutableStateOf(false) }
  var showFontDialog by remember { mutableStateOf(false) }
  var showDownloadsDialog by remember { mutableStateOf(false) }
  val downloadedTracks = when (val current = state) {
    is ClientUiState.Connected -> current.catalog.tracks.filter { it.localUri != null }
    else -> emptyList()
  }
  val previouslyDownloadedTracks = when (val current = state) {
    is ClientUiState.Connected -> current.catalog.tracks.filter {
      it.localUri == null && it.id in previouslyDownloaded
    }
    else -> emptyList()
  }
  var showFontMenu by remember { mutableStateOf(false) }
  var showAlternateTitleMenu by remember { mutableStateOf(false) }
  var showThemePicker by remember { mutableStateOf(false) }
  var showConnectionStatus by remember { mutableStateOf(false) }
  var showHiddenArtistsDialog by remember { mutableStateOf(false) }
  var showRoutesDialog by remember { mutableStateOf(false) }
  var routeDraft by rememberSaveable { mutableStateOf("") }
  var routeNotice by remember { mutableStateOf("") }
  var profileNameDraft by rememberSaveable { mutableStateOf(viewModel.displayName.value) }
  var rootMode by rememberSaveable { mutableStateOf(RootMode.Home) }
  var libraryMode by rememberSaveable { mutableStateOf(RootMode.Songs) }
  val libraryDetails = rememberSaveable(saver = LibraryDetailsSaver) {
    androidx.compose.runtime.mutableStateListOf<LibraryDetailDestination>()
  }
  var detailOpen by remember { mutableStateOf(false) }
  val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
  val focusManager = LocalFocusManager.current
  val keyboardController = LocalSoftwareKeyboardController.current
  fun selectRoot(next: RootMode) {
    // Search keeps the IME window over the bottom bar after its field loses
    // visual focus. Drop both before any root navigation so the next tap is
    // delivered to the page rather than to an invisible keyboard surface.
    focusManager.clearFocus(force = true)
    keyboardController?.hide()
    libraryDetails.clear()
    rootMode = next
  }

  LaunchedEffect(Unit) {
    if (!autoAttempted && initialHost.isNotBlank() && initialCode.isNotBlank()) {
      autoAttempted = true
      viewModel.connect(initialHost, initialCode, Build.MODEL)
    }
  }
  LaunchedEffect(state) {
    if (state is ClientUiState.Connected) pairingOverride = false
  }

  Scaffold(
    modifier = modifier,
    topBar = {
      if (!(landscape && detailOpen)) {
      TopAppBar(
        title = {
          val connected = state as? ClientUiState.Connected
          Row(
            modifier =
              Modifier.clickable(enabled = connected != null) {
                if (connected != null) showConnectionStatus = true
              },
            verticalAlignment = Alignment.CenterVertically,
          ) {
            EternalMark(Modifier.size(28.dp))
            Spacer(Modifier.width(10.dp))
            Text(
              text = when (val current = state) {
                is ClientUiState.Connected -> "Library"
                else -> "Eternal"
              },
            )
            if (connected != null) {
              Spacer(Modifier.width(8.dp))
              StatusDot(hostStatusColor(connected), size = 8.dp)
              Spacer(Modifier.width(8.dp))
              Text(
                "${connected.catalog.tracks.size} songs",
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
              )
              if (connected.connection != HostConnection.Online) {
                Spacer(Modifier.width(6.dp))
                Text(
                  if (connected.connection == HostConnection.Checking) "Checking" else "Offline",
                  style = MaterialTheme.typography.labelSmall,
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
              }
            }
          }
        },
        actions = {
          TextButton(onClick = { profileNameDraft = displayName; showFontDialog = true }) { Text("Settings") }
        },
        colors =
          TopAppBarDefaults.topAppBarColors(
            containerColor = MaterialTheme.colorScheme.surfaceVariant,
            titleContentColor = MaterialTheme.colorScheme.onSurface,
            actionIconContentColor = MaterialTheme.colorScheme.onSurface,
          ),
      )
      }
    },
    bottomBar = {
      if (state is ClientUiState.Connected) {
        EternalBottomBar(
          destinations = listOf(
            EternalBottomDestination(
              label = "Home",
              icon = Icons.Filled.Home,
              selected = rootMode == RootMode.Home,
            ) { selectRoot(RootMode.Home) },
            EternalBottomDestination(
              label = "Search",
              icon = Icons.Filled.Search,
              selected = rootMode == RootMode.Search,
            ) { selectRoot(RootMode.Search) },
            EternalBottomDestination(
              label = "Library",
              icon = Icons.Filled.LibraryMusic,
              selected = rootMode != RootMode.Home && rootMode != RootMode.Search,
            ) { selectRoot(libraryMode) },
          ),
        )
      }
    },
  ) { padding ->
    val current = state
    if (pairingOverride) {
      EntryScreen(
        host = host,
        code = code,
        state = current,
        onHostChange = { host = it },
        onCodeChange = { code = it },
        onConnect = { viewModel.connect(host, code, Build.MODEL) },
        onCancel = { pairingOverride = false; viewModel.useOfflineLibrary() },
        modifier = Modifier.fillMaxSize().padding(padding),
      )
    } else {
      when (current) {
        is ClientUiState.Connected ->
          CompositionLocalProvider(
            LocalArtworkRevision provides current.catalog.artworkRevision,
            LocalArtistPortraitRevision provides current.catalog.artworkRevision,
          ) {
            CompositionLocalProvider(
              LocalWinterFrost provides false,
              LocalAutoDownloadPlaylists provides autoDownloadPlaylists,
              LocalSetAutoDownload provides { id, enabled -> viewModel.setPlaylistAutoDownload(id, enabled) },
              LocalActiveDownloadTrack provides downloadStatus?.trackId,
              LocalPreviouslyDownloaded provides previouslyDownloaded,
              LocalAlternateTitleMode provides alternateTitleMode,
            ) {
              Box(Modifier.fillMaxSize().padding(padding)) {
                LibraryScreen(current, rootMode, mediaController, displayName, showAlbumYear = showAlbumYear, ignoreLeadingArtistArticles = ignoreLeadingArtistArticles, colourCodedLyrics = colourCodedLyrics, modifier = Modifier.fillMaxSize(), detailDestinations = libraryDetails, onModeChange = { libraryMode = it; selectRoot(it) }, onBackToHome = { selectRoot(RootMode.Home) }, onRetryConnection = viewModel::retryRestore, offlineNotice = offlineNotice, downloadStatus = downloadStatus, onCancelDownloads = viewModel::cancelDownloadBatch, recent = recent, recentPlayTimes = recentPlayTimes, recentCollections = recentCollections, onRecordCollection = { viewModel.recordRecentCollection(current.identity, it) }, playHistory = playHistory, recentTrackPlays = recentTrackPlays, artistPlayWindow = artistPlayWindow, onRecordPlay = { viewModel.recordPlay(current.identity, it) }, onPlayCompleted = { track, audibleMs -> viewModel.recordCompletedPlay(current.host, track, audibleMs) }, onPlaybackStarted = { viewModel.startPlaybackPresence(current.host, it) }, onPlaybackHeartbeat = { track, playing, positionMs, audibleMs, _ -> viewModel.heartbeatPlaybackPresence(current.host, track, playing, positionMs, audibleMs) }, onPlaybackEnded = { track, reason, positionMs, audibleMs -> viewModel.endPlaybackPresence(current.host, track, reason, positionMs, audibleMs) }, mixContinue = mixContinue, onToggleMixContinue = { viewModel.toggleMixContinue() }, onDetailOpenChange = { detailOpen = it }, openPlayerRequest = openPlayerRequest, hiddenArtists = hiddenArtists, onSetArtistHidden = viewModel::setArtistHidden, onRatingApplied = viewModel::setRating, onDownload = viewModel::download, onDownloadAlbum = viewModel::downloadAlbum, onDownloadPlaylist = viewModel::downloadPlaylist, onRemoveLocal = viewModel::removeLocalCopy)
              }
            }
          }
        is ClientUiState.Restoring ->
          RestoringScreen(
            host = current.host,
            onRetry = viewModel::retryRestore,
            onUseAnother = { pairingOverride = true },
            modifier = Modifier.fillMaxSize().padding(padding),
          )
        is ClientUiState.Offline ->
          OfflineScreen(
            host = current.host,
            retryAttempt = current.retryAttempt,
            onRetry = viewModel::retryRestore,
            onUseAnother = { pairingOverride = true },
            modifier = Modifier.fillMaxSize().padding(padding),
          )
        else ->
          EntryScreen(
            host = host,
            code = code,
            state = current,
            onHostChange = { host = it },
            onCodeChange = { code = it },
            onConnect = { viewModel.connect(host, code, Build.MODEL) },
            onCancel = null,
            modifier = Modifier.fillMaxSize().padding(padding),
          )
      }
    }
  }
  if (showConnectionStatus) {
    val connected = state as? ClientUiState.Connected
    if (connected != null) {
      AlertDialog(
        onDismissRequest = { showConnectionStatus = false },
        title = { Text(connected.catalog.library.ifBlank { "Library" }) },
        text = {
          Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(
              when (connected.connection) {
                HostConnection.Online -> "Connected"
                HostConnection.Checking -> "Checking connection"
                HostConnection.Offline -> "Offline"
              },
              style = MaterialTheme.typography.titleSmall,
            )
            if (connected.catalog.computer.isNotBlank()) {
              Text(
                connected.catalog.computer,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
              )
            }
            if (connected.host.isNotBlank()) {
              Text(
                "Active route",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.labelSmall,
              )
              Text(
                "${displayHost(connected.host)} (${routeKindLabel(routeKind(connected.host))})",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
              )
              if (savedRoutes.size > 1) {
                Text(
                  "${savedRoutes.size} saved addresses; Eternal fails over automatically.",
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                  style = MaterialTheme.typography.labelSmall,
                )
              }
            }
            HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.35f))
            Text(
              "Library: ${connected.catalog.library.ifBlank { "Unknown" }}",
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              style = MaterialTheme.typography.bodySmall,
            )
            Text(
              "Sync: protocol ${connected.catalog.protocol} \u00b7 host ${connected.catalog.version}",
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              style = MaterialTheme.typography.bodySmall,
            )
            Text(
              "${connected.catalog.tracks.size} tracks available",
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              style = MaterialTheme.typography.bodySmall,
            )
            if (connected.connection == HostConnection.Offline) {
              Text(reconnectMessage(connected.retryAttempt), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
              Text("On-device songs remain playable.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
            }
            Text(
              "Add a Tailscale or MagicDNS address in Settings > Desktop to keep working outside the LAN.",
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              style = MaterialTheme.typography.labelSmall,
            )
          }
        },
        confirmButton = {
          TextButton(onClick = { showConnectionStatus = false }) { Text("Close") }
        },
        dismissButton =
          if (connected.connection == HostConnection.Offline) {
            {
              TextButton(onClick = {
                showConnectionStatus = false
                viewModel.retryRestore()
              }) { Text("Retry now") }
            }
          } else {
            null
          },
      )
    }
  }
  when (val upd = update) {
    is UpdateUiState.Working -> AlertDialog(
      onDismissRequest = {},
      title = { Text("Update") },
      text = {
        Row(verticalAlignment = Alignment.CenterVertically) {
          CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
          Text("  Checking the signed release channel...")
        }
      },
      confirmButton = { TextButton(onClick = { viewModel.clearUpdate() }) { Text("Cancel") } },
    )
    is UpdateUiState.UpToDate -> AlertDialog(
      onDismissRequest = { viewModel.clearUpdate() },
      title = { Text("Update") },
      text = { Text("This is already the latest build.") },
      confirmButton = { TextButton(onClick = { viewModel.clearUpdate() }) { Text("OK") } },
    )
    is UpdateUiState.Ready -> AlertDialog(
      onDismissRequest = { viewModel.clearUpdate() },
      title = { Text("Update ready") },
      text = { Text("The update was verified. Android will ask you to confirm installation.") },
      confirmButton = {
        TextButton(onClick = {
          val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(upd.uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
          context.startActivity(intent)
          viewModel.clearUpdate()
        }) { Text("Install") }
      },
      dismissButton = {
        TextButton(onClick = { viewModel.clearUpdate() }) { Text("Cancel") }
      },
    )
    is UpdateUiState.Failed -> AlertDialog(
      onDismissRequest = { viewModel.clearUpdate() },
      title = { Text("Update failed") },
      text = { Text(upd.message) },
      confirmButton = { TextButton(onClick = { viewModel.clearUpdate() }) { Text("OK") } },
    )
    else -> {}
  }
  if (showDownloadsDialog) {
    AlertDialog(
      onDismissRequest = { showDownloadsDialog = false },
      title = { Text("Downloaded music") },
      text = {
        if (downloadedTracks.isEmpty() && previouslyDownloadedTracks.isEmpty()) {
          Text("There are no downloaded tracks on this phone.")
        } else {
          LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
            if (previouslyDownloadedTracks.isNotEmpty()) {
              item(key = "previously-header") {
                Text(
                  "Previously downloaded - not on this phone",
                  style = MaterialTheme.typography.labelLarge,
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                  modifier = Modifier.padding(bottom = 4.dp),
                )
              }
              items(previouslyDownloadedTracks, key = { "prev:${it.id}" }) { track ->
                Row(
                  Modifier.fillMaxWidth().padding(vertical = 2.dp),
                  verticalAlignment = Alignment.CenterVertically,
                ) {
                  Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                      Text(
                        track.title,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                      )
                      if (isExplicit(track)) {
                        ExplicitBadge(modifier = Modifier.padding(start = 6.dp), size = 13.dp)
                      }
                    }
                    Text(
                      displayArtist(track),
                      style = MaterialTheme.typography.bodySmall,
                      color = MaterialTheme.colorScheme.onSurfaceVariant,
                      maxLines = 1,
                      overflow = TextOverflow.Ellipsis,
                    )
                  }
                  TextButton(onClick = { viewModel.download(track) }) { Text("Download") }
                }
              }
              if (downloadedTracks.isNotEmpty()) {
                item(key = "downloaded-header") {
                  Text(
                    "On this phone",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 10.dp, bottom = 4.dp),
                  )
                }
              }
            }
            items(downloadedTracks, key = { it.id }) { track ->
              Row(
                Modifier.fillMaxWidth().padding(vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
              ) {
                Column(Modifier.weight(1f)) {
                  Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                      track.title,
                      maxLines = 1,
                      overflow = TextOverflow.Ellipsis,
                      modifier = Modifier.weight(1f, fill = false),
                    )
                    if (isExplicit(track)) {
                      ExplicitBadge(modifier = Modifier.padding(start = 6.dp), size = 13.dp)
                    }
                  }
                  Text(
                    displayArtist(track),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                  )
                }
                TextButton(onClick = { viewModel.removeLocalCopy(track) }) { Text("Remove") }
              }
            }
          }
        }
      },
      confirmButton = {
        if (downloadedTracks.isNotEmpty()) {
          TextButton(onClick = {
            viewModel.removeAllLocalCopies()
            showDownloadsDialog = false
          }) { Text("Remove all") }
        }
      },
      dismissButton = {
        Row {
          if (downloadedTracks.isNotEmpty() || previouslyDownloadedTracks.isNotEmpty()) {
            TextButton(
              onClick = {
                val text = downloadedListText(downloadedTracks, previouslyDownloadedTracks)
                val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
                clipboard?.setPrimaryClip(
                  android.content.ClipData.newPlainText("Downloaded music", text),
                )
                viewModel.notifyDownloadListCopied()
              },
            ) { Text("Copy list") }
          }
          TextButton(onClick = { showDownloadsDialog = false }) { Text("Close") }
        }
      },
    )
  }
  if (showFontDialog) {
    val connected = state as? ClientUiState.Connected
    AlertDialog(
      onDismissRequest = { showFontDialog = false },
      title = {
        Column {
          Text("Settings")
          Text(
            "Eternal ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}) | protocol ${SyncClient.PROTOCOL}",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
        }
      },
      text = {
        Column(
          Modifier
            .heightIn(max = 560.dp)
            .verticalScroll(rememberScrollState()),
        ) {
          SettingsSection("Profile")
          OutlinedTextField(
            value = profileNameDraft,
            onValueChange = { value ->
              profileNameDraft = value
              viewModel.updateDisplayName(value)
            },
            singleLine = true,
            label = { Text("Display name") },
            modifier = Modifier.fillMaxWidth(),
          )
          SettingsDivider()
          SettingsSection("Appearance")
          Text(
            "Appearance theme",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
          Row(
            Modifier.fillMaxWidth().padding(top = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Column(Modifier.weight(1f)) {
              Text(
                themeChoice.label,
                style = MaterialTheme.typography.titleMedium,
              )
              Text(
                if (themeChoice.isDark) "Dark" else "Light",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
              )
            }
            OutlinedButton(onClick = { showThemePicker = true }) {
              Text("Choose theme")
            }
          }
          Text(
            "Interface font",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 10.dp),
          )
          Box(Modifier.fillMaxWidth().padding(top = 6.dp)) {
            OutlinedButton(
              onClick = { showFontMenu = true },
              modifier = Modifier.fillMaxWidth(),
            ) {
              Text(fontChoice.label, modifier = Modifier.weight(1f), textAlign = TextAlign.Start)
              Icon(Icons.Filled.ArrowDropDown, contentDescription = "Choose interface font")
            }
            DropdownMenu(
              expanded = showFontMenu,
              onDismissRequest = { showFontMenu = false },
            ) {
              FontChoice.entries.forEach { choice ->
                DropdownMenuItem(
                  text = { Text(choice.label) },
                  leadingIcon = {
                    if (choice == fontChoice) {
                      Icon(Icons.Filled.Check, contentDescription = "Selected")
                    }
                  },
                  onClick = {
                    showFontMenu = false
                    onFontChoiceChange(choice)
                  },
                )
              }
            }
          }

          Text(
            "Alternate titles",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 10.dp),
          )
          Box(Modifier.fillMaxWidth().padding(top = 6.dp)) {
            OutlinedButton(
              onClick = { showAlternateTitleMenu = true },
              modifier = Modifier.fillMaxWidth(),
            ) {
              Text(alternateTitleMode.label, modifier = Modifier.weight(1f), textAlign = TextAlign.Start)
              Icon(Icons.Filled.ArrowDropDown, contentDescription = "Choose alternate title display")
            }
            DropdownMenu(
              expanded = showAlternateTitleMenu,
              onDismissRequest = { showAlternateTitleMenu = false },
            ) {
              AlternateTitleMode.entries.forEach { mode ->
                DropdownMenuItem(
                  text = { Text(mode.label) },
                  leadingIcon = {
                    if (mode == alternateTitleMode) {
                      Icon(Icons.Filled.Check, contentDescription = "Selected")
                    }
                  },
                  onClick = {
                    showAlternateTitleMenu = false
                    alternateTitleMode = mode
                    displaySettings.alternateTitleMode = mode
                  },
                )
              }
            }
          }
          Text(
            "Off keeps original titles only. Details shows translations in player and info views; Primary swaps the displayed title. Saved on this device.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp),
          )

          SettingsDivider()
          SettingsSection("Lyrics")
          Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Column(Modifier.weight(1f)) {
              Text("Colour-coded lyrics", style = MaterialTheme.typography.bodyMedium)
            }
            Switch(
              checked = colourCodedLyrics,
              onCheckedChange = { checked ->
                colourCodedLyrics = checked
                displaySettings.colourCodedLyrics = checked
              },
            )
          }

          SettingsDivider()
          SettingsSection("Library")
          TextButton(
            onClick = {
              showFontDialog = false
              offlinePicker.launch(arrayOf("audio/*"))
            },
          ) { Text("Add offline audio files") }
          Row(
            Modifier.fillMaxWidth().padding(top = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Column(Modifier.weight(1f)) {
              Text("Downloaded music", style = MaterialTheme.typography.bodyMedium)
              Text(
                if (downloadedTracks.isEmpty()) "No downloaded tracks on this device"
                else "${downloadedTracks.size} track${if (downloadedTracks.size == 1) "" else "s"} on this device",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
              )
            }
            TextButton(
              onClick = { showDownloadsDialog = true },
              enabled = downloadedTracks.isNotEmpty() || previouslyDownloadedTracks.isNotEmpty(),
            ) { Text("Manage") }
          }
          Row(
            Modifier.fillMaxWidth().padding(top = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Column(Modifier.weight(1f)) {
              Text("Release year", style = MaterialTheme.typography.bodyMedium)
            }
            Switch(
              checked = showAlbumYear,
              onCheckedChange = { checked ->
                showAlbumYear = checked
                displaySettings.showAlbumYear = checked
              },
            )
          }
          Row(
            Modifier.fillMaxWidth().padding(top = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Column(Modifier.weight(1f)) {
              Text("Featured artist billing", style = MaterialTheme.typography.bodyMedium)
              Text(
                "Display only; raw tags stay unchanged",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
              )
            }
            listOf("feat.", "ft.").forEach { style ->
              FilterChip(
                selected = featureCreditStyle == style,
                onClick = {
                  featureCreditStyle = style
                  displaySettings.featureCreditStyle = style
                  CreditDisplayPreferences.applyPreference(style)
                },
                label = { Text(style) },
                modifier = Modifier.padding(start = 4.dp),
              )
            }
          }
          Row(
            Modifier.fillMaxWidth().padding(top = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            Column(Modifier.weight(1f)) {
              Text("Ignore \u201cThe\u201d when sorting", style = MaterialTheme.typography.bodyMedium)
            }
            Switch(
              checked = ignoreLeadingArtistArticles,
              onCheckedChange = { checked ->
                ignoreLeadingArtistArticles = checked
                displaySettings.ignoreLeadingArtistArticles = checked
              },
            )
          }
          if (offlineNotice.isNotBlank()) {
            Text(
              offlineNotice,
              style = MaterialTheme.typography.bodySmall,
              modifier = Modifier.padding(top = 4.dp),
            )
          }
          SettingsDivider()
          SettingsSection("Home")
          Text(
            "Ranking duration",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
          )
          Text(
            "Sets the play period for Home artists and Popular albums",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
          ArtistPlayWindow.entries.chunked(3).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
              row.forEach { window ->
                FilterChip(
                  selected = artistPlayWindow == window,
                  onClick = { viewModel.setArtistPlayWindow(window) },
                  label = { Text(window.label) },
                  modifier = Modifier.padding(top = 4.dp),
                )
              }
            }
          }
          SettingsDivider()
          SettingsSection("Desktop")
          if (connected != null) {
            Text(
              "Active route",
              style = MaterialTheme.typography.bodySmall,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
              "${displayHost(connected.host)} (${routeKindLabel(routeKind(connected.host))})",
              style = MaterialTheme.typography.bodyMedium,
            )
            Text(
              "${savedRoutes.size} saved address${if (savedRoutes.size == 1) "" else "es"}",
              style = MaterialTheme.typography.bodySmall,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              modifier = Modifier.padding(top = 4.dp),
            )
            TextButton(
              onClick = {
                showFontDialog = false
                routeNotice = ""
                showRoutesDialog = true
              },
            ) { Text("Manage connection routes") }
          }
          TextButton(
            onClick = {
              showFontDialog = false
              pairingOverride = true
            },
          ) { Text("Pair a desktop") }
          if (state !is ClientUiState.Disconnected) {
            TextButton(
              onClick = {
                showFontDialog = false
                confirmForget = true
              },
            ) { Text("Forget this desktop") }
          }

          SettingsDivider()
          SettingsSection("Playback")
          if (!MediaSessionControl.isEnabled(context)) {
            TextButton(
              onClick = {
                showFontDialog = false
                MediaSessionControl.openSettings(context)
              },
            ) { Text("Allow pausing other media during calls") }
            Text(
              "Enable Eternal under Notification access. It is used only to pause another media player when Android denies audio focus during a call.",
              style = MaterialTheme.typography.bodySmall,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
          } else {
            Text(
              "Media control is enabled. Eternal can pause another player during a call.",
              style = MaterialTheme.typography.bodySmall,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
          }

          if (BuildConfig.DEBUG) {
            SettingsDivider()
            SettingsSection("Developer")
            TextButton(
              onClick = {
                showFontDialog = false
                context.startActivity(Intent(context, LavaLabActivity::class.java))
              },
            ) { Text("Lava lab") }
            Text(
              "Compare the current CPU mesh with the GPU lava and detail layer on this device.",
              style = MaterialTheme.typography.bodySmall,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
          }

          SettingsDivider()
          SettingsSection("Update")
          TextButton(
            onClick = {
              showFontDialog = false
              viewModel.checkForUpdate()
            },
          ) { Text("Check for updates") }

          if (hiddenArtists.isNotEmpty()) {
            SettingsDivider()
            SettingsSection("Artists")
            TextButton(
              onClick = {
                showFontDialog = false
                showHiddenArtistsDialog = true
              },
            ) {
              Text("Manage hidden artists (${hiddenArtists.size})")
            }
            Text(
              "Hidden artists affect the Artists list only. Song credits stay unchanged.",
              style = MaterialTheme.typography.bodySmall,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
          }
        }
      },
      confirmButton = {
        TextButton(onClick = { showFontDialog = false }) { Text("Close") }
      },
    )
  }
  if (showHiddenArtistsDialog) {
    AlertDialog(
      onDismissRequest = { showHiddenArtistsDialog = false },
      title = { Text("Hidden artists") },
      text = {
        Column(
          Modifier
            .heightIn(max = 420.dp)
            .verticalScroll(rememberScrollState()),
        ) {
          Text(
            "Hidden only from the Artists list. Song credits remain unchanged.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
          if (hiddenArtists.isEmpty()) {
            Text(
              "No hidden artists.",
              style = MaterialTheme.typography.bodyMedium,
              modifier = Modifier.padding(top = 12.dp),
            )
          } else {
            hiddenArtists.sortedBy { catalogName(it) }.forEach { artist ->
              Row(
                Modifier.fillMaxWidth().padding(top = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
              ) {
                Text(
                  artist,
                  style = MaterialTheme.typography.bodyMedium,
                  modifier = Modifier.weight(1f),
                )
                TextButton(onClick = { viewModel.setArtistHidden(artist, false) }) {
                  Text("Unhide")
                }
              }
            }
          }
        }
      },
      confirmButton = {
        TextButton(onClick = { showHiddenArtistsDialog = false }) { Text("Close") }
      },
    )
  }
  if (showRoutesDialog) {
    val connected = state as? ClientUiState.Connected
    AlertDialog(
      onDismissRequest = {
        showRoutesDialog = false
        routeNotice = ""
        routeDraft = ""
      },
      title = { Text("Connection routes") },
      text = {
        Column(
          Modifier
            .heightIn(max = 420.dp)
            .verticalScroll(rememberScrollState()),
          verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
          Text(
            "Eternal tries the last working address first. Add the desktop's HTTPS LAN, MagicDNS or Tailscale address; the pairing stays the same.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
          if (connected != null && connected.host.isNotBlank()) {
            Text(
              "Active: ${displayHost(connected.host)} (${routeKindLabel(routeKind(connected.host))})",
              style = MaterialTheme.typography.bodySmall,
            )
          }
          viewModel.trustedPin()?.let { pin ->
            Text(
              "Certificate pin: ${pin.chunked(16).joinToString(" ")}",
              style = MaterialTheme.typography.bodySmall,
            )
            Text(
              "Compare this with the certificate fingerprint on the desktop Connect panel.",
              style = MaterialTheme.typography.labelSmall,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
          }
          savedRoutes.forEach { route ->
            Row(verticalAlignment = Alignment.CenterVertically) {
              Column(Modifier.weight(1f)) {
                Text(displayHost(route), style = MaterialTheme.typography.bodyMedium)
                Text(
                  routeKindLabel(routeKind(route)),
                  style = MaterialTheme.typography.labelSmall,
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
              }
              if (route == savedRoutes.firstOrNull()) {
                Text(
                  "Primary",
                  style = MaterialTheme.typography.labelSmall,
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
              } else {
                TextButton(
                  onClick = { routeNotice = viewModel.removeRoute(route) },
                ) { Text("Remove") }
              }
            }
          }
          OutlinedTextField(
            value = routeDraft,
            onValueChange = { routeDraft = it },
            singleLine = true,
            label = { Text("LAN, MagicDNS or Tailscale address") },
            modifier = Modifier.fillMaxWidth(),
          )
          Text(
            "The address must reach the same paired desktop.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
          if (routeNotice.isNotBlank()) {
            Text(
              routeNotice,
              style = MaterialTheme.typography.bodySmall,
              modifier = Modifier.padding(top = 4.dp),
            )
          }
        }
      },
      confirmButton = {
        TextButton(
          onClick = {
            routeNotice = viewModel.addRoute(routeDraft)
            if (routeNotice.startsWith("Address added")) routeDraft = ""
          },
        ) { Text("Add address") }
      },
      dismissButton = {
        TextButton(
          onClick = {
            showRoutesDialog = false
            routeNotice = ""
            routeDraft = ""
          },
        ) { Text("Close") }
      },
    )
  }
  if (confirmForget) {
    AlertDialog(
      onDismissRequest = { confirmForget = false },
      title = { Text("Forget this desktop?") },
      text = { Text("The saved host and token will be removed. You will need the pairing code to connect again.") },
      confirmButton = {
        TextButton(
          onClick = {
            confirmForget = false
            pairingOverride = false
            host = ""
            code = ""
            viewModel.forget()
          }
        ) { Text("Forget") }
      },
      dismissButton = {
        TextButton(onClick = { confirmForget = false }) { Text("Cancel") }
      },
    )
  }
  if (showThemePicker) {
    ThemePickerDialog(
      current = themeChoice,
      onSelect = {
        onThemeChoiceChange(it)
        showThemePicker = false
      },
      onDismiss = { showThemePicker = false },
    )
  }
}

private val OnlineGreen = Color(0xFF66BB6A)
private val OfflineRed = Color(0xFFE57373)
private val CheckingAmber = Color(0xFFFFB74D)

private fun outputDeviceName(context: Context): String =
  runCatching { Settings.Global.getString(context.contentResolver, "device_name") }
    .getOrNull()
    ?.trim()
    ?.takeIf { it.isNotBlank() }
    ?: Build.MODEL

private fun hostStatusColor(state: ClientUiState.Connected): Color = when (state.connection) {
  HostConnection.Online -> OnlineGreen
  HostConnection.Checking -> CheckingAmber
  HostConnection.Offline -> OfflineRed
}

@Composable
private fun StatusDot(color: Color, size: Dp = 10.dp) {
  Box(Modifier.size(size).background(color, CircleShape))
}

@Composable
private fun Wordmark() {
  Text(
    text = "ETERNAL",
    fontFamily = EternalWordmarkFamily,
    color = MaterialTheme.colorScheme.primary,
    fontSize = 28.sp,
    fontWeight = FontWeight.Bold,
    letterSpacing = 6.sp,
  )
}

private fun displayHost(host: String): String =
  host.removePrefix("http://").removePrefix("https://").trimEnd('/')


@Composable
private fun SettingsSection(title: String) {
  Text(
    title,
    style = MaterialTheme.typography.titleSmall,
    color = MaterialTheme.colorScheme.onSurface,
    modifier = Modifier.padding(top = 4.dp, bottom = 4.dp),
  )
}

@Composable
private fun SettingsDivider() {
  HorizontalDivider(
    modifier = Modifier.padding(vertical = 10.dp),
    color = MaterialTheme.colorScheme.outline.copy(alpha = 0.4f),
  )
}

@Composable
private fun RestoringScreen(
  host: String,
  onRetry: () -> Unit,
  onUseAnother: () -> Unit,
  modifier: Modifier = Modifier,
) {
  var slow by remember(host) { mutableStateOf(false) }
  LaunchedEffect(host) {
    delay(8000)
    slow = true
  }
  Column(
    modifier = modifier.fillMaxSize().padding(28.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.Center,
  ) {
    Wordmark()
    Spacer(Modifier.height(30.dp))
    Row(verticalAlignment = Alignment.CenterVertically) {
      StatusDot(CheckingAmber)
      Spacer(Modifier.width(10.dp))
      Text("Connecting to your desktop", style = MaterialTheme.typography.titleMedium)
    }
    Text(
      displayHost(host),
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodySmall,
      modifier = Modifier.padding(top = 6.dp),
    )
    Spacer(Modifier.height(20.dp))
    CircularProgressIndicator(modifier = Modifier.size(22.dp), strokeWidth = 2.dp)
    Spacer(Modifier.height(14.dp))
    Text(
      "Your library will open automatically.",
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodyMedium,
      textAlign = TextAlign.Center,
    )
    if (slow) {
      Spacer(Modifier.height(20.dp))
      Button(onClick = onRetry) { Text("Try again") }
      TextButton(onClick = onUseAnother) { Text("Use another desktop") }
    }
  }
}

@Composable
private fun OfflineScreen(
  host: String,
  retryAttempt: Int = 0,
  onRetry: () -> Unit,
  onUseAnother: () -> Unit,
  modifier: Modifier = Modifier,
) {
  Column(
    modifier = modifier.fillMaxSize().padding(28.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.Center,
  ) {
    Wordmark()
    Spacer(Modifier.height(30.dp))
    Row(verticalAlignment = Alignment.CenterVertically) {
      StatusDot(OfflineRed)
      Spacer(Modifier.width(10.dp))
      Text(if (retryAttempt in 1..4) reconnectMessage(retryAttempt) else "Your desktop is offline", style = MaterialTheme.typography.titleLarge)
    }
    Text(
      displayHost(host),
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodySmall,
      modifier = Modifier.padding(top = 6.dp),
    )
    Spacer(Modifier.height(14.dp))
    Text(
      "This phone is still paired. Start Eternal on the desktop or check the Wi-Fi; we will retry automatically.",
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodyMedium,
      textAlign = TextAlign.Center,
    )
    Spacer(Modifier.height(22.dp))
    Button(onClick = onRetry) { Text("Try again") }
    TextButton(onClick = onUseAnother) { Text("Pair another desktop") }
  }
}

@Composable
private fun EntryScreen(
  host: String,
  code: String,
  state: ClientUiState,
  onHostChange: (String) -> Unit,
  onCodeChange: (String) -> Unit,
  onConnect: () -> Unit,
  onCancel: (() -> Unit)?,
  modifier: Modifier = Modifier,
) {
  val context = LocalContext.current
  val discovery = remember { Discovery() }
  val nearby by discovery.hosts.collectAsStateWithLifecycle()
  val reachability = remember { mutableStateMapOf<String, Boolean?>() }
  LaunchedEffect(nearby) {
    nearby.forEach { found ->
      val key = "${found.host}:${found.port}"
      if (reachability[key] == null) {
        launch {
          reachability[key] =
            withContext(Dispatchers.IO) {
              runCatching {
                // Reachability only: no token is sent. Accept the TLS listener
                // on first sight; pairing still pins the real identity.
                val probe = SyncTls.builder(expectedPin = null, allowFirstUse = true)
                  .connectTimeout(1200, java.util.concurrent.TimeUnit.MILLISECONDS)
                  .readTimeout(1200, java.util.concurrent.TimeUnit.MILLISECONDS)
                  .build()
                val request = okhttp3.Request.Builder()
                  .url("https://${found.host}:${found.port}/api/v1/ping")
                  .get()
                  .build()
                probe.newCall(request).execute().use { it.isSuccessful }
              }.getOrDefault(false)
            }
        }
      }
    }
  }
  DisposableEffect(Unit) {
    discovery.start()
    onDispose { discovery.stop() }
  }

  var manual by rememberSaveable { mutableStateOf(false) }
  var picked by rememberSaveable { mutableStateOf(false) }
  val needsPairing = state is ClientUiState.NeedsPairing
  val showPairing =
    needsPairing ||
      manual ||
      picked ||
      state is ClientUiState.Connecting ||
      state is ClientUiState.Failed

  Column(
    modifier =
      modifier
        .fillMaxSize()
        .verticalScroll(rememberScrollState())
        .padding(horizontal = 24.dp, vertical = 18.dp),
    verticalArrangement = Arrangement.spacedBy(14.dp),
  ) {
    if (onCancel != null) {
      TextButton(onClick = onCancel) { Text("Back") }
    }
    Wordmark()
    Text(
      if (showPairing) "Pair this phone" else "Your music, on your phone",
      color = MaterialTheme.colorScheme.onSurface,
      style = MaterialTheme.typography.headlineSmall,
    )
    Text(
      if (showPairing) {
        "Enter the six-digit code shown in Eternal on your desktop. This is the only time you need it."
      } else {
        "Eternal finds your desktop on this Wi-Fi. Pair once; normal launches skip this screen."
      },
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodyMedium,
    )

    val notice =
      when (state) {
        is ClientUiState.NeedsPairing -> state.message
        is ClientUiState.Failed -> state.message
        is ClientUiState.Connecting -> "Pairing with ${displayHost(state.host)}…"
        else -> null
      }
    if (notice != null) {
      Notice(notice, error = state is ClientUiState.Failed)
    }

    if (!showPairing) {
      Surface(
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.surfaceVariant,
        modifier = Modifier.fillMaxWidth(),
      ) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
          Row(verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
            Spacer(Modifier.width(10.dp))
            Text("Looking for your desktop", style = MaterialTheme.typography.titleSmall)
          }
          Text(
            "Keep Eternal open on the desktop and both devices on the same Wi-Fi.",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
          )
        }
      }
      LaunchedEffect(nearby) {
        if (host.isBlank()) {
          nearby.firstOrNull()?.let { found ->
            preferredSecureRoute(
              found.host,
              found.port,
              found.routes,
              vpnTransportActive(context),
            )?.let(onHostChange)
          }
        }
      }
      if (nearby.isEmpty()) {
        Text(
          "No desktop found yet. It may take a few seconds.",
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          style = MaterialTheme.typography.bodySmall,
        )
      } else {
        Text("Nearby", color = MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.titleSmall)
        nearby.forEach { found ->
          val key = "${found.host}:${found.port}"
          HostRow(
            name = found.name,
            detail = found.library.ifBlank { "${found.host}:${found.port}" },
            status = reachability[key],
            onClick = {
              // The beacon advertises every route for the same host. Pick a
              // secure route that this phone can actually reach; a Tailscale
              // address is not routable without an active VPN transport.
              val secure = preferredSecureRoute(
                found.host,
                found.port,
                found.routes,
                vpnTransportActive(context),
              ) ?: "https://${found.host}:${found.port}"
              onHostChange(secure)
              picked = true
            },
          )
        }
      }
      TextButton(onClick = { manual = true }) { Text("Enter an address instead") }
    } else {
      if (manual) {
        OutlinedTextField(
          value = host,
          onValueChange = onHostChange,
          modifier = Modifier.fillMaxWidth(),
          singleLine = true,
          label = { Text("Desktop address") },
          placeholder = { Text("192.0.2.20:47831") },
          keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
          enabled = state !is ClientUiState.Connecting,
        )
      } else if (host.isNotBlank()) {
        HostRow(
          name = "Your desktop",
          detail = displayHost(host),
          status = true,
        )
      }
      OutlinedTextField(
        value = code,
        onValueChange = { value -> onCodeChange(value.filter(Char::isDigit).take(6)) },
        modifier = Modifier.fillMaxWidth(),
        singleLine = true,
        label = { Text("Six-digit pairing code") },
        textStyle =
          MaterialTheme.typography.headlineSmall.copy(
            textAlign = TextAlign.Center,
            letterSpacing = 8.sp,
          ),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        enabled = state !is ClientUiState.Connecting,
      )
      Button(
        onClick = onConnect,
        modifier = Modifier.fillMaxWidth(),
        enabled = state !is ClientUiState.Connecting && host.isNotBlank() && code.isNotBlank(),
      ) {
        if (state is ClientUiState.Connecting) {
          CircularProgressIndicator(
            modifier = Modifier.height(18.dp),
            color = MaterialTheme.colorScheme.onPrimary,
            strokeWidth = 2.dp,
          )
        } else {
          Text("Pair this phone")
        }
      }
      if (!needsPairing || picked || manual) {
        TextButton(
          onClick = {
            onHostChange("")
            onCodeChange("")
            picked = false
            manual = false
          }
        ) { Text("Choose a different desktop") }
      }
      Text(
        "The code is shown on the desktop. It is not an Eternal account password.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
      )
    }
  }
}

@Composable
private fun DownloadStatusCard(
  status: DownloadStatus,
  onCancel: () -> Unit,
  modifier: Modifier = Modifier,
) {
  val batch = status.batchLabel.isNotBlank() || status.total > 1
  val current = status.percent?.coerceIn(0, 100) ?: 0
  val overall = if (batch) {
    ((status.completed + current / 100f) / status.total.coerceAtLeast(1)).coerceIn(0f, 1f)
  } else {
    status.percent?.div(100f)?.coerceIn(0f, 1f)
  }
  val trackTitle = status.label.substringAfter(": ", "").ifBlank {
    status.label.removePrefix("Downloading ").trim()
  }
  val title = if (batch) {
    "Downloading ${status.batchLabel.ifBlank { "music" }}"
  } else if (trackTitle.isNotBlank()) {
    "Downloading $trackTitle"
  } else {
    "Downloading"
  }
  val detail = if (batch) {
    val index = (status.completed + 1).coerceAtMost(status.total.coerceAtLeast(1))
    if (trackTitle.isNotBlank() && trackTitle != status.batchLabel) {
      "$index of ${status.total} \u00b7 $trackTitle"
    } else {
      "$index of ${status.total}"
    }
  } else {
    "Saving for offline listening"
  }
  val primary = MaterialTheme.colorScheme.primary
  Surface(
    modifier = modifier.fillMaxWidth(),
    shape = RoundedCornerShape(18.dp),
    color = MaterialTheme.colorScheme.surfaceContainerHigh,
    contentColor = MaterialTheme.colorScheme.onSurface,
    tonalElevation = 2.dp,
    shadowElevation = 6.dp,
    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.25f)),
  ) {
    Column(Modifier.padding(start = 14.dp, end = 6.dp, top = 12.dp, bottom = 12.dp)) {
      Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
          Modifier.size(40.dp).background(primary.copy(alpha = 0.14f), RoundedCornerShape(12.dp)),
          contentAlignment = Alignment.Center,
        ) {
          Icon(
            Icons.Filled.Download,
            contentDescription = null,
            tint = primary,
            modifier = Modifier.size(20.dp),
          )
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
          Text(
            title,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.onSurface,
          )
          Text(
            detail,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
          )
        }
        status.percent?.let {
          Text(
            "${it.coerceIn(0, 100)}%",
            style = MaterialTheme.typography.labelLarge,
            color = primary,
            modifier = Modifier.padding(horizontal = 8.dp),
          )
        }
        if (batch) {
          IconButton(onClick = onCancel, modifier = Modifier.size(48.dp)) {
            Icon(
              Icons.Filled.Close,
              contentDescription = "Cancel download",
              tint = MaterialTheme.colorScheme.onSurfaceVariant,
              modifier = Modifier.size(20.dp),
            )
          }
        } else {
          Spacer(Modifier.width(8.dp))
        }
      }
      Row(Modifier.fillMaxWidth().padding(start = 52.dp, end = 14.dp, top = 8.dp)) {
        val trackColor = primary.copy(alpha = 0.16f)
        val barModifier = Modifier.weight(1f).height(4.dp).clip(RoundedCornerShape(2.dp))
        if (overall != null) {
          LinearProgressIndicator(
            progress = { overall },
            modifier = barModifier,
            color = primary,
            trackColor = trackColor,
          )
        } else {
          LinearProgressIndicator(
            modifier = barModifier,
            color = primary,
            trackColor = trackColor,
          )
        }
      }
    }
  }
}

private enum class StatusTone { Info, Success, Error }

private sealed interface TopStatus {
  data class Download(val status: DownloadStatus) : TopStatus
  data class Message(val text: String, val tone: StatusTone) : TopStatus
}

private fun statusToneFor(text: String): StatusTone = when {
  text.startsWith("Downloaded ") ||
    text.contains("download finished", ignoreCase = true) ||
    text.startsWith("Added ") ||
    text.startsWith("Created ") -> StatusTone.Success
  text.contains("failed", ignoreCase = true) ||
    text.contains("could not", ignoreCase = true) ||
    text.contains("no longer valid", ignoreCase = true) -> StatusTone.Error
  else -> StatusTone.Info
}

@Composable
private fun StatusMessageCard(
  text: String,
  tone: StatusTone,
  modifier: Modifier = Modifier,
) {
  val accent = if (tone == StatusTone.Error) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary
  val icon = when (tone) {
    StatusTone.Error -> Icons.Filled.Warning
    StatusTone.Success -> Icons.Filled.Check
    StatusTone.Info -> Icons.Filled.Info
  }
  Surface(
    modifier = modifier.fillMaxWidth(),
    shape = RoundedCornerShape(18.dp),
    color = MaterialTheme.colorScheme.surfaceContainerHigh,
    contentColor = MaterialTheme.colorScheme.onSurface,
    tonalElevation = 2.dp,
    shadowElevation = 6.dp,
    border = BorderStroke(1.dp, accent.copy(alpha = 0.28f)),
  ) {
    Row(
      Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Box(
        Modifier.size(32.dp).background(accent.copy(alpha = 0.14f), CircleShape),
        contentAlignment = Alignment.Center,
      ) {
        Icon(icon, contentDescription = null, tint = accent, modifier = Modifier.size(18.dp))
      }
      Spacer(Modifier.width(12.dp))
      Text(
        text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.weight(1f),
      )
    }
  }
}

@Composable
private fun Notice(text: String, error: Boolean, modifier: Modifier = Modifier) {
  StatusMessageCard(
    text = text,
    tone = if (error) StatusTone.Error else StatusTone.Info,
    modifier = modifier,
  )
}

/**
 * A playback failure belongs to the player surface, not floating over the
 * artwork. Keep it in the content flow as a compact status card with an
 * explicit retry action, so the cover and transport remain untouched.
 */
@Composable
private fun PlayerErrorBanner(
  message: String,
  onRetry: (() -> Unit)? = null,
  modifier: Modifier = Modifier,
) {
  val error = MaterialTheme.colorScheme.error
  Surface(
    modifier = modifier.fillMaxWidth(),
    shape = RoundedCornerShape(14.dp),
    color = MaterialTheme.colorScheme.surface.copy(alpha = 0.92f),
    border = BorderStroke(1.dp, error.copy(alpha = 0.35f)),
  ) {
    Row(
      modifier = Modifier.padding(start = 12.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Icon(
        Icons.Filled.Warning,
        contentDescription = null,
        tint = error,
        modifier = Modifier.size(18.dp),
      )
      Text(
        message,
        modifier = Modifier.weight(1f).padding(horizontal = 10.dp),
        color = MaterialTheme.colorScheme.onSurface,
        style = MaterialTheme.typography.bodySmall,
      )
      if (onRetry != null) {
        TextButton(
          onClick = onRetry,
          contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp),
        ) {
          Text("Retry", color = error, style = MaterialTheme.typography.labelMedium)
        }
      }
    }
  }
}

@Composable
private fun HostRow(
  name: String,
  detail: String,
  status: Boolean?,
  onClick: (() -> Unit)? = null,
) {
  val rowModifier =
    if (onClick != null) Modifier.fillMaxWidth().clickable(onClick = onClick) else Modifier.fillMaxWidth()
  Surface(
    modifier = rowModifier,
    shape = RoundedCornerShape(14.dp),
    color = MaterialTheme.colorScheme.surfaceVariant,
  ) {
    Row(
      modifier = Modifier.padding(14.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      Box(
        Modifier
          .size(38.dp)
          .background(MaterialTheme.colorScheme.primaryContainer, CircleShape),
        contentAlignment = Alignment.Center,
      ) {
        Icon(
          Icons.Filled.Computer,
          contentDescription = null,
          tint = MaterialTheme.colorScheme.primary,
          modifier = Modifier.size(20.dp),
        )
      }
      Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
        Text(name, color = MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.titleSmall)
        Text(
          detail,
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          style = MaterialTheme.typography.bodySmall,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }
      StatusDot(
        when (status) {
          true -> OnlineGreen
          false -> OfflineRed
          null -> CheckingAmber
        }
      )
    }
  }
}

internal sealed interface LibraryDetailDestination {
  data class Album(val key: AlbumKey) : LibraryDetailDestination
  data class Artist(val name: String) : LibraryDetailDestination
  data class Playlist(val playlist: CatalogPlaylist) : LibraryDetailDestination
  data class Section(val kind: String, val title: String) : LibraryDetailDestination
}

private fun detailText(value: String): String =
  java.util.Base64.getUrlEncoder().withoutPadding()
    .encodeToString(value.toByteArray(Charsets.UTF_8))

private fun detailTextOrEmpty(raw: String): String? =
  runCatching {
    String(java.util.Base64.getUrlDecoder().decode(raw), Charsets.UTF_8)
  }.getOrNull()

internal fun encodeDetailDestination(destination: LibraryDetailDestination): String = when (destination) {
  is LibraryDetailDestination.Album -> listOf(
    "album",
    detailText(destination.key.title),
    detailText(destination.key.artist),
    detailText(destination.key.unknownTrack),
  ).joinToString("|")
  is LibraryDetailDestination.Artist -> "artist|" + detailText(destination.name)
  is LibraryDetailDestination.Playlist -> listOf(
    "playlist",
    detailText(destination.playlist.id),
    detailText(destination.playlist.name),
    detailText(destination.playlist.trackIds.joinToString("\u001f")),
    if (destination.playlist.smart) "1" else "0",
    if (destination.playlist.pinned) "1" else "0",
    detailText(destination.playlist.coverTrackId.orEmpty()),
    if (destination.playlist.localOnly) "1" else "0",
  ).joinToString("|")
  is LibraryDetailDestination.Section -> listOf(
    "section",
    detailText(destination.kind),
    detailText(destination.title),
  ).joinToString("|")
}

internal fun decodeDetailDestination(raw: String): LibraryDetailDestination? {
  val parts = raw.split('|')
  return when (parts.firstOrNull()) {
    "album" -> {
      if (parts.size != 4) return null
      val title = detailTextOrEmpty(parts[1]) ?: return null
      val artist = detailTextOrEmpty(parts[2]) ?: return null
      val unknown = detailTextOrEmpty(parts[3]) ?: return null
      LibraryDetailDestination.Album(AlbumKey(title, artist, unknown))
    }
    "artist" -> {
      if (parts.size != 2) return null
      detailTextOrEmpty(parts[1])?.let(LibraryDetailDestination::Artist)
    }
    "playlist" -> {
      if (parts.size != 8) return null
      val id = detailTextOrEmpty(parts[1]) ?: return null
      val name = detailTextOrEmpty(parts[2]) ?: return null
      val trackIds = detailTextOrEmpty(parts[3])
        ?.split('\u001f')
        ?.filter { it.isNotEmpty() }
        .orEmpty()
      LibraryDetailDestination.Playlist(
        CatalogPlaylist(
          id = id,
          name = name,
          trackIds = trackIds,
          smart = parts[4] == "1",
          pinned = parts[5] == "1",
          coverTrackId = detailTextOrEmpty(parts[6])?.takeIf { it.isNotEmpty() },
          localOnly = parts[7] == "1",
        ),
      )
    }
    "section" -> {
      if (parts.size != 3) return null
      val kind = detailTextOrEmpty(parts[1]) ?: return null
      val title = detailTextOrEmpty(parts[2]) ?: return null
      LibraryDetailDestination.Section(kind, title)
    }
    else -> null
  }
}

private val LibraryDetailsSaver =
  listSaver<androidx.compose.runtime.snapshots.SnapshotStateList<LibraryDetailDestination>, String>(
    save = { stack -> stack.map(::encodeDetailDestination) },
    restore = { saved ->
      androidx.compose.runtime.mutableStateListOf<LibraryDetailDestination>().apply {
        saved.mapNotNull(::decodeDetailDestination).forEach(::add)
      }
    },
  )

internal fun shouldOpenPlayerFromRequest(
  request: Int,
  handledRequest: Int,
  hasTrack: Boolean,
): Boolean = hasTrack && request > handledRequest

@Composable
internal fun LibraryScreen(
  state: ClientUiState.Connected,
  mode: RootMode,
  controller: MediaController?,
  displayName: String,
  showAlbumYear: Boolean = true,
  ignoreLeadingArtistArticles: Boolean = true,
  colourCodedLyrics: Boolean = true,
  detailDestinations: androidx.compose.runtime.snapshots.SnapshotStateList<LibraryDetailDestination>? = null,
  modifier: Modifier = Modifier,
  onModeChange: (RootMode) -> Unit = {},
  onBackToHome: () -> Unit = {},
  onRetryConnection: () -> Unit = {},
  offlineNotice: String = "",
  downloadStatus: DownloadStatus? = null,
  onCancelDownloads: () -> Unit = {},
  recent: List<CatalogTrack> = emptyList(),
  recentPlayTimes: Map<String, Long> = emptyMap(),
  recentCollections: List<RecentCollection> = emptyList(),
  onRecordCollection: (RecentCollection) -> Unit = {},
  playHistory: List<PlayEvent> = emptyList(),
  recentTrackPlays: Map<String, Int> = emptyMap(),
  artistPlayWindow: ArtistPlayWindow = ArtistPlayWindow.Month,
  onRecordPlay: (CatalogTrack) -> Unit = {},
  onPlayCompleted: (CatalogTrack, Long?) -> Unit = { _, _ -> },
  onPlaybackStarted: (CatalogTrack) -> Unit = {},
  onPlaybackHeartbeat: (CatalogTrack, Boolean, Long, Long, Long?) -> Unit = { _, _, _, _, _ -> },
  onPlaybackEnded: (CatalogTrack, String, Long, Long) -> Unit = { _, _, _, _ -> },
  mixContinue: Boolean = false,
  onToggleMixContinue: () -> Unit = {},
  onDetailOpenChange: (Boolean) -> Unit = {},
  openPlayerRequest: Int = 0,
  hiddenArtists: Set<String> = emptySet(),
  onSetArtistHidden: (String, Boolean) -> Unit = { _, _ -> },
  onRatingApplied: (String, Int?) -> Unit = { _, _ -> },
  onDownload: (CatalogTrack) -> Unit = {},
  onDownloadAlbum: (List<CatalogTrack>) -> Unit = {},
  onDownloadPlaylist: (List<CatalogTrack>) -> Unit = {},
  onRemoveLocal: (CatalogTrack) -> Unit = {},
) {
  val context = LocalContext.current
  val client = remember(context) {
    SyncClient { ConnectionStore(context).load()?.tlsPin }
  }
  val quickAddStore = remember(context) { PlaylistQuickAddStore(context) }
  var quickAddPlaylistId by rememberSaveable {
    mutableStateOf(quickAddStore.playlistId)
  }
  val quickAddPlaylist = remember(state.catalog.playlists, quickAddPlaylistId) {
    state.catalog.playlists.firstOrNull { playlist ->
      playlist.id == quickAddPlaylistId && !playlist.smart && !playlist.localOnly
    }
  }
  val playback = rememberPlaybackUi(controller)
  var fullPlayerOpen by rememberSaveable { mutableStateOf(false) }
  var pendingTrack by remember { mutableStateOf<CatalogTrack?>(null) }
  var playbackRequest by remember { mutableLongStateOf(0L) }
  var backgroundActive by remember { mutableStateOf(true) }
  LaunchedEffect(fullPlayerOpen) {
    if (fullPlayerOpen) {
      backgroundActive = false
    } else {
      // Let the dialog finish leaving before the covered fields restart.
      delay(180)
      backgroundActive = true
    }
  }
  var showQueue by rememberSaveable { mutableStateOf(false) }
  var contextTrack by remember { mutableStateOf<CatalogTrack?>(null) }
  var contextAlbum by remember { mutableStateOf<List<CatalogTrack>?>(null) }
  var contextArtist by remember { mutableStateOf<CatalogArtist?>(null) }
  var contextPlaylist by remember { mutableStateOf<CatalogPlaylist?>(null) }
  var infoTrack by remember { mutableStateOf<CatalogTrack?>(null) }
  var playlistSelection by remember { mutableStateOf<List<CatalogTrack>?>(null) }
  var playlistCreateTracks by remember { mutableStateOf<List<CatalogTrack>?>(null) }
  var playlistAddTarget by remember { mutableStateOf<CatalogPlaylist?>(null) }
  var playlistNotice by remember { mutableStateOf("") }
  val scope = rememberCoroutineScope()
  LaunchedEffect(playlistNotice) {
    if (playlistNotice.isNotBlank()) {
      delay(3500)
      playlistNotice = ""
    }
  }
  var quality by remember { mutableStateOf(StreamQuality.Original) }
  var waitingToPlay by remember { mutableStateOf<Triple<CatalogTrack, List<CatalogTrack>, Boolean>?>(null) }
  var sawNetworkOutage by remember { mutableStateOf(false) }
  val browseState = rememberSaveableStateHolder()
  val categories = remember { RootMode.entries.filter { it != RootMode.Home && it != RootMode.Search } }
  val categoryScroll = rememberLazyListState()
  LaunchedEffect(mode) {
    val index = categories.indexOf(mode)
    if (index >= 0) categoryScroll.animateScrollToItem(index)
  }
  val localDestinations = rememberSaveable(saver = LibraryDetailsSaver) {
    androidx.compose.runtime.mutableStateListOf<LibraryDetailDestination>()
  }
  val destinations = detailDestinations ?: localDestinations
  var previousMode by remember { mutableStateOf(mode) }
  var pendingArtist by remember { mutableStateOf<String?>(null) }
  var pendingAlbum by remember { mutableStateOf<List<CatalogTrack>?>(null) }
  val albumDetail = (destinations.lastOrNull() as? LibraryDetailDestination.Album)?.key?.let { key ->
    val tracks = state.catalog.tracks.filter { albumKey(it) == key }
    if (tracks.isEmpty()) null else albumOrder(tracks)
  }
  val artistDetail = (destinations.lastOrNull() as? LibraryDetailDestination.Artist)?.name
  val downloadedPlaylist = remember(state.catalog.tracks) {
    CatalogPlaylist(
      id = "downloaded-songs",
      name = "Downloaded songs",
      trackIds = state.catalog.tracks.filter { it.localUri != null }.map { it.id },
      localOnly = true,
    )
  }
  val playlistDetail = (destinations.lastOrNull() as? LibraryDetailDestination.Playlist)
    ?.playlist
    ?.let { opened ->
      if (opened.id == downloadedPlaylist.id) downloadedPlaylist
      else state.catalog.playlists.firstOrNull { it.id == opened.id } ?: opened
    }
  val sectionDetail = destinations.lastOrNull() as? LibraryDetailDestination.Section
  val detailVisible = albumDetail != null || artistDetail != null || playlistDetail != null || sectionDetail != null
  LaunchedEffect(detailVisible) { onDetailOpenChange(detailVisible) }
  val focusManager = LocalFocusManager.current
  val keyboardController = LocalSoftwareKeyboardController.current
  fun dismissBrowseInput() {
    focusManager.clearFocus(force = true)
    keyboardController?.hide()
  }
  fun openAlbum(tracks: List<CatalogTrack>) {
    dismissBrowseInput()
    tracks.firstOrNull()?.let { destinations.add(LibraryDetailDestination.Album(albumKey(it))) }
  }
  fun openArtist(name: String) {
    dismissBrowseInput()
    destinations.add(LibraryDetailDestination.Artist(name))
  }
  fun openPlaylist(playlist: CatalogPlaylist) {
    dismissBrowseInput()
    destinations.add(LibraryDetailDestination.Playlist(playlist))
  }
  // Changing root category leaves an open detail. Do not clear when this
  // composable re-enters after a connection refresh: the detail stack is
  // saved by the parent and must remain on the album/artist/playlist page.
  LaunchedEffect(mode) {
    if (mode != previousMode) {
      previousMode = mode
      if (pendingArtist == null && pendingAlbum == null) destinations.clear()
    }
  }
  fun openArtistFromPlayer(name: String) {
    pendingArtist = name
    pendingAlbum = null
    onModeChange(RootMode.Artists)
  }
  fun openAlbumFromPlayer(tracks: List<CatalogTrack>) {
    pendingAlbum = tracks
    pendingArtist = null
    onModeChange(RootMode.Albums)
  }
  fun goBack() {
    dismissBrowseInput()
    if (destinations.isNotEmpty()) destinations.removeAt(destinations.lastIndex)
  }
  val currentTrack = state.catalog.tracks.firstOrNull { it.id == playback.mediaId }
  LaunchedEffect(playback.mediaId, pendingTrack) {
    val pending = pendingTrack ?: return@LaunchedEffect
    if (playback.mediaId == pending.id) pendingTrack = null
  }
  var handledOpenPlayerRequest by remember { mutableIntStateOf(0) }
  LaunchedEffect(openPlayerRequest, currentTrack?.id) {
    // Consume each notification/deep-link request once. A later track change
    // must not replay an old request and pull the full player over the mini
    // player.
    if (shouldOpenPlayerFromRequest(openPlayerRequest, handledOpenPlayerRequest, currentTrack != null)) {
      handledOpenPlayerRequest = openPlayerRequest
      fullPlayerOpen = true
    }
  }

  // A quick tap is recent activity, not an official listen. The shared
  // reporter moves the play count only once 80% of the track has been heard.
  ReportPlayback(
    controller = controller,
    mediaId = playback.mediaId,
    track = currentTrack,
    onRecent = onRecordPlay,
    onCompleted = onPlayCompleted,
    onPresenceStart = onPlaybackStarted,
    onPresenceHeartbeat = onPlaybackHeartbeat,
    onPresenceEnd = onPlaybackEnded,
  )
  MixContinuationEffect(
    controller = controller,
    playback = playback,
    state = state,
    client = client,
    mixEnabled = mixContinue,
    queueReady = pendingTrack == null,
    toMediaItem = { mediaItem(client, state.host, it, quality) },
    onNotice = { playlistNotice = it },
  )
  val songs =
    remember(state.catalog.tracks) {
      state.catalog.tracks.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.title })
    }

  // Mode changes triggered elsewhere leave a detail unless a pending
  // destination is about to replace it. On first composition previousMode
  // equals mode, so a restored detail stack survives connection refreshes.
  LaunchedEffect(pendingArtist, pendingAlbum, mode) {
    val artist = pendingArtist
    val album = pendingAlbum
    when {
      artist != null && mode == RootMode.Artists -> {
        destinations.clear()
        destinations.add(LibraryDetailDestination.Artist(artist))
        pendingArtist = null
      }
      album != null && mode == RootMode.Albums -> {
        destinations.clear()
        album.firstOrNull()?.let { destinations.add(LibraryDetailDestination.Album(albumKey(it))) }
        pendingAlbum = null
      }
    }
  }
  val artistTracks =
    remember(artistDetail, state.catalog.tracks) {
      artistDetail?.let { name ->
        val key = catalogName(name)
        state.catalog.tracks.filter { track -> artistNames(track).any { catalogName(it) == key } }
      }.orEmpty()
    }

  fun recordAlbumPlayed(album: List<CatalogTrack>) {
    val first = album.firstOrNull() ?: return
    onRecordCollection(
      RecentCollection(
        host = "",
        kind = "album",
        id = albumKey(first).stableId,
        title = first.album.ifBlank { "Unknown album" },
        subtitle = displayAlbumArtist(first).ifBlank { "Unknown artist" },
        coverTrackId = first.id,
        trackIds = album.map { it.id },
        playedAt = System.currentTimeMillis(),
      ),
    )
  }
  fun recordPlaylistPlayed(playlist: CatalogPlaylist, queue: List<CatalogTrack>) {
    val cover = playlist.coverTrackId ?: queue.firstOrNull()?.id
    onRecordCollection(
      RecentCollection(
        host = "",
        kind = "playlist",
        id = playlist.id,
        title = playlist.name,
        subtitle = when {
          playlist.smart -> "Smart playlist"
          queue.size == 1 -> "1 song"
          else -> "${queue.size} songs"
        },
        coverTrackId = cover,
        trackIds = queue.map { it.id },
        playedAt = System.currentTimeMillis(),
      ),
    )
  }

  fun play(track: CatalogTrack, queue: List<CatalogTrack>, shuffle: Boolean = false) {
    if (state.connection != HostConnection.Online && track.localUri == null) { waitingToPlay = Triple(track, queue, shuffle); onRetryConnection(); return }
    val mediaController = controller ?: run { waitingToPlay = Triple(track, queue, shuffle); return }
    waitingToPlay = null
    val playable = if (state.connection != HostConnection.Offline) queue else queue.filter { it.localUri != null }
    if (playable.isEmpty()) return
    val index = playable.indexOfFirst { it.id == track.id }.coerceAtLeast(0)
    val request = ++playbackRequest
    // Show the selected track and its dock immediately; the queue and bounded
    // controller work must not hold the first player frame.
    pendingTrack = track
    fullPlayerOpen = true
    val fallback = albumArtworkFallbackId(track, state.catalog.tracks)
    scope.launch {
      prefetchArtwork(
        client, state.host, state.token, track.id, 256, track.localUri, fallback, context,
        state.catalog.artworkRevision,
      )
    }
    scope.launch {
      prefetchArtwork(
        client, state.host, state.token, track.id, 1536, track.localUri, fallback, context,
        state.catalog.artworkRevision,
      )
    }
    scope.launch {
      val items = withContext(Dispatchers.Default) {
        playable.map { mediaItem(client, state.host, it, quality) }
      }
      if (request != playbackRequest) return@launch
      mediaController.shuffleModeEnabled = shuffle
      // Selecting a row is an explicit play request even when the previous
      // transport was paused. Pause the old item before the queue swap so a
      // paused track cannot resume while the replacement media loads; playNow
      // starts only after the new queue is installed and prepared.
      mediaController.playWhenReady = false
      mediaController.setMediaItems(items, index, 0)
      mediaController.prepare()
      playNow(mediaController, context)
      mediaController.playWhenReady = true
    }
  }

  @androidx.annotation.OptIn(UnstableApi::class)
  fun playNext(track: CatalogTrack) {
    val player = controller ?: return
    val success = "\"${track.title}\" will play next."
    val failure = "Could not add \"${track.title}\" to Play Next."
    try {
      val item = mediaItem(client, state.host, track, quality)
      if (!player.shuffleModeEnabled) {
        // Shuffle off has a direct queue operation. Prefer it: it does not
        // depend on a custom session command being advertised to this
        // controller, which a reconnecting controller can briefly lack.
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
        playlistNotice = success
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
          if (result?.resultCode == SessionResult.RESULT_SUCCESS) {
            playlistNotice = success
          } else {
            Log.e(
              "EternalPlayback",
              "Play Next command rejected for ${track.id}: ${result?.resultCode ?: "no result"}",
            )
            playlistNotice = failure
          }
        },
        ContextCompat.getMainExecutor(context),
      )
    } catch (error: Exception) {
      // A malformed queue item or a controller that is between connections
      // must not take the whole player down.
      Log.e("EternalPlayback", "Play Next request failed for ${track.id}", error)
      playlistNotice = failure
    }
  }

  fun addToQueue(tracks: List<CatalogTrack>) {
    val player = controller ?: return
    player.addMediaItems(tracks.map { mediaItem(client, state.host, it, quality) })
    playlistNotice = if (tracks.size == 1) "Added to queue." else "Added ${tracks.size} songs to queue."
  }

  fun saveToPlaylist(playlist: CatalogPlaylist, tracks: List<CatalogTrack>) {
    scope.launch {
      val error = runCatching {
        withContext(Dispatchers.IO) {
          client.addTracksToPlaylist(state.host, state.token, playlist.id, tracks.map { it.id })
        }
      }.exceptionOrNull()
      playlistNotice = error?.message ?: playlistAddNotice(playlist, tracks)
      if (error == null) {
        quickAddStore.remember(playlist.id, playlist.name)
        quickAddPlaylistId = playlist.id
        delay(350)
        onRetryConnection()
      }
    }
  }

  fun createPlaylist(name: String, tracks: List<CatalogTrack>) {
    scope.launch {
      val error = runCatching {
        withContext(Dispatchers.IO) {
          client.createPlaylist(state.host, state.token, name, tracks.map { it.id })
        }
      }.exceptionOrNull()
      playlistNotice = error?.message ?: "Created \"$name\" on the desktop."
      if (error == null) {
        delay(350)
        onRetryConnection()
      }
    }
  }

  LaunchedEffect(state.connection, controller) {
    if (state.connection == HostConnection.Offline) sawNetworkOutage = true
    if (state.connection == HostConnection.Online && controller != null) {
      val pending = waitingToPlay
      if (pending != null) {
        waitingToPlay = null
        play(pending.first, pending.second, pending.third)
      } else if (sawNetworkOutage && controller.playWhenReady &&
        controller.playerError?.errorCode in setOf(2000, 2001, 2002, 2004)) {
        controller.prepare(); playNow(controller, context)
      }
      sawNetworkOutage = false
    }
  }

  fun changeQuality(next: StreamQuality) {
    if (next == quality) return
    val mediaController = controller ?: return
    val current = currentTrack ?: return
    if (current.localUri != null) return
    // Read the live session queue so cleared entries cannot return on quality changes.
    val tracksById = state.catalog.tracks.associateBy { it.id }
    val queue = (0 until mediaController.mediaItemCount).mapNotNull {
      tracksById[mediaController.getMediaItemAt(it).mediaId]
    }
    if (queue.isEmpty()) return
    val index = queue.indexOfFirst { it.id == current.id }.coerceAtLeast(0)
    val position = playback.positionMs
    val wasPlaying = playback.isPlaying
    quality = next
    mediaController.setMediaItems(
      queue.map { mediaItem(client, state.host, it, next) },
      index,
      position,
    )
    mediaController.prepare()
    if (wasPlaying) playNow(mediaController, context)
  }

  BackHandler(enabled = !fullPlayerOpen && detailVisible) {
    goBack()
  }
  BackHandler(enabled = !fullPlayerOpen && !detailVisible && mode != RootMode.Home) {
    dismissBrowseInput()
    onBackToHome()
  }
  val topStatus: TopStatus? = playback.error?.let { TopStatus.Message(it, StatusTone.Error) }
    ?: downloadStatus?.let { TopStatus.Download(it) }
    ?: if (controller == null) {
      TopStatus.Message("Starting the player service\u2026", StatusTone.Info)
    } else {
      null
    }
    ?: waitingToPlay?.let { TopStatus.Message("Waiting to start ${it.first.title}.", StatusTone.Info) }
    ?: offlineNotice.takeIf { it.isNotBlank() }?.let { TopStatus.Message(it, statusToneFor(it)) }
    ?: playlistNotice.takeIf { it.isNotBlank() }?.let { TopStatus.Message(it, statusToneFor(it)) }
  Box(modifier) {
    // Keep the theme field behind the library so it can pause while the full
    // player covers it; otherwise three lava fields compete during a transition.
    EternalThemeLavaBackground(active = backgroundActive)
    Column(Modifier.fillMaxSize()) {
      if (mode != RootMode.Home && mode != RootMode.Search && destinations.isEmpty()) {
        LazyRow(Modifier.fillMaxWidth().padding(horizontal = 16.dp), state = categoryScroll, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
          items(categories) { category ->
            FilterChip(selected = mode == category, onClick = { onModeChange(category) }, label = { Text(category.label) })
          }
        }
      }

      val detail = albumDetail
      val artist = artistDetail
      val playlist = playlistDetail
      val section = sectionDetail
      val pageKey = when {
        playlist != null -> "${state.host}:playlist:${playlist.id}"
        detail != null -> "${state.host}:album:${detail.firstOrNull()?.let(::albumKey)?.stableId}"
        artist != null -> "${state.host}:artist:${catalogName(artist)}"
        section != null -> "${state.host}:section:${section.kind}"
        else -> "${state.host}:root:${mode.name}"
      }
      val categorySwipe = if (mode in categories && destinations.isEmpty()) {
        rememberHorizontalNavigationSwipe(
          onPrevious = { categories.getOrNull(categories.indexOf(mode) - 1)?.let(onModeChange) },
          onNext = { categories.getOrNull(categories.indexOf(mode) + 1)?.let(onModeChange) },
          tag = "library-category-swipe",
        )
      } else Modifier
      Column(Modifier.weight(1f).fillMaxWidth().then(categorySwipe).testTag("library-category-content")) {
      browseState.SaveableStateProvider(pageKey) {
      if (playlist != null) {
        val byId = remember(playlist, state.catalog.tracks) {
          state.catalog.tracks.associateBy { it.id }
        }
        PlaylistDetail(
          playlist = playlist,
          tracks = playlist.trackIds.mapNotNull(byId::get),
          client = client,
          host = state.host,
          token = state.token,
          currentId = playback.mediaId,
          onBack = ::goBack,
          onPlay = { track, queue ->
            recordPlaylistPlayed(playlist, queue)
            play(track, queue)
          },
          onShuffle = { queue ->
            recordPlaylistPlayed(playlist, queue)
            queue.randomOrNull()?.let { play(it, queue, true) }
          },
          onContext = { contextTrack = it },
          onAddSongs = { playlistAddTarget = playlist },
          onDownload = if (state.connection != HostConnection.Offline && !playlist.localOnly) {
            { onDownloadPlaylist(playlist.trackIds.mapNotNull(byId::get)) }
          } else null,
          modifier = Modifier.weight(1f),
        )
      } else if (detail != null) {
        AlbumDetail(
          album = detail,
          client = client,
          host = state.host,
          token = state.token,
          currentId = playback.mediaId,
          onBack = ::goBack,
          onShuffle = { queue ->
            recordAlbumPlayed(queue)
            queue.randomOrNull()?.let { play(it, queue, true) }
          },
          onOpenArtist = ::openArtist,
          onPlay = { track, queue ->
            recordAlbumPlayed(queue)
            play(track, queue)
          },
          onContext = { contextTrack = it },
          onAlbumContext = { contextAlbum = it },
          showAlbumYear = showAlbumYear,
          modifier = Modifier.weight(1f),
        )
      } else if (section != null) {
        val nowMs = remember(state.catalog.tracks, playHistory, recentTrackPlays) {
          System.currentTimeMillis()
        }
        val sectionTracks = remember(
          section, state.catalog.tracks, playHistory, recentTrackPlays,
          artistPlayWindow, state.identity, nowMs,
        ) {
          val fresh = newReleaseHighlightAlbums(
            state.catalog.tracks,
            nowMs,
            limit = Int.MAX_VALUE,
          )
          when (section.kind) {
            "new-releases" -> fresh.flatten()
            "popular-albums" -> popularAlbums(
              tracks = state.catalog.tracks,
              exclude = fresh,
              limit = Int.MAX_VALUE,
              playHistory = playHistory,
              host = state.identity,
              window = artistPlayWindow,
              now = nowMs,
              recentTrackPlays = recentTrackPlays,
            ).flatten()
            else -> emptyList()
          }
        }
        Column(Modifier.weight(1f).fillMaxWidth()) {
          Row(
            Modifier.fillMaxWidth().padding(start = 4.dp, top = 6.dp, end = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
          ) {
            IconButton(onClick = ::goBack) {
              Icon(Icons.Filled.ArrowBack, contentDescription = "Back")
            }
            Text(
              section.title,
              style = MaterialTheme.typography.titleLarge,
              color = MaterialTheme.colorScheme.onSurface,
              modifier = Modifier.padding(start = 4.dp),
            )
          }
          AlbumLibrary(
            sectionTracks,
            client, state.host, state.token,
            onOpen = ::openAlbum,
            modifier = Modifier.weight(1f),
            onContext = { contextAlbum = it },
            contextMenuOpen = contextAlbum != null,
            ignoreLeadingArtistArticles = ignoreLeadingArtistArticles,
          )
        }
      } else if (artist != null) {
        val artistName = catalogArtists(state.catalog.tracks).firstOrNull { it.key == catalogName(artist) }?.name
          ?: artist.ifBlank { "Unknown artist" }
        val artistKey = catalogName(artistName)
        ArtistDetail(
          artist = artistName,
          tracks = artistTracks,
          creditedTracks = state.catalog.tracks.filter { track ->
            artistNames(track).none { catalogName(it) == artistKey } &&
              displayArtistNames(track).any { catalogName(it) == artistKey }
          },
          knownArtistKeys = state.catalog.tracks.flatMap { track -> artistNames(track) + displayArtistNames(track) }.map { catalogName(it) }.toSet(),
          client = client,
          host = state.host,
          token = state.token,
          currentId = playback.mediaId,
          onBack = ::goBack,
          onOpenAlbum = { group -> openAlbum(state.catalog.tracks.filter { albumKey(it) == albumKey(group.first()) }) },
          onShuffle = { queue -> queue.randomOrNull()?.let { play(it, queue, true) } },
          onPlay = { track, queue -> play(track, queue) },
          onOpenArtist = ::openArtist,
          onContext = { contextTrack = it },
          onAlbumContext = { contextAlbum = it },
          contextMenuOpen = contextTrack != null || contextAlbum != null,
          libraryTracks = state.catalog.tracks,
          modifier = Modifier.weight(1f),
        )
      } else {
        when (mode) {
          RootMode.Home ->
            HomeView(
              state = state,
              client = client,
              displayName = displayName,
              onPlayQueue = { queue -> queue.firstOrNull()?.let { play(it, queue) } },
              onOpenAlbum = ::openAlbum,
              onOpenArtist = ::openArtist,
              onOpenAlbums = { onModeChange(RootMode.Albums) },
              onOpenArtists = { onModeChange(RootMode.Artists) },
              onOpenNewReleases = {
                destinations.add(LibraryDetailDestination.Section("new-releases", "New releases"))
              },
              onOpenPopularAlbums = {
                destinations.add(LibraryDetailDestination.Section("popular-albums", "Popular albums"))
              },
              onShuffleLibrary = {
                val playable = if (state.connection != HostConnection.Offline) state.catalog.tracks
                  else state.catalog.tracks.filter { it.localUri != null }
                playable.randomOrNull()?.let { play(it, playable, shuffle = true) }
              },
              onShuffleTracks = { queue ->
                val playable = if (state.connection != HostConnection.Offline) queue
                  else queue.filter { it.localUri != null }
                playable.randomOrNull()?.let { play(it, playable, shuffle = true) }
              },
              recent = recent,
              recentPlayTimes = recentPlayTimes,
              recentCollections = recentCollections,
              onOpenPlaylist = ::openPlaylist,
              playHistory = playHistory,
              recentTrackPlays = recentTrackPlays,
              artistPlayWindow = artistPlayWindow,
              onPlayRecent = { track, queue -> play(track, queue) },
              onSaveToPlaylist = { playlistSelection = it },
              onCreatePlaylist = { playlistCreateTracks = it },
              onDownload = onDownload,
              onDownloadAlbum = onDownloadAlbum,
              onRemoveLocal = onRemoveLocal,
              hiddenArtists = hiddenArtists,
              ignoreLeadingArtistArticles = ignoreLeadingArtistArticles,
              modifier = Modifier.weight(1f),
            )
          RootMode.Search -> GlobalSearchView(songs, client, state.host, state.token,
            onOpenAlbum = ::openAlbum, onOpenArtist = ::openArtist,
            onSelect = { track, queue -> play(track, queue) }, modifier = Modifier.weight(1f),
            ignoreLeadingArtistArticles = ignoreLeadingArtistArticles)
          RootMode.Songs ->
            SongsView(
              client = client,
              host = state.host,
              token = state.token,
              tracks = songs,
              currentId = playback.mediaId,
              onSelect = { track, queue -> play(track, queue) },
              modifier = Modifier.weight(1f),
              offline = state.connection != HostConnection.Online,
              contextMenuOpen = contextTrack != null,
              onContext = { contextTrack = it },
            )
          RootMode.Albums -> AlbumLibrary(state.catalog.tracks, client, state.host, state.token,
            onOpen = ::openAlbum, modifier = Modifier.weight(1f),
            onContext = { contextAlbum = it }, contextMenuOpen = contextAlbum != null,
            ignoreLeadingArtistArticles = ignoreLeadingArtistArticles)
          RootMode.Artists -> ArtistLibrary(state.catalog.tracks, client, state.host, state.token,
            onOpen = ::openArtist, modifier = Modifier.weight(1f),
            onContext = { contextArtist = it }, hiddenArtists = hiddenArtists,
            contextMenuOpen = contextArtist != null,
            ignoreLeadingArtistArticles = ignoreLeadingArtistArticles)
          RootMode.Genres ->
            EmptyLibrary("Genres are not shared by the desktop yet.", Modifier.weight(1f))
          RootMode.Playlists ->
            PlaylistLibrary(
              playlists = orderedPlaylists(listOf(downloadedPlaylist) + state.catalog.playlists),
              tracks = state.catalog.tracks,
              onOpen = ::openPlaylist,
              onCreate = { playlistCreateTracks = emptyList() },
              onContext = { contextPlaylist = it },
              modifier = Modifier.weight(1f),
            )
        }
      }
      }
      }
      val track = currentTrack
      if (track != null) {
        MiniPlayer(
          client = client,
          host = state.host,
          token = state.token,
          track = track,
          albumArtworkTrackId = albumArtworkFallbackId(track, state.catalog.tracks),
          playback = playback,
          onExpand = { fullPlayerOpen = true },
          onTogglePlay = { if (playback.isPlaying) controller?.pause() else playOrRetry(controller, context) },
          onPrevious = { controller.previousOrRestart() },
          onSwipePrevious = { controller?.seekToPreviousMediaItem() },
          onNext = { controller?.seekToNextMediaItem() },
          onOpenArtist = { name -> openArtistFromPlayer(name) },
          lavaActive = backgroundActive,
          artworkRevision = state.catalog.artworkRevision,
        )
      }
    }
    topStatus?.let { status ->
      val bannerModifier = Modifier
        .align(Alignment.TopCenter)
        .padding(horizontal = 12.dp, vertical = 8.dp)
        .testTag("top-status-banner")
      when (status) {
        is TopStatus.Download -> DownloadStatusCard(status.status, onCancelDownloads, bannerModifier)
        is TopStatus.Message -> StatusMessageCard(status.text, status.tone, bannerModifier)
      }
    }
  }

  val playingTrack = currentTrack ?: pendingTrack
  if (fullPlayerOpen && playingTrack != null) {
    val playerPlayback = if (pendingTrack != null && pendingTrack?.id != currentTrack?.id) {
      playback.copy(
        mediaId = pendingTrack?.id,
        positionMs = 0,
        durationMs = pendingTrack?.durationMs ?: 0,
        isPlaying = false,
        isBuffering = true,
        hasPrevious = false,
        hasNext = false,
      )
    } else {
      playback
    }
    var playerVisible by remember { mutableStateOf(false) }
    var closing by remember { mutableStateOf(false) }
    var playerSettled by remember { mutableStateOf(false) }
    fun requestClose() {
      closing = true
      playerVisible = false
      playerSettled = false
    }
    LaunchedEffect(Unit) { playerVisible = true }
    LaunchedEffect(playerVisible, closing) {
      if (playerVisible && !closing) {
        // Start the field almost immediately. The old 420 ms delay left the
        // exposed page and static surface visible for most of the slide.
        delay(80)
        playerSettled = true
      } else {
        playerSettled = false
      }
    }
    LaunchedEffect(closing) {
      if (closing) {
        delay(300)
        fullPlayerOpen = false
        showQueue = false
      }
    }
    Dialog(
      onDismissRequest = { requestClose() },
      properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
      val dialogView = LocalView.current
      SideEffect {
        (dialogView.parent as? DialogWindowProvider)?.window?.apply {
          setBackgroundDrawable(ColorDrawable(AndroidColor.TRANSPARENT))
          setDimAmount(0f)
          clearFlags(android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND)
          // The Compose slide is the only transition; the platform's default
          // dialog animation would fade the window underneath it.
          setWindowAnimations(0)
        }
      }
      KeepPlayerAwake(
        fullPlayerVisible = fullPlayerOpen && playerVisible && !closing,
        landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE,
        playing = playerPlayback.isPlaying,
      )
      Box(Modifier.fillMaxSize()) {
        // Keep the dialog window transparent so pulling the player down reveals
        // the live library instead of a black backing surface. The player has
        // its own full-size background and clips its blurred artwork to its
        // bounds, so nothing spills above the panel while it moves.
        AnimatedVisibility(
          visible = playerVisible,
          enter = slideInVertically(animationSpec = tween(360)) { it } + fadeIn(tween(220)),
          exit = slideOutVertically(animationSpec = tween(280)) { it } + fadeOut(tween(180)),
          modifier = Modifier.fillMaxSize(),
        ) {
          FullPlayer(
            state = state,
            client = client,
            controller = controller,
            playback = playerPlayback,
            track = playingTrack,
            preparing = pendingTrack != null,
            deviceName = outputDeviceName(LocalContext.current),
            showAlbumYear = showAlbumYear,
            colourCodedLyrics = colourCodedLyrics,
            quality = quality,
            downloadStatus = downloadStatus,
            onQualityChange = ::changeQuality,
            showQueue = showQueue,
            onShowQueue = { showQueue = true },
            onDismissQueue = { showQueue = false },
            mixEnabled = mixContinue,
            onToggleMix = onToggleMixContinue,
            onOpenArtist = { artistName ->
              if (artistName.isNotBlank()) {
                fullPlayerOpen = false
                showQueue = false
                openArtistFromPlayer(artistName)
              }
            },
            onOpenAlbum = {
              val albumTracks = state.catalog.tracks.filter { albumKey(it) == albumKey(playingTrack) }
              if (albumTracks.isNotEmpty()) {
                fullPlayerOpen = false
                showQueue = false
                openAlbumFromPlayer(albumTracks)
              }
            },
            onSaveToPlaylist = {
              // The picker is a modal sheet above the full-player dialog. Keep
              // the player open so saving a song does not silently collapse it
              // into the mini-player.
              showQueue = false
              playlistSelection = listOf(playingTrack)
            },
            onCreatePlaylist = {
              showQueue = false
              playlistCreateTracks = listOf(playingTrack)
            },
            onPlayNext = { playNext(playingTrack) },
            onAddToQueue = { addToQueue(listOf(playingTrack)) },
            onDownload = if (state.connection != HostConnection.Offline && playingTrack.localUri == null) {
              { onDownload(playingTrack) }
            } else null,
            onRemoveLocal = if (playingTrack.localUri != null) {
              { onRemoveLocal(playingTrack) }
            } else null,
            onRatingApplied = onRatingApplied,
            onClose = { requestClose() },
            lavaPaused = !playerSettled,
          )
        }
      }
    }
  }

  contextTrack?.let { track ->
    val albumTracks = state.catalog.tracks.filter { albumKey(it) == albumKey(track) }
    val artist = primaryArtistName(track)
    TrackContextSheet(
      track = track,
      onDismiss = { contextTrack = null },
      onPlay = { play(track, songs) },
      onPlayNext = { playNext(track) },
      onAddToQueue = { addToQueue(listOf(track)) },
      quickPlaylistName = quickAddPlaylist?.name,
      onQuickAddToPlaylist = quickAddPlaylist?.let { playlist ->
        { saveToPlaylist(playlist, listOf(track)) }
      },
      onSaveToPlaylist = { playlistSelection = listOf(track) },
      onCreatePlaylist = { playlistCreateTracks = listOf(track) },
      onOpenArtist = if (artist.isNotBlank()) ({ fullPlayerOpen = false; openArtistFromPlayer(artist) }) else null,
      onOpenArtists = displayArtistNames(track).distinctBy { it.lowercase() }.map { name ->
        name to {
          fullPlayerOpen = false
          openArtistFromPlayer(name)
        }
      },
      onOpenAlbum = if (albumTracks.isNotEmpty()) ({
        fullPlayerOpen = false
        openAlbumFromPlayer(albumTracks)
      }) else null,
      onDownload = if (track.localUri == null && state.connection != HostConnection.Offline) {
        {
          contextTrack = null
          onDownload(track)
        }
      } else null,
      onRemoveLocal = if (track.localUri != null) {
        {
          contextTrack = null
          onRemoveLocal(track)
        }
      } else null,
      onInfo = { infoTrack = track },
    )
  }
  contextAlbum?.let { album ->
    val first = album.firstOrNull()
    AlbumContextSheet(
      album = album,
      onDismiss = { contextAlbum = null },
      onPlay = { first?.let { recordAlbumPlayed(album); play(it, album) } },
      onShuffle = { album.shuffled().firstOrNull()?.let { recordAlbumPlayed(album); play(it, album, true) } },
      onAddToQueue = { addToQueue(album) },
      quickPlaylistName = quickAddPlaylist?.name,
      onQuickAddToPlaylist = quickAddPlaylist?.let { playlist ->
        { saveToPlaylist(playlist, album) }
      },
      onSaveToPlaylist = { playlistSelection = album },
      onCreatePlaylist = { playlistCreateTracks = album },
      onOpenArtist = first?.let {
        val name = it.artist.ifBlank { it.albumArtist }
        if (name.isNotBlank()) ({ openArtistFromPlayer(name) }) else null
      },
      onOpenArtists = first?.let { t ->
        val names = displayArtistNames(t).ifEmpty { splitArtistNames(t.albumArtist.ifBlank { t.artist }) }
        names.distinctBy { it.lowercase() }.map { name -> name to { openArtistFromPlayer(name) } }
      } ?: emptyList(),
      onDownload = if (album.any { it.localUri == null } && state.connection != HostConnection.Offline) {
        { contextAlbum = null; onDownloadAlbum(album) }
      } else null,
    )
  }
  contextArtist?.let { artist ->
    ArtistContextSheet(
      artist = artist,
      onDismiss = { contextArtist = null },
      onPlay = { artist.tracks.firstOrNull()?.let { play(it, artist.tracks) } },
      onShuffle = { artist.tracks.shuffled().firstOrNull()?.let { play(it, artist.tracks, true) } },
      onAddToQueue = { addToQueue(artist.tracks) },
      onSaveToPlaylist = { playlistSelection = artist.tracks },
      onCreatePlaylist = { playlistCreateTracks = artist.tracks },
      onHide = {
        onSetArtistHidden(artist.name, true)
        playlistNotice = "${artist.name} hidden from the artist list."
      },
    )
  }
  contextPlaylist?.let { playlist ->
    val byId = state.catalog.tracks.associateBy { it.id }
    val tracks = playlist.trackIds.mapNotNull(byId::get)
    PlaylistContextSheet(
      playlist = playlist,
      onDismiss = { contextPlaylist = null },
      onPlay = { tracks.firstOrNull()?.let { recordPlaylistPlayed(playlist, tracks); play(it, tracks) } },
      onShuffle = { tracks.shuffled().firstOrNull()?.let { recordPlaylistPlayed(playlist, tracks); play(it, tracks, true) } },
      onAddToQueue = { addToQueue(tracks) },
      onAddSongs = {
        contextPlaylist = null
        playlistAddTarget = playlist
      },
      onDownload = if (tracks.any { it.localUri == null } && state.connection != HostConnection.Offline) {
        {
          contextPlaylist = null
          onDownloadPlaylist(tracks)
        }
      } else null,
    )
  }
  playlistSelection?.let { tracks ->
    PlaylistPickerSheet(
      playlists = orderedPlaylists(state.catalog.playlists),
      onDismiss = { playlistSelection = null },
      onCreateNew = {
        playlistCreateTracks = tracks
        playlistSelection = null
      },
      onSelect = { playlist ->
        playlistSelection = null
        saveToPlaylist(playlist, tracks)
      },
    )
  }
  playlistCreateTracks?.let { tracks ->
    CreatePlaylistDialog(
      trackCount = tracks.size,
      onDismiss = { playlistCreateTracks = null },
      onCreate = { name ->
        playlistCreateTracks = null
        createPlaylist(name, tracks)
      },
    )
  }
  playlistAddTarget?.let { playlist ->
    AddSongsToPlaylistSheet(
      playlist = playlist,
      tracks = songs,
      client = client,
      host = state.host,
      token = state.token,
      onDismiss = { playlistAddTarget = null },
      onAdd = { tracks ->
        playlistAddTarget = null
        saveToPlaylist(playlist, tracks)
      },
    )
  }
  infoTrack?.let {
    TrackInfoSheet(
      it,
      onDismiss = { infoTrack = null },
      onOpenArtist = { name ->
        infoTrack = null
        openArtistFromPlayer(name)
      },
    )
  }
}

/** Wording for a playlist add when the client already knows the membership. */
internal fun playlistAddNotice(playlist: CatalogPlaylist, tracks: List<CatalogTrack>): String {
  val existing = playlist.trackIds.toHashSet()
  val requested = tracks.distinctBy { it.id }
  val skipped = requested.count { it.id in existing }
  val added = requested.size - skipped
  val songs = if (added == 1) "song" else "songs"
  val duplicates = if (skipped == 1) "duplicate" else "duplicates"
  return when {
    added == 0 && skipped == 1 -> "Already in ${playlist.name}; duplicate skipped."
    added == 0 -> "All $skipped songs are already in ${playlist.name}."
    skipped == 0 && added == 1 -> "Added to ${playlist.name}."
    skipped == 0 -> "Added $added $songs to ${playlist.name}."
    else -> "Added $added $songs to ${playlist.name}; $skipped $duplicates skipped."
  }
}

private fun isCallAudioActive(context: Context): Boolean {
  val audio = context.getSystemService(AudioManager::class.java) ?: return false
  return audio.mode == AudioManager.MODE_IN_CALL ||
    audio.mode == AudioManager.MODE_IN_COMMUNICATION
}

private fun playNow(controller: MediaController, context: Context) {
  if (isCallAudioActive(context)) {
    controller.sendCustomCommand(PlaybackService.PLAY_DURING_CALL, Bundle.EMPTY)
  } else {
    controller.play()
  }
}

private fun playOrRetry(controller: MediaController?, context: Context) {
  controller ?: return
  if (controller.playerError != null) controller.prepare()
  playNow(controller, context)
}

internal fun albumArtworkFallbackId(track: CatalogTrack, tracks: List<CatalogTrack>): String? {
  val key = albumKey(track)
  val siblings = tracks.filter { candidate ->
    candidate.id != track.id && albumKey(candidate) == key
  }
  // Prefer a sibling whose downloaded artwork is already cached; otherwise
  // let the caller try any sibling's host artwork. This also lets a local
  // download borrow the cover from another track on the same album.
  return siblings.firstOrNull { !it.localArtworkUri.isNullOrBlank() }?.id
    ?: siblings.firstOrNull()?.id
}

@Composable
internal fun MiniPlayer(
  client: SyncClient,
  host: String,
  token: String,
  track: CatalogTrack,
  albumArtworkTrackId: String? = null,
  playback: PlaybackUi,
  onExpand: () -> Unit,
  onTogglePlay: () -> Unit,
  onPrevious: () -> Unit,
  onSwipePrevious: () -> Unit = onPrevious,
  onNext: () -> Unit,
  onOpenArtist: (String) -> Unit,
  lavaActive: Boolean = true,
  artworkRevision: Long = 0L,
) {
  var expandDrag by remember { mutableFloatStateOf(0f) }
  val lavaTier = rememberPhoneLavaTier()
  val expandThreshold = with(LocalDensity.current) { 40.dp.toPx() }
  val art = rememberArtwork(client, host, token, track.id, 256, track.localUri, albumArtworkTrackId)
  val palette = rememberArtworkPalette(
    art,
    "${albumKey(track).stableId}|$artworkRevision",
  )
  val background = MaterialTheme.colorScheme.background
  val themePrimary = MaterialTheme.colorScheme.primary
  val miniSurface = remember(palette, background) { playerSurface(palette?.muted, background) }
  val vibrant = remember(palette, miniSurface) { playerBackdrop(palette?.vibrant, miniSurface) }
  val muted = remember(palette, miniSurface) { playerBackdrop(palette?.muted, miniSurface) }
  val accent = remember(palette, miniSurface, themePrimary) {
    readableAccent(
      palette?.vibrant?.blend(Color.White, 0.55f) ?: themePrimary,
      miniSurface,
    )
  }
  val miniInk = remember(miniSurface) { playerInk(miniSurface) }
  val miniSecondary = remember(miniSurface) {
    readableAccent(miniSurface.blend(Color.White, 0.88f), miniSurface, minimum = 6f)
  }
  val miniAccent = remember(accent, miniSurface) { readableAccent(accent, miniSurface, minimum = 5f) }
  val miniScrim = remember(palette, vibrant, muted, accent, miniSurface, miniInk) {
    maxOf(
      0.12f,
      phoneLavaScrimAlpha(
        palette?.colors.orEmpty().take(8),
        palette?.neutral,
        vibrant,
        muted,
        accent,
        miniSurface,
        miniInk,
      ),
    )
  }
  val horizontalSwipe = rememberHorizontalNavigationSwipe(
    onPrevious = onSwipePrevious,
    onNext = onNext,
    tag = "mini-player-swipe",
  )
  Surface(
    modifier = Modifier
      .fillMaxWidth()
      .testTag("mini-player-track-swipe")
      .then(horizontalSwipe)
      .pointerInput(expandThreshold) {
        detectVerticalDragGestures(
          onDragStart = { expandDrag = 0f },
          onVerticalDrag = { change, amount ->
            expandDrag += amount
            change.consume()
          },
          onDragEnd = {
            if (expandDrag <= -expandThreshold) onExpand()
            expandDrag = 0f
          },
          onDragCancel = { expandDrag = 0f },
        )
      }
      .clickable(onClick = onExpand),
    color = Color.Transparent,
  ) {
    Box(Modifier.fillMaxWidth()) {
      if (art != null) {
        Image(
          bitmap = art,
          contentDescription = null,
          contentScale = ContentScale.Crop,
          modifier = Modifier.matchParentSize().blur(32.dp).alpha(0.34f),
        )
      }
      Box(Modifier.matchParentSize()) {
        PhoneLavaBackground(
          vibrant = vibrant,
          muted = muted,
          accent = accent,
          background = miniSurface,
          active = playback.isPlaying && lavaActive,
          colors = palette?.colors.orEmpty().take(8),
          neutral = palette?.neutral,
          renderWidth = lavaTier.width,
          renderHeight = (lavaTier.width * 3 / 16).coerceAtLeast(96),
          targetFps = lavaTier.fps,
          detail = 1f,
        )
      }
      Box(
        Modifier.matchParentSize().background(miniSurface.copy(alpha = miniScrim)),
      )
    Column(Modifier.fillMaxWidth()) {
      Row(
        modifier =
          Modifier.fillMaxWidth()
            .clickable(onClick = onExpand)
            .padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        TrackArtwork(
          client, host, token, track.id, 64.dp,
          modifier = Modifier.testTag("mini-player-artwork"),
          localUri = track.localUri,
          fallbackTrackId = albumArtworkTrackId,
        )
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
          Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
              trackDisplayTitle(track, LocalAlternateTitleMode.current),
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
              color = miniInk,
              style = MaterialTheme.typography.bodyLarge,
              modifier = Modifier.weight(1f, fill = false),
            )
            if (isExplicit(track)) {
              ExplicitBadge(
                modifier = Modifier.padding(start = 4.dp),
                size = 14.dp,
                tint = miniAccent,
              )
            }
          }
          val album = track.album.trim()
          val hasArtist = track.artistCredits.credits.isNotEmpty() || displayArtist(track).isNotBlank()
          if (hasArtist) {
            Text(
              displayArtist(track),
              style = MaterialTheme.typography.bodySmall,
              color = miniAccent,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
              modifier = Modifier.fillMaxWidth(),
            )
          }
          if (album.isNotBlank()) {
            Text(
              album,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
              color = miniSecondary,
              style = MaterialTheme.typography.bodySmall,
              modifier = Modifier.fillMaxWidth().padding(top = 1.dp),
            )
          }
        }
        IconButton(onClick = onPrevious, modifier = Modifier.size(48.dp)) {
          Icon(Icons.Filled.SkipPrevious, contentDescription = "Previous", tint = miniInk, modifier = Modifier.size(22.dp))
        }
        IconButton(onClick = onTogglePlay, modifier = Modifier.size(48.dp)) {
          Icon(
            if (playback.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
            contentDescription = if (playback.isPlaying) "Pause" else "Play",
            tint = miniInk,
            modifier = Modifier.size(24.dp),
          )
        }
        IconButton(onClick = onNext, modifier = Modifier.size(48.dp)) {
          Icon(Icons.Filled.SkipNext, contentDescription = "Next", tint = miniInk, modifier = Modifier.size(22.dp))
        }
        IconButton(onClick = onExpand, modifier = Modifier.size(48.dp)) {
          Icon(Icons.Filled.KeyboardArrowUp, contentDescription = "Expand player", tint = miniInk, modifier = Modifier.size(22.dp))
        }
      }
      val fraction =
        if (playback.durationMs > 0) {
          (playback.positionMs.toFloat() / playback.durationMs).coerceIn(0f, 1f)
        } else {
          0f
        }
      Box(
        Modifier.fillMaxWidth().height(2.dp)
          .background(miniSecondary.copy(alpha = 0.2f))
      ) {
        Box(
          Modifier.fillMaxWidth(fraction).fillMaxHeight()
            .background(miniAccent)
        )
      }
    }
    }
  }
}

internal enum class PlayerPanelTab { Info, Lyrics, Credits }

internal fun PlayerPanelTab.afterHorizontalSwipe(direction: Int): PlayerPanelTab {
  val tabs = PlayerPanelTab.entries
  return tabs[(ordinal + direction).coerceIn(0, tabs.lastIndex)]
}

@Composable
private fun PlayerPanelSheet(
  track: CatalogTrack,
  playback: PlaybackUi,
  colourCodedLyrics: Boolean,
  tab: PlayerPanelTab,
  lyrics: LyricsReply?,
  lyricsLoading: Boolean,
  lyricsError: String?,
  credits: TrackCreditsReply?,
  creditsLoading: Boolean,
  creditsError: String?,
  offline: Boolean,
  onTab: (PlayerPanelTab) -> Unit,
  onSetRating: suspend (Int?) -> Boolean,
  onSeekLyrics: (Long) -> Unit,
  onOpenArtist: (String) -> Unit,
  onDismiss: () -> Unit,
) {
  val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
  val sheetView = LocalView.current
  DisposableEffect(tab) {
    val previous = sheetView.keepScreenOn
    if (tab == PlayerPanelTab.Lyrics) sheetView.keepScreenOn = true
    onDispose { sheetView.keepScreenOn = previous }
  }
  BackHandler(onBack = onDismiss)
  val lyricsMode = tab == PlayerPanelTab.Lyrics
  val swipeThreshold = with(LocalDensity.current) { 64.dp.toPx() }
  val dismissThreshold = with(LocalDensity.current) { 48.dp.toPx() }
  var panelDrag by remember { mutableFloatStateOf(0f) }
  val currentDismiss = rememberUpdatedState(onDismiss)
  val panelPull = remember(dismissThreshold) {
    object : NestedScrollConnection {
      override fun onPostScroll(
        consumed: androidx.compose.ui.geometry.Offset,
        available: androidx.compose.ui.geometry.Offset,
        source: NestedScrollSource,
      ): androidx.compose.ui.geometry.Offset {
        if (source == NestedScrollSource.UserInput && available.y > 0f) {
          panelDrag = (panelDrag + available.y).coerceAtLeast(0f)
          if (panelDrag >= dismissThreshold) {
            panelDrag = 0f
            currentDismiss.value()
          }
          return androidx.compose.ui.geometry.Offset(0f, available.y)
        }
        return androidx.compose.ui.geometry.Offset.Zero
      }

      override suspend fun onPreFling(available: Velocity): Velocity {
        panelDrag = 0f
        return Velocity.Zero
      }
    }
  }
  val scrimInteraction = remember { MutableInteractionSource() }
  BoxWithConstraints(Modifier.fillMaxSize()) {
    Box(
      Modifier
        .fillMaxSize()
        .background(Color.Black.copy(alpha = 0.38f))
        .clickable(
          interactionSource = scrimInteraction,
          indication = null,
          onClick = onDismiss,
        ),
    )
    Surface(
      color = MaterialTheme.colorScheme.surface,
      shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
      tonalElevation = 4.dp,
      shadowElevation = 12.dp,
      modifier = Modifier
        .align(Alignment.BottomCenter)
        .fillMaxWidth()
        .graphicsLayer { translationY = panelDrag }
        .then(
          if (lyricsMode) Modifier.fillMaxHeight(0.92f)
          else Modifier.heightIn(max = maxHeight * 0.82f),
        ),
    ) {
      Column(
        Modifier
          .fillMaxWidth()
          .then(if (lyricsMode) Modifier.fillMaxHeight() else Modifier)
          .nestedScroll(panelPull)
          .pointerInput(tab, swipeThreshold) {
            var swipeDistance = 0f
            detectHorizontalDragGestures(
              onDragStart = { swipeDistance = 0f },
              onHorizontalDrag = { change, dragAmount ->
                swipeDistance += dragAmount
                if (kotlin.math.abs(swipeDistance) >= swipeThreshold) change.consume()
              },
              onDragCancel = { swipeDistance = 0f },
              onDragEnd = {
                if (kotlin.math.abs(swipeDistance) >= swipeThreshold) {
                  val direction = if (swipeDistance < 0f) 1 else -1
                  val next = tab.afterHorizontalSwipe(direction)
                  if (next != tab) onTab(next)
                }
                swipeDistance = 0f
              },
            )
          }
          .navigationBarsPadding()
          .padding(
            start = if (landscape) 32.dp else 20.dp,
            end = if (landscape) 32.dp else 20.dp,
            top = 14.dp,
            bottom = if (landscape) 12.dp else 28.dp,
          ),
      ) {
        Column(
          Modifier
            .fillMaxWidth()
            .semantics { contentDescription = "Swipe down to close info, lyrics and credits" }
            .pointerInput(dismissThreshold) {
              detectVerticalDragGestures(
                onDragStart = { panelDrag = 0f },
                onDragCancel = { panelDrag = 0f },
                onDragEnd = {
                  if (panelDrag >= dismissThreshold) currentDismiss.value()
                  panelDrag = 0f
                },
                onVerticalDrag = { change, amount ->
                  change.consume()
                  panelDrag = (panelDrag + amount).coerceAtLeast(0f)
                },
              )
            },
        ) {
          PlayerPanelDismissHandle()
          Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.padding(top = 0.dp),
          ) {
            FilterChip(selected = tab == PlayerPanelTab.Info, onClick = { onTab(PlayerPanelTab.Info) },
              label = { Text("Info") })
            FilterChip(selected = tab == PlayerPanelTab.Lyrics, onClick = { onTab(PlayerPanelTab.Lyrics) },
              label = { Text("Lyrics") })
            FilterChip(selected = tab == PlayerPanelTab.Credits, onClick = { onTab(PlayerPanelTab.Credits) },
              label = { Text("Credits") })
          }
        }
        if (lyricsMode) {
          LyricsPanel(
            trackId = track.id,
            lyrics = lyrics,
            loading = lyricsLoading,
            error = lyricsError,
            playback = playback,
            offline = offline,
            colourCodedLyrics = colourCodedLyrics,
            onSeek = onSeekLyrics,
            compactHeader = landscape,
            modifier = Modifier.weight(1f),
          )
        } else {
          Column(
            Modifier
              .padding(top = 12.dp)
              .verticalScroll(rememberScrollState()),
          ) {
            when (tab) {
              PlayerPanelTab.Info -> PlayerPanelInfo(
                track = track,
                playback = playback,
                onSetRating = onSetRating,
                onOpenArtist = onOpenArtist,
              )
              PlayerPanelTab.Credits -> PlayerPanelCredits(
                track = track,
                credits = credits,
                loading = creditsLoading,
                error = creditsError,
                onOpenArtist = onOpenArtist,
              )
            }
          }
        }
      }
    }
  }
}

@Composable
private fun PlayerPanelDismissHandle() {
  Box(
    Modifier.fillMaxWidth().heightIn(min = 48.dp),
    contentAlignment = Alignment.Center,
  ) {
    Box(
      Modifier.width(40.dp).height(4.dp)
        .background(MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f),
          RoundedCornerShape(2.dp)),
    )
  }
}

@Composable
private fun LyricsPanel(
  trackId: String,
  lyrics: LyricsReply?,
  loading: Boolean,
  error: String?,
  playback: PlaybackUi,
  offline: Boolean = false,
  colourCodedLyrics: Boolean = true,
  onSeek: (Long) -> Unit = {},
  compactHeader: Boolean = false,
  modifier: Modifier = Modifier,
) {
  val document = lyrics?.document
  val status = lyrics?.status.orEmpty()
  Column(modifier.fillMaxWidth().padding(top = if (compactHeader) 0.dp else 12.dp)) {
    if (document != null && !document.isBlankDocument() && !document.instrumental) {
      val timed = if (document.synced) "timed" else "static"
      Text(
        "Lyrics: ${document.attribution.ifBlank { "local" }} ($timed)",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.labelSmall,
      )
      if (!document.synced) {
        Text(
          "No timing data is available for this track.",
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          style = MaterialTheme.typography.labelSmall,
          modifier = Modifier.padding(top = 2.dp),
        )
      }
      Spacer(Modifier.height(8.dp))
    }
    when {
      loading -> Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.padding(top = 14.dp),
      ) {
        CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
        Text("Looking for lyrics...", color = MaterialTheme.colorScheme.onSurfaceVariant)
      }
      error != null -> Text(
        error,
        color = MaterialTheme.colorScheme.error,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 12.dp),
      )
      offline && lyrics == null -> Text(
        "You're offline and no lyrics are saved for this track.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 12.dp),
      )
      status == "instrumental" || document?.instrumental == true -> Text(
        "Instrumental track - no lyrics.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 12.dp),
      )
      status == "unavailable" -> Text(
        "Lyrics could not be loaded. The desktop may be offline.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 12.dp),
      )
      document == null || document.isBlankDocument() -> Text(
        "No lyrics found for this track.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 12.dp),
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
        var following by remember { mutableStateOf(true) }
        val dragged by listState.interactionSource.collectIsDraggedAsState()
        LaunchedEffect(dragged) {
          if (dragged) following = false
        }
        LaunchedEffect(active, following) {
          if (active < 0 || !following) return@LaunchedEffect
          val layout = listState.layoutInfo
          val viewportHeight =
            (layout.viewportEndOffset - layout.viewportStartOffset).coerceAtLeast(1)
          val line = layout.visibleItemsInfo.firstOrNull { it.index == active }
          if (line == null) {
            listState.animateScrollToItem((active - 1).coerceAtLeast(0))
            return@LaunchedEffect
          }
          // Keep the live line inside a comfortable band. Scrolling starts
          // before the line reaches the bottom, so the page follows the song
          // instead of waiting for the live line to leave the viewport.
          val top = line.offset - layout.viewportStartOffset
          val bottom = top + line.size
          val upper = (viewportHeight * 0.55f).toInt()
          val lower = (viewportHeight * 0.18f).toInt()
          val delta = when {
            bottom > upper -> bottom - upper
            top < lower -> top - lower
            else -> 0
          }
          if (delta != 0) listState.animateScrollBy(delta.toFloat())
        }
        if (colourCodedLyrics && document.performers.count { it.kind != "group" } >= 2) {
          PerformerLegend(
            document = document,
            colors = performerColors,
            activePerformerIds = activeIds,
          )
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
          LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize().padding(top = 10.dp),
          ) {
            itemsIndexed(document.lines) { index, line ->
              val current = index == active
              val linePerformerColor = if (colourCodedLyrics) {
                line.performerIds.singleOrNull()?.let { performerColors[it] }
              } else {
                null
              }
              val lineColor = linePerformerColor
                ?.let { if (current) it.activeColor else it.color.copy(alpha = 0.62f) }
                ?: if (current) MaterialTheme.colorScheme.primary
                else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.52f)
              // A word-synced line must not put a line-level clickable above
              // its words: the outer click would swallow the more precise
              // word target. Lines without word timings keep the line tap.
              val lineClick = if (line.words.isEmpty()) {
                Modifier.clickable(onClickLabel = "Jump to lyric") {
                  following = true
                  onSeek(line.startMs + document.offsetMs)
                }
              } else {
                Modifier
              }
              Box(Modifier.fillMaxWidth().then(lineClick)) {
                if (line.words.isNotEmpty()) {
                  WordLyricsLine(
                    line = line,
                    current = current,
                    activeWord = if (current) activeWord else -1,
                    offsetMs = document.offsetMs,
                    performerColors = performerColors,
                    colourCodedLyrics = colourCodedLyrics,
                    onSeek = { positionMs -> following = true; onSeek(positionMs) },
                  )
                } else {
                  UnderlinedLyricText(
                    text = line.text.ifBlank { " " },
                    color = lineColor,
                    fontSize = if (current) 24.sp else 20.sp,
                    lineHeight = if (current) 31.sp else 27.sp,
                    fontWeight = if (current) FontWeight.Bold else FontWeight.Normal,
                    underlined = current,
                    modifier = Modifier
                      .fillMaxWidth()
                      .padding(horizontal = 4.dp, vertical = 7.dp),
                  )
                }
              }
            }
          }
          if (!following) {
            TextButton(
              onClick = { following = true },
              modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 10.dp),
            ) {
              Text("Follow")
            }
          }
        }
      }
      else -> key(trackId) {
        Text(
          document.plain.ifBlank { "No lyrics found for this track." },
          color = MaterialTheme.colorScheme.onSurface,
          fontSize = 20.sp,
          lineHeight = 30.sp,
          modifier = Modifier
            .weight(1f)
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(top = 12.dp, bottom = 8.dp),
        )
      }
    }
  }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WordLyricsLine(
  line: LyricsLine,
  current: Boolean,
  activeWord: Int,
  offsetMs: Long,
  performerColors: Map<String, PerformerColor>,
  colourCodedLyrics: Boolean,
  onSeek: (Long) -> Unit,
) {
  val linePerformerColor = if (colourCodedLyrics) {
    line.performerIds.singleOrNull()?.let { performerColors[it] }
  } else {
    null
  }
  val lineColor = linePerformerColor
    ?.let { if (current) it.activeColor else it.color.copy(alpha = 0.62f) }
    ?: if (current) MaterialTheme.colorScheme.primary
    else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.52f)
  FlowRow(
    modifier = Modifier
      .fillMaxWidth()
      .padding(horizontal = 4.dp, vertical = 5.dp),
    horizontalArrangement = Arrangement.Start,
    verticalArrangement = Arrangement.Center,
  ) {
    line.words.forEachIndexed { index, word ->
      val isActiveWord = current && index == activeWord
      val wordPerformerIds = word.performerIds.ifEmpty { line.performerIds }
      val wordPerformerColor = if (colourCodedLyrics) {
        wordPerformerIds.singleOrNull()?.let { performerColors[it] }
      } else {
        null
      }
      UnderlinedLyricText(
        text = word.text.trimEnd(),
        color = wordPerformerColor
          ?.let { if (current) it.activeColor else it.color.copy(alpha = 0.62f) }
          ?: lineColor,
        fontSize = if (current) 24.sp else 20.sp,
        lineHeight = if (current) 31.sp else 27.sp,
        fontWeight = if (isActiveWord) FontWeight.Bold else FontWeight.Normal,
        underlined = isActiveWord,
        modifier = Modifier.clickable(
          onClickLabel = "Jump to ${word.text.trim()}",
        ) {
          onSeek(word.startMs + offsetMs)
        },
      )
      if (word.text.lastOrNull()?.isWhitespace() == true) {
        Spacer(Modifier.width(3.dp))
      }
    }
  }
}

private fun LyricsDocument.isBlankDocument(): Boolean =
  !instrumental && plain.isBlank() && lines.isEmpty()

@Composable
private fun PlayerPanelInfo(
  track: CatalogTrack,
  playback: PlaybackUi,
  onSetRating: suspend (Int?) -> Boolean,
  onOpenArtist: (String) -> Unit = {},
) {
  var rating by remember(track.id) { mutableStateOf(track.rating) }
  val ratingScope = rememberCoroutineScope()
  var savingRating by remember(track.id) { mutableStateOf(false) }
  var ratingDirty by remember(track.id) { mutableStateOf(false) }
  var ratingError by remember(track.id) { mutableStateOf<String?>(null) }
  LaunchedEffect(track.rating) {
    // Do not let a host refresh that raced the write erase the choice while
    // the request is still in flight.
    if (!ratingDirty) rating = track.rating
  }
  val duration = playback.durationMs.takeIf { it > 0 } ?: track.durationMs ?: 0
  val trackPosition = track.trackNumber?.takeIf { it > 0 }?.let { number ->
    val disc = discNumber(track)
    if (disc > 1) "Disc $disc, track $number" else "$number"
  }
  val performerNames = trackPerformerChipNames(track)
  val primary = listOf(
    "Album" to track.album.ifBlank { "Unknown album" },
    "Album artist" to displayAlbumArtist(track).ifBlank { "Unknown artist" },
    "Content" to when {
      isExplicit(track) -> "Explicit"
      track.explicit == false -> "Clean"
      else -> "Unknown"
    },
    "Source" to if (track.localUri != null) "On this device" else "Desktop library",
    "Track" to trackPosition,
    "Format" to track.format.ifBlank { "Unknown" },
  )
  val technical = listOf(
    "Bit depth" to track.bitDepth?.let { "$it-bit" },
    "Sample rate" to track.sampleRateHz?.let(::formatSampleRate),
    "Bitrate" to track.bitRateKbps?.takeIf { it > 0 }?.let { "$it kbps" },
    "Channels" to track.channels?.let { if (it == 1) "1 channel" else "$it channels" },
    "Duration" to duration.takeIf { it > 0 }?.let(::formatTime),
    "Size" to formatBytes(track.sizeBytes),
    "Play count" to (track.playCount?.let { if (it == 1) "1 play" else "$it plays" } ?: "Not played yet"),
  )
  BoxWithConstraints(Modifier.fillMaxWidth()) {
    if (maxWidth >= 560.dp) {
      Row(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(28.dp),
      ) {
        Column(Modifier.weight(1f)) {
          MetadataPerformerRow("Performers", performerNames, onOpenArtist)
          primary.forEach { (label, value) ->
            value?.let {
              if (label == "Content" && isExplicit(track)) {
                InfoRow(label, it) { ExplicitBadge(size = 14.dp) }
              } else {
                InfoRow(label, it)
              }
            }
          }
        }
        Column(Modifier.weight(1f)) {
          technical.forEach { (label, value) -> value?.let { InfoRow(label, it) } }
        }
      }
    } else {
      Column {
        MetadataPerformerRow("Performers", performerNames, onOpenArtist)
        primary.forEach { (label, value) ->
          value?.let {
            if (label == "Content" && isExplicit(track)) {
              InfoRow(label, it) { ExplicitBadge(size = 14.dp) }
            } else {
              InfoRow(label, it)
            }
          }
        }
        HorizontalDivider(
          Modifier.padding(vertical = 10.dp),
          color = MaterialTheme.colorScheme.outline.copy(alpha = 0.3f),
        )
        technical.forEach { (label, value) -> value?.let { InfoRow(label, it) } }
      }
    }
  }
  HorizontalDivider(
    Modifier.padding(top = 12.dp),
    color = MaterialTheme.colorScheme.outline.copy(alpha = 0.3f),
  )
  Row(
    Modifier.fillMaxWidth().padding(top = 8.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Text("Rating", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    Spacer(Modifier.width(8.dp))
    repeat(5) { index ->
      val fullValue = (index + 1) * 20
      val halfValue = fullValue - 10
      val shownRating = rating ?: 0
      val filled = shownRating >= fullValue
      val halfFilled = !filled && shownRating >= halfValue
      fun setRating(nextValue: Int?) {
        val next = if (rating == nextValue) null else nextValue
        ratingScope.launch {
          val previous = rating
          ratingDirty = true
          rating = next
          savingRating = true
          ratingError = null
          val saved = onSetRating(next)
          if (!saved) {
            rating = previous
            ratingDirty = false
            ratingError = "Rating could not be saved."
          }
          savingRating = false
        }
      }
      Box(modifier = Modifier.size(48.dp), contentAlignment = Alignment.Center) {
        if (!halfFilled) {
          Icon(
            imageVector = if (filled) Icons.Filled.Star else Icons.Filled.StarBorder,
            contentDescription = null,
            tint = if (filled) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
          )
        } else {
          // Half-star without extended icon dependency: filled left, border right.
          Icon(
            imageVector = Icons.Filled.Star,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
            modifier = Modifier.drawWithContent {
              clipRect(right = size.width / 2f) { this@drawWithContent.drawContent() }
            },
          )
          Icon(
            imageVector = Icons.Filled.StarBorder,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.drawWithContent {
              clipRect(left = size.width / 2f) { this@drawWithContent.drawContent() }
            },
          )
        }
        Row(Modifier.matchParentSize()) {
          Box(
            Modifier.weight(1f).fillMaxHeight().clickable(enabled = !savingRating) { setRating(halfValue) }
          )
          Box(
            Modifier.weight(1f).fillMaxHeight().clickable(enabled = !savingRating) { setRating(fullValue) }
          )
        }
      }
    }
    val shownRating = rating ?: 0
    Text(
      if (shownRating <= 0) "Not rated" else String.format("%.1f / 5", shownRating / 20f).replace(".0", ""),
      style = MaterialTheme.typography.bodySmall,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      modifier = Modifier.padding(start = 4.dp),
    )
  }
  if (ratingError != null) {
    Text(
      ratingError.orEmpty(),
      style = MaterialTheme.typography.labelSmall,
      color = MaterialTheme.colorScheme.error,
      modifier = Modifier.padding(top = 4.dp),
    )
  }
}

@Composable
internal fun FullPlayer(
  state: ClientUiState.Connected,
  client: SyncClient,
  controller: MediaController?,
  playback: PlaybackUi,
  track: CatalogTrack,
  preparing: Boolean = false,
  deviceName: String = "",
  showAlbumYear: Boolean = true,
  colourCodedLyrics: Boolean = true,
  quality: StreamQuality,
  downloadStatus: DownloadStatus? = null,
  onQualityChange: (StreamQuality) -> Unit,
  showQueue: Boolean,
  onShowQueue: () -> Unit,
  onDismissQueue: () -> Unit,
  mixEnabled: Boolean = false,
  onToggleMix: () -> Unit = {},
  onOpenArtist: (String) -> Unit = {},
  onOpenAlbum: () -> Unit = {},
  onSaveToPlaylist: () -> Unit = {},
  onCreatePlaylist: () -> Unit = {},
  onPlayNext: () -> Unit = {},
  onAddToQueue: () -> Unit = {},
  onDownload: (() -> Unit)? = null,
  onRemoveLocal: (() -> Unit)? = null,
  onRatingApplied: (String, Int?) -> Unit = { _, _ -> },
  onClose: () -> Unit,
  onPrevious: () -> Unit = { controller.previousOrRestart() },
  onNext: () -> Unit = { controller?.seekToNextMediaItem() },
  lavaPaused: Boolean = false,
) {
  val pull = rememberPlayerPullDismiss(onClose)
  val lavaTier = rememberPhoneLavaTier()
  val context = LocalContext.current
  val offlineLyrics = remember(context) { OfflineLibraryStore(context) }
  var lyrics by remember(track.id) { mutableStateOf<LyricsReply?>(null) }
  var lyricsLoading by remember(track.id) { mutableStateOf(false) }
  var lyricsError by remember(track.id) { mutableStateOf<String?>(null) }
  var credits by remember(track.id) { mutableStateOf<TrackCreditsReply?>(null) }
  var creditsLoading by remember(track.id) { mutableStateOf(false) }
  var creditsError by remember(track.id) { mutableStateOf<String?>(null) }
  LaunchedEffect(track.id, state.host, state.connection, lavaPaused) {
    lyrics = null
    lyricsError = null
    lyricsLoading = false
    // Keep network and parsing work out of the entrance/exit frame budget.
    if (lavaPaused) return@LaunchedEffect
    if (track.localUri != null) {
      // A download's cached lyrics win. Older downloads have no cache yet, so
      // when the host is online fetch once and attach the reply to the existing
      // download without replacing its audio or artwork.
      val cached = withContext(Dispatchers.IO) { offlineLyrics.lyrics(track.id) }
      // A cached "not_found" is not final: the host may have corrected its
      // matching or the provider may have added the track. Only a successful
      // cached document short-circuits the online refresh.
      if (cached != null && (cached.status == "found" || cached.status == "instrumental")) {
        lyrics = cached
        return@LaunchedEffect
      }
      if (state.connection == HostConnection.Checking) {
        lyricsLoading = true
        return@LaunchedEffect
      }
      if (state.connection == HostConnection.Offline) return@LaunchedEffect
      lyricsLoading = true
      try {
        val reply = withContext(Dispatchers.IO) {
          client.lyrics(state.host, state.token, track.id)
        }
        lyrics = reply
        if (reply != null && (reply.status == "found" || reply.status == "instrumental")) {
          withContext(Dispatchers.IO) { offlineLyrics.cacheLyrics(track.id, reply) }
        }
      } catch (error: CancellationException) {
        throw error
      } catch (error: Exception) {
        lyricsError = "Lyrics could not be loaded from the desktop."
      }
      lyricsLoading = false
      return@LaunchedEffect
    }
    if (state.connection == HostConnection.Checking) {
      lyricsLoading = true
      return@LaunchedEffect
    }
    if (state.connection == HostConnection.Offline) return@LaunchedEffect
    lyricsLoading = true
    runCatching {
      withContext(Dispatchers.IO) { client.lyrics(state.host, state.token, track.id) }
    }.onSuccess { reply ->
      lyrics = reply
    }.onFailure { error ->
      if (error is CancellationException) throw error
      lyricsError = "Lyrics could not be loaded from the desktop."
    }
    lyricsLoading = false
  }
  val albumArtworkTrackId = remember(track, state.catalog.tracks) {
    albumArtworkFallbackId(track, state.catalog.tracks)
  }
  val thumbArt = rememberArtwork(
    client, state.host, state.token, track.id, 256, track.localUri, albumArtworkTrackId,
  )
  // Do not start the large-sleeve request while the surface is sliding in.
  // The decode and its state update belong after the transition, not in the
  // middle of the frame budget. A new track requests it immediately once the
  // player is settled.
  var fullArtRequested by remember(track.id) { mutableStateOf(false) }
  LaunchedEffect(track.id, lavaPaused) {
    if (!lavaPaused) fullArtRequested = true
  }
  val fullArt = if (fullArtRequested) {
    rememberArtwork(
      client, state.host, state.token, track.id, 1536, track.localUri, albumArtworkTrackId,
    )
  } else {
    null
  }
  // The full-screen wash is heavily blurred; the 256 px thumbnail is
  // indistinguishable there and avoids filtering the large sleeve on entry.
  val backdropArt = thumbArt ?: fullArt
  val displayArt = fullArt ?: thumbArt
  // A local download may acquire artwork after its queue item was built. Put
  // the resolved file URI into the live MediaSession metadata so the OS lock
  // screen and notification do not keep the placeholder.
  LaunchedEffect(track.id, thumbArt) {
    if (thumbArt == null) return@LaunchedEffect
    val player = controller ?: return@LaunchedEffect
    val current = player.currentMediaItem ?: return@LaunchedEffect
    if (current.mediaId != track.id) return@LaunchedEffect
    val artworkBytes = withContext(Dispatchers.IO) {
      OfflineLibraryStore(context).artwork(track.id)
    } ?: return@LaunchedEffect
    val existing = current.mediaMetadata.artworkData
    if (existing == null || !existing.contentEquals(artworkBytes)) {
      val metadata = current.mediaMetadata.buildUpon()
        .setArtworkUri(null)
        .setArtworkData(artworkBytes, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
        .build()
      player.replaceMediaItem(
        player.currentMediaItemIndex,
        current.buildUpon().setMediaMetadata(metadata).build(),
      )
    }
  }
  val palette = rememberArtworkPalette(
    backdropArt,
    "${albumKey(track).stableId}|${state.catalog.artworkRevision}",
  )
  val baseColors = MaterialTheme.colorScheme
  // A truly achromatic cover has no hue to recover. Use a neutral graphite
  // rather than substituting an unrelated theme colour.
  val artVibrant = palette?.vibrant ?: Color(0xFF1A1A1A)
  val artMuted = palette?.muted ?: Color(0xFF0D0D0D)
  // The animated wash is shared with the mini player and TV: it uses the app
  // background and the same playerBackdrop derivation on both surfaces. The
  // darker playerSurface remains only as the ink/control surface, so the full
  // player does not acquire a second, darker palette.
  val background = baseColors.background
  val surface = remember(artMuted, background) { playerSurface(artMuted, background) }
  val ink = remember(surface) { playerInk(surface) }
  val secondaryInk = remember(surface) { playerSecondaryInk(surface) }
  val accent = readableAccent(
    palette?.vibrant?.blend(Color.White, 0.55f) ?: baseColors.primary,
    surface,
  )
  val vibrant = remember(artVibrant, surface) { playerBackdrop(artVibrant, surface) }
  val muted = remember(artMuted, surface) { playerBackdrop(artMuted, surface) }
  val lavaScrim = remember(palette, vibrant, muted, accent, surface, ink) {
    maxOf(
      0.12f,
      phoneLavaScrimAlpha(
        palette?.colors.orEmpty().take(8),
        palette?.neutral,
        vibrant,
        muted,
        accent,
        surface,
        ink,
      ),
    )
  }
  var showQuality by rememberSaveable { mutableStateOf(false) }
  var showPanel by rememberSaveable { mutableStateOf(false) }
  var showConnect by rememberSaveable { mutableStateOf(false) }
  var panelTab by rememberSaveable { mutableStateOf(PlayerPanelTab.Info) }
  var actionsOpen by remember { mutableStateOf(false) }
  val playerGesturesEnabled = !actionsOpen && !showPanel && !showQuality && !showConnect && !showQueue
  SideEffect { pull.enabled = playerGesturesEnabled }
  LaunchedEffect(track.id, state.host, state.connection, showPanel, panelTab) {
    if (!showPanel || panelTab != PlayerPanelTab.Credits) return@LaunchedEffect
    val currentCredits = credits
    if (currentCredits != null &&
      currentCredits.status != "pending" &&
      currentCredits.status != "unavailable"
    ) {
      return@LaunchedEffect
    }
    // The host owns the MusicBrainz cache and only contacts MusicBrainz when
    // this album has no fresh entry. This screen never blocks on that fetch:
    // local performer credits stay visible and a few quiet retries pick up a
    // late cache fill without an endless spinner or a final error banner.
    creditsLoading = false
    creditsError = null
    if (state.connection == HostConnection.Checking) {
      creditsError = "Checking the desktop for credits\u2026"
      return@LaunchedEffect
    }
    if (state.connection == HostConnection.Offline) {
      creditsError = "MusicBrainz credits need the desktop connection."
      return@LaunchedEffect
    }
    var retryDelay = 1_500L
    repeat(3) {
      try {
        val reply = withContext(Dispatchers.IO) {
          client.trackCredits(state.host, state.token, track.id)
        }
        credits = reply
        if (reply.status != "pending") {
          creditsError = null
          return@LaunchedEffect
        }
      } catch (error: Exception) {
        if (error is kotlinx.coroutines.CancellationException) throw error
        creditsError = error.message ?: "MusicBrainz credits are unavailable."
        return@LaunchedEffect
      }
      delay(retryDelay)
      retryDelay = (retryDelay * 3 / 2).coerceAtMost(4_000L)
    }
  }
  fun openPanel(tab: PlayerPanelTab) {
    panelTab = tab
    showPanel = true
  }
  LaunchedEffect(track.id, controller?.currentMediaItemIndex, controller?.mediaItemCount, state.catalog.tracks, lavaPaused) {
    if (lavaPaused) return@LaunchedEffect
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
        client, state.host, state.token, next.id, 1536, next.localUri, fallback, context,
        state.catalog.artworkRevision,
      )
      prefetchArtwork(
        client, state.host, state.token, next.id, 256, next.localUri, fallback, context,
        state.catalog.artworkRevision,
      )
    }
  }

  MaterialTheme(
    colorScheme = baseColors.copy(
      primary = accent,
      onPrimary = controlInk(accent),
      background = surface,
      onBackground = ink,
      surface = surface,
      onSurface = ink,
      surfaceVariant = surface.blend(ink, 0.10f),
      onSurfaceVariant = secondaryInk,
      outline = surface.blend(ink, 0.28f),
      primaryContainer = accent.blend(surface, 0.35f),
      onPrimaryContainer = ink,
    ),
  ) {
    BoxWithConstraints(
      Modifier.fillMaxSize().onSizeChanged { pull.height = it.height.toFloat() }
        .graphicsLayer { translationY = pull.offset }.clipToBounds()
        .nestedScroll(pull.connection).background(background),
    ) {
      val availableWidth = maxWidth
      val availableHeight = maxHeight
      if (preparing) {
        LinearProgressIndicator(
          modifier = Modifier.align(Alignment.TopCenter).fillMaxWidth().height(2.dp),
          color = accent,
          trackColor = Color.Transparent,
        )
      }
      Box(Modifier.fillMaxSize()) {
        if (backdropArt != null) Image(
          bitmap = backdropArt, contentDescription = null, contentScale = ContentScale.Crop,
          modifier = Modifier.fillMaxSize().scale(1.18f).blur(48.dp).alpha(0.18f),
        )
        PhoneLavaBackground(
          vibrant = vibrant,
          muted = muted,
          accent = accent,
          background = surface,
          active = playback.isPlaying && !lavaPaused,
          colors = palette?.colors.orEmpty().take(8),
          neutral = palette?.neutral,
          renderWidth = lavaTier.width,
          renderHeight = lavaTier.height,
          targetFps = lavaTier.fps,
          detail = 1f,
        )
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(
          Color.White.copy(alpha = 0.025f), Color.Transparent, Color.Transparent,
        ))))
        Box(Modifier.fillMaxSize().background(surface.copy(alpha = lavaScrim)))
      }

      if (availableWidth > availableHeight) {
        BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
          val artFraction = if (maxWidth < 720.dp) 0.38f else 0.42f
          val artSize = minOf(maxWidth * artFraction, maxHeight - 24.dp).coerceAtLeast(120.dp)
          Row(
            Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(20.dp),
          ) {
            PlayerArtwork(
              art = displayArt,
              size = artSize,
              onPrevious = onPrevious,
              onNext = onNext,
              modifier = Modifier.width(artSize).fillMaxHeight(),
            )
            Column(
              Modifier.weight(1f).fillMaxHeight(),
            ) {
              PlayerHeader(
                state = state,
                track = track,
                onShowQueue = onShowQueue,
                onOpenArtist = onOpenArtist,
                onOpenAlbum = onOpenAlbum,
                onShowQuality = { showQuality = true },
                onShowPanel = { showPanel = true },
                onShowInfo = { openPanel(PlayerPanelTab.Info) },
                onShowLyrics = { openPanel(PlayerPanelTab.Lyrics) },
                onSaveToPlaylist = onSaveToPlaylist,
                onCreatePlaylist = onCreatePlaylist,
                onPlayNext = onPlayNext,
                onAddToQueue = onAddToQueue,
                onDownload = onDownload,
                onRemoveLocal = onRemoveLocal,
                onShowCredits = { openPanel(PlayerPanelTab.Credits) },
                onActionsOpenChanged = { actionsOpen = it },
                gesturesEnabled = playerGesturesEnabled,
                modifier = pull.dragSurface(playerGesturesEnabled),
              )
              Spacer(Modifier.height(2.dp))
              playback.error?.let { message ->
                PlayerErrorBanner(
                  message,
                  onRetry = controller?.let { player ->
                    { player.prepare(); player.play() }
                  },
                )
                Spacer(Modifier.height(4.dp))
              }
              QualityChip(
                track = track,
                quality = if (track.localUri == null) quality else StreamQuality.Original,
                buffering = playback.isBuffering,
                downloading = downloadStatus?.trackId == track.id,
                downloadingPercent = downloadStatus?.takeIf { it.trackId == track.id }?.percent,
                deviceName = deviceName,
                onDeviceClick = { showConnect = true },
                onClick = { if (track.localUri == null) showQuality = true else openPanel(PlayerPanelTab.Info) },
              )
              Spacer(Modifier.height(2.dp))
              PlayerDetails(
                track = track,
                playback = playback,
                controller = controller,
                showAlbumYear = showAlbumYear,
                onOpenArtist = onOpenArtist,
                onOpenAlbum = onOpenAlbum,
                onShowLyrics = { openPanel(PlayerPanelTab.Lyrics) },
                onShowInfo = { openPanel(PlayerPanelTab.Info) },
                onShowPanel = { showPanel = true },
                gesturesEnabled = playerGesturesEnabled,
                compact = true,
                modifier = Modifier.weight(1f).fillMaxWidth(),
              )
            }
          }
        }
      } else {
        Column(
          Modifier.fillMaxSize().safeDrawingPadding().testTag("player-scroll-content")
            .padding(top = 10.dp, bottom = 16.dp),
        ) {
          PlayerHeader(
            state = state,
            track = track,
            onShowQueue = onShowQueue,
            onOpenArtist = onOpenArtist,
            onOpenAlbum = onOpenAlbum,
            onShowQuality = { showQuality = true },
            onShowPanel = { showPanel = true },
            onShowInfo = { openPanel(PlayerPanelTab.Info) },
            onShowLyrics = { openPanel(PlayerPanelTab.Lyrics) },
            onSaveToPlaylist = onSaveToPlaylist,
            onCreatePlaylist = onCreatePlaylist,
            onPlayNext = onPlayNext,
            onAddToQueue = onAddToQueue,
            onDownload = onDownload,
            onRemoveLocal = onRemoveLocal,
            onShowCredits = { openPanel(PlayerPanelTab.Credits) },
            onActionsOpenChanged = { actionsOpen = it },
            gesturesEnabled = playerGesturesEnabled,
            modifier = pull.dragSurface(playerGesturesEnabled),
          )

          Spacer(Modifier.height(4.dp))

          playback.error?.let { message ->
            PlayerErrorBanner(
              message,
              onRetry = controller?.let { player ->
                { player.prepare(); player.play() }
              },
              modifier = Modifier.padding(horizontal = 20.dp),
            )
            Spacer(Modifier.height(6.dp))
          }

          // The artwork absorbs whatever height is left after the header,
          // quality chip and the intrinsic title/artist/album/control block.
          // Two-line titles can no longer squeeze the album row out.
          BoxWithConstraints(
            Modifier.weight(1f).fillMaxWidth(),
            contentAlignment = Alignment.Center,
          ) {
            val artSize = minOf(maxWidth - 48.dp, maxHeight).coerceAtLeast(1.dp)
            PlayerArtwork(
              art = displayArt,
              size = artSize,
              onPrevious = onPrevious,
              onNext = onNext,
              modifier = pull.dragSurface(playerGesturesEnabled),
            )
          }

          Spacer(Modifier.height(12.dp))

          QualityChip(
            track = track,
            quality = if (track.localUri == null) quality else StreamQuality.Original,
            buffering = playback.isBuffering,
            downloading = downloadStatus?.trackId == track.id,
            downloadingPercent = downloadStatus?.takeIf { it.trackId == track.id }?.percent,
            deviceName = deviceName,
            onDeviceClick = { showConnect = true },
            onClick = { if (track.localUri == null) showQuality = true else openPanel(PlayerPanelTab.Info) },
          )

          Spacer(Modifier.height(8.dp))

          PlayerDetails(
            track = track,
            playback = playback,
            controller = controller,
            showAlbumYear = showAlbumYear,
            onOpenArtist = onOpenArtist,
            onOpenAlbum = onOpenAlbum,
            onShowLyrics = { openPanel(PlayerPanelTab.Lyrics) },
            onShowInfo = { openPanel(PlayerPanelTab.Info) },
            onShowPanel = { showPanel = true },
            gesturesEnabled = playerGesturesEnabled,
            modifier = Modifier.fillMaxWidth(),
          )
        }
      }

      PlayerPullHandle(
        pull,
        Modifier.align(Alignment.TopCenter).safeDrawingPadding(),
        enabled = playerGesturesEnabled,
      )
    }

    if (showQueue) {
      QueueSheet(controller, onDismissQueue, mixEnabled, onToggleMix)
    }
    if (showQuality) {
      QualitySheet(
        track = track,
        quality = quality,
        onSelect = {
          onQualityChange(it)
          showQuality = false
        },
        onDismiss = { showQuality = false },
      )
    }
    AnimatedVisibility(
      visible = showPanel,
      enter = fadeIn(tween(140)),
      exit = fadeOut(tween(140)),
      modifier = Modifier.fillMaxSize(),
    ) {
      PlayerPanelSheet(
        track = track,
        playback = playback,
        colourCodedLyrics = colourCodedLyrics,
        tab = panelTab,
        lyrics = lyrics,
        lyricsLoading = lyricsLoading,
        lyricsError = lyricsError,
        credits = credits,
        creditsLoading = creditsLoading,
        creditsError = creditsError,
        offline = state.connection == HostConnection.Offline,
        onTab = { panelTab = it },
        onSetRating = { value ->
          onRatingApplied(track.id, value)
          true
        },
        onSeekLyrics = { positionMs ->
          controller?.seekTo(positionMs.coerceAtLeast(0))
        },
        onOpenArtist = onOpenArtist,
        onDismiss = { showPanel = false },
      )
    }
    if (showConnect) {
      ConnectSheet(
        track = track,
        deviceName = deviceName,
        onDismiss = { showConnect = false },
      )
    }
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ConnectSheet(track: CatalogTrack, deviceName: String, onDismiss: () -> Unit) {
  val context = LocalContext.current
  val colors = MaterialTheme.colorScheme
  val selectedName = deviceName.trim().ifBlank { "This phone" }
  ModalBottomSheet(onDismissRequest = onDismiss) {
    Column(
      Modifier
        .fillMaxWidth()
        .navigationBarsPadding()
        .padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 24.dp),
    ) {
      Text("Connect", style = MaterialTheme.typography.headlineMedium)

      Text(
        "Selected device",
        color = colors.onSurfaceVariant,
        style = MaterialTheme.typography.labelLarge,
        modifier = Modifier.padding(bottom = 8.dp),
      )
      Surface(
        color = colors.primary.copy(alpha = 0.10f),
        shape = RoundedCornerShape(16.dp),
        border = BorderStroke(1.5.dp, colors.primary.copy(alpha = 0.65f)),
      ) {
        Row(
          Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 16.dp),
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Icon(
            Icons.Filled.Smartphone,
            contentDescription = null,
            tint = colors.primary,
            modifier = Modifier.size(32.dp),
          )
          Column(Modifier.weight(1f).padding(start = 16.dp)) {
            Text(
              selectedName,
              style = MaterialTheme.typography.titleLarge,
              color = colors.primary,
            )
            Text("Speaker", color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            Text(
              sourceSummary(track),
              color = colors.onSurfaceVariant,
              style = MaterialTheme.typography.bodySmall,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
            )
          }
        }
      }

      Text(
        "Select an audio output",
        style = MaterialTheme.typography.headlineSmall,
        modifier = Modifier.padding(top = 24.dp, bottom = 2.dp),
      )
      ConnectDeviceRow(
        icon = Icons.Filled.Smartphone,
        title = selectedName,
        subtitle = "This phone",
        selected = true,
        onClick = {},
      )
      ConnectDeviceRow(
        icon = Icons.Filled.Cast,
        title = "Cast devices",
        subtitle = "Cast",
        selected = false,
        onClick = { openCastSettings(context) },
      )
      ConnectDeviceRow(
        icon = Icons.Filled.Bluetooth,
        title = "Bluetooth devices",
        subtitle = "Bluetooth audio",
        selected = false,
        onClick = { openBluetoothSettings(context) },
      )

      Row(
        Modifier.fillMaxWidth().clickable { openCastSettings(context) }
          .padding(top = 12.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Icon(Icons.Filled.Info, contentDescription = null, tint = colors.onSurfaceVariant)
        Text(
          "Can't find your device?",
          color = colors.onSurfaceVariant,
          style = MaterialTheme.typography.bodyMedium,
          modifier = Modifier.padding(start = 12.dp),
        )
      }
      Text(
        "Cast discovery is provided by Android. In-app cast control is not enabled yet.",
        color = colors.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
      )
    }
  }
}

@Composable
private fun ConnectDeviceRow(
  icon: androidx.compose.ui.graphics.vector.ImageVector,
  title: String,
  subtitle: String,
  selected: Boolean,
  onClick: () -> Unit,
) {
  val colors = MaterialTheme.colorScheme
  Row(
    Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 15.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Icon(icon, contentDescription = null, tint = colors.onSurfaceVariant)
    Column(Modifier.weight(1f).padding(start = 16.dp)) {
      Text(
        title,
        style = MaterialTheme.typography.titleMedium,
        color = if (selected) colors.primary else colors.onSurface,
      )
      Text(subtitle, color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
    }
    if (selected) {
      Icon(Icons.Filled.Check, contentDescription = "Selected", tint = colors.primary)
    }
  }
}

@Composable
private fun PlayerHeader(
  state: ClientUiState.Connected,
  track: CatalogTrack,
  onShowQueue: () -> Unit,
  onOpenArtist: (String) -> Unit,
  onOpenAlbum: () -> Unit,
  onShowQuality: () -> Unit,
  onShowPanel: () -> Unit,
  onShowInfo: () -> Unit,
  onShowLyrics: () -> Unit,
  onSaveToPlaylist: () -> Unit,
  onCreatePlaylist: () -> Unit,
  onPlayNext: () -> Unit,
  onAddToQueue: () -> Unit,
  onShowCredits: () -> Unit,
  onDownload: (() -> Unit)? = null,
  onRemoveLocal: (() -> Unit)? = null,
  onActionsOpenChanged: (Boolean) -> Unit = {},
  gesturesEnabled: Boolean = true,
  modifier: Modifier = Modifier,
) {
  var showActions by remember { mutableStateOf(false) }
  LaunchedEffect(showActions) { onActionsOpenChanged(showActions) }
  Row(
    modifier = modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Column(
      Modifier.weight(1f).padding(start = 16.dp, end = 8.dp),
      horizontalAlignment = Alignment.Start,
    ) {
      Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Start) {
        val source = when {
          track.localUri != null -> "Playing on this device"
          state.catalog.library.isNotBlank() -> "Playing from ${state.catalog.library}"
          else -> "Playing from ${state.catalog.computer.ifBlank { "Desktop" }}"
        }
        Text(
          text = source,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
          color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.88f),
          style = MaterialTheme.typography.labelLarge,
          textAlign = TextAlign.Start,
          modifier = Modifier.weight(1f, fill = false),
        )
        Spacer(Modifier.width(8.dp))
        StatusDot(if (track.localUri != null) Color(0xFF4CAF50) else hostStatusColor(state), size = 8.dp)
        if (track.localUri == null && state.connection != HostConnection.Online) {
          Spacer(Modifier.width(4.dp))
          Text(
            if (state.connection == HostConnection.Checking) "Checking" else "Offline",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.88f),
          )
        }
      }
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
      IconButton(onClick = onShowPanel) {
        Icon(
          Icons.Filled.Info,
          contentDescription = "Info, lyrics and credits",
          tint = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.88f),
        )
      }
      IconButton(onClick = onShowQueue) {
        Icon(
          Icons.Filled.QueueMusic,
          contentDescription = "Playlist and up next",
          tint = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.88f),
        )
      }
      IconButton(onClick = { showActions = true }) {
        Icon(
          Icons.Filled.MoreVert,
          contentDescription = "Track actions",
          tint = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.88f),
        )
      }
    }
  }
  if (showActions) {
    PlayerActionsSheet(
      track = track,
      onDismiss = { showActions = false },
      onPlayNext = {
        showActions = false
        onPlayNext()
      },
      onSaveToPlaylist = {
        showActions = false
        onSaveToPlaylist()
      },
      onShowQueue = {
        showActions = false
        onShowQueue()
      },
      onAddToQueue = {
        showActions = false
        onAddToQueue()
      },
      onDownload = onDownload?.let { action ->
        {
          showActions = false
          action()
        }
      },
      onRemoveLocal = onRemoveLocal?.let { action ->
        {
          showActions = false
          action()
        }
      },
      onOpenAlbum = {
        showActions = false
        onOpenAlbum()
      },
      onOpenArtist = {
        showActions = false
        onOpenArtist(primaryArtistName(track))
      },
      onOpenArtists = displayArtistNames(track).distinctBy { it.lowercase() }.map { name ->
        name to {
          showActions = false
          onOpenArtist(name)
        }
      },
      onShowCredits = {
        showActions = false
        onShowCredits()
      },
      onShowLyrics = {
        showActions = false
        onShowLyrics()
      },
      onShowQuality = {
        showActions = false
        onShowQuality()
      },
      onShowInfo = {
        showActions = false
        onShowInfo()
      },
      onCreatePlaylist = {
        showActions = false
        onCreatePlaylist()
      },
    )
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PlayerActionsSheet(
  track: CatalogTrack,
  onDismiss: () -> Unit,
  onPlayNext: () -> Unit,
  onSaveToPlaylist: () -> Unit,
  onShowQueue: () -> Unit,
  onAddToQueue: () -> Unit,
  onOpenAlbum: () -> Unit,
  onOpenArtist: () -> Unit,
  onOpenArtists: List<Pair<String, () -> Unit>> = emptyList(),
  onShowCredits: () -> Unit,
  onShowLyrics: () -> Unit,
  onShowQuality: () -> Unit,
  onShowInfo: () -> Unit,
  onCreatePlaylist: () -> Unit,
  onDownload: (() -> Unit)? = null,
  onRemoveLocal: (() -> Unit)? = null,
) {
  ModalBottomSheet(onDismissRequest = onDismiss) {
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
      Column(
        Modifier.fillMaxWidth().widthIn(max = 560.dp)
          .verticalScroll(rememberScrollState())
          .padding(start = 20.dp, end = 20.dp, bottom = 28.dp),
      ) {
        Row(verticalAlignment = Alignment.Top) {
          Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
              Text(
                trackDisplayTitle(track, LocalAlternateTitleMode.current),
                style = MaterialTheme.typography.titleLarge,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
              )
              if (isExplicit(track)) {
                ExplicitBadge(modifier = Modifier.padding(start = 6.dp), size = 18.dp)
              }
            }
            Spacer(Modifier.height(4.dp))
            Text(
              listOfNotNull(
                displayArtist(track).takeIf { it.isNotBlank() },
                track.durationMs?.takeIf { it > 0 }?.let(::formatTime),
              ).joinToString(" \u00b7 "),
              style = MaterialTheme.typography.bodyMedium,
              color = MaterialTheme.colorScheme.onSurfaceVariant,
              maxLines = 1,
              overflow = TextOverflow.Ellipsis,
            )
          }
          IconButton(onClick = onDismiss) {
            Icon(Icons.Filled.Close, contentDescription = "Close track actions")
          }
        }
        Spacer(Modifier.height(16.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
          PlayerActionTile(
            icon = Icons.Filled.SkipNext,
            label = "Play next",
            onClick = onPlayNext,
            modifier = Modifier.weight(1f),
          )
          PlayerActionTile(
            icon = Icons.Filled.PlaylistAdd,
            label = "Save to playlist",
            onClick = onSaveToPlaylist,
            modifier = Modifier.weight(1f),
          )
          if (onDownload != null) {
            PlayerActionTile(
              icon = Icons.Filled.Download,
              label = "Download",
              onClick = onDownload,
              modifier = Modifier.weight(1f),
            )
          } else if (onRemoveLocal == null && track.localUri == null) {
            PlayerActionTile(
              icon = Icons.Filled.Download,
              label = "Download",
              detail = "Offline",
              enabled = false,
              onClick = {},
              modifier = Modifier.weight(1f),
            )
          }
        }
        Spacer(Modifier.height(18.dp))
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.3f))
        PlayerActionRow(Icons.Filled.QueueMusic, "Up next", onShowQueue)
        PlayerActionRow(Icons.Filled.PlaylistAdd, "Add to queue", onAddToQueue)
        onRemoveLocal?.let { PlayerActionRow(Icons.Filled.OfflinePin, "Remove offline copy", it) }
        PlayerActionRow(Icons.Filled.Album, "Go to ${track.album.ifBlank { "album" }}", onOpenAlbum)
        if (onOpenArtists.isNotEmpty()) {
          onOpenArtists.forEach { (name, action) -> PlayerActionRow(Icons.Filled.Person, "Go to $name", action) }
        } else {
          PlayerActionRow(Icons.Filled.Person, "Go to ${displayArtist(track).ifBlank { "artist" }}", onOpenArtist)
        }
        PlayerActionRow(Icons.Filled.Person, "View credits", onShowCredits)
        PlayerActionRow(Icons.Filled.Lyrics, "Lyrics", onShowLyrics)
        PlayerActionRow(Icons.Filled.GraphicEq, "Playback quality", onShowQuality)
        PlayerActionRow(Icons.Filled.Info, "Track info", onShowInfo)
        PlayerActionRow(Icons.Filled.PlaylistAdd, "Create playlist", onCreatePlaylist)
      }
    }
  }
}

@Composable
private fun PlayerActionTile(
  icon: ImageVector,
  label: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  enabled: Boolean = true,
  detail: String = "",
) {
  val colors = MaterialTheme.colorScheme
  val ink = if (enabled) colors.onSurface else colors.onSurfaceVariant.copy(alpha = 0.55f)
  Column(
    modifier = modifier
      .clip(RoundedCornerShape(18.dp))
      .background(colors.surfaceVariant.copy(alpha = 0.55f))
      .clickable(enabled = enabled, onClick = onClick)
      .heightIn(min = 92.dp)
      .padding(horizontal = 8.dp, vertical = 14.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.Center,
  ) {
    Icon(icon, contentDescription = null, tint = if (enabled) colors.primary else ink)
    Spacer(Modifier.height(8.dp))
    Text(
      label,
      style = MaterialTheme.typography.labelMedium,
      color = ink,
      textAlign = TextAlign.Center,
      maxLines = 2,
      overflow = TextOverflow.Ellipsis,
    )
    if (detail.isNotBlank()) {
      Text(
        detail,
        style = MaterialTheme.typography.labelSmall,
        color = colors.onSurfaceVariant,
        textAlign = TextAlign.Center,
        maxLines = 1,
      )
    }
  }
}

@Composable
private fun PlayerActionRow(
  icon: ImageVector,
  label: String,
  onClick: () -> Unit,
) {
  val colors = MaterialTheme.colorScheme
  Row(
    Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 14.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Icon(icon, contentDescription = null, tint = colors.onSurfaceVariant)
    Text(
      label,
      modifier = Modifier.padding(start = 16.dp),
      style = MaterialTheme.typography.bodyLarge,
      color = colors.onSurface,
    )
  }
}

@Composable
private fun PlayerArtwork(
  art: ImageBitmap?,
  size: Dp,
  onPrevious: () -> Unit,
  onNext: () -> Unit,
  modifier: Modifier = Modifier,
) {
  var swipeOffset by remember { mutableFloatStateOf(0f) }
  var swipeActive by remember { mutableStateOf(false) }
  val renderedOffset by animateFloatAsState(
    targetValue = swipeOffset,
    animationSpec = if (swipeActive) tween(0) else spring(stiffness = Spring.StiffnessMediumLow),
    label = "artwork-swipe",
  )
  val currentPrevious = rememberUpdatedState(onPrevious)
  val currentNext = rememberUpdatedState(onNext)
  val swipeThreshold = with(LocalDensity.current) { 64.dp.toPx() }
  Box(modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
    Surface(
      shape = RoundedCornerShape(10.dp),
      color = Color.Black.copy(alpha = 0.25f),
      // No elevation shadow: its down-right offset made the centred loading
      // disc read as off-centre inside the square.
      modifier = Modifier.size(size)
        .graphicsLayer {
          translationX = renderedOffset
          rotationZ = renderedOffset / this.size.width.coerceAtLeast(1f) * 3f
        }
        .testTag("player-track-swipe")
        .pointerInput(swipeThreshold) {
          var distance = 0f
          detectHorizontalDragGestures(
            onDragStart = {
              distance = 0f
              swipeActive = true
            },
            onDragCancel = {
              distance = 0f
              swipeActive = false
              swipeOffset = 0f
            },
            onDragEnd = {
              val action = when {
                distance <= -swipeThreshold -> currentNext.value
                distance >= swipeThreshold -> currentPrevious.value
                else -> null
              }
              distance = 0f
              swipeActive = false
              swipeOffset = 0f
              action?.invoke()
            },
            onHorizontalDrag = { change, amount ->
              change.consume()
              distance += amount
              swipeOffset = (swipeOffset + amount).coerceIn(-this.size.width.toFloat(), this.size.width.toFloat())
            },
          )
        },
    ) {
      if (art != null) {
        Image(
          bitmap = art,
          contentDescription = "Album artwork",
          contentScale = ContentScale.Fit,
          modifier = Modifier.fillMaxSize(),
        )
      } else {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
          // A symmetric disc mark keeps the loading placeholder visually
          // centred; the music-note glyph's stem shifts its apparent centre.
          Icon(
            Icons.Filled.Album,
            contentDescription = "Loading album artwork",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(48.dp),
          )
        }
      }
    }
  }
}

@Composable
private fun PlayerDetails(
  track: CatalogTrack,
  playback: PlaybackUi,
  controller: MediaController?,
  showAlbumYear: Boolean = true,
  onOpenArtist: (String) -> Unit,
  onOpenAlbum: () -> Unit,
  onShowLyrics: () -> Unit,
  onShowInfo: () -> Unit,
  onShowPanel: () -> Unit = onShowInfo,
  gesturesEnabled: Boolean = true,
  compact: Boolean = false,
  modifier: Modifier = Modifier,
) {
  Column(modifier.fillMaxWidth().padding(horizontal = 24.dp)) {
    val alternateMode = LocalAlternateTitleMode.current
    val shownTitle = trackDisplayTitle(track, alternateMode)
    val alternateTitle = trackAlternateTitle(track, alternateMode)
    val titleStyle = MaterialTheme.typography.headlineMedium
    // Let the title take one line unless it actually needs two. Reserving a
    // second line for every track leaves a visible gap under short titles.
    val titleSize = when {
      compact && shownTitle.length > 40 -> 20.sp
      compact -> 22.sp
      shownTitle.length > 52 -> 22.sp
      shownTitle.length > 36 -> 24.sp
      else -> titleStyle.fontSize
    }
    val titleLineSp = if (titleStyle.lineHeight == TextUnit.Unspecified) {
      titleSize.value * 1.3f
    } else {
      titleStyle.lineHeight.value
    }
    val bodyLineSp = MaterialTheme.typography.bodyLarge.lineHeight.let {
      if (it == TextUnit.Unspecified) MaterialTheme.typography.bodyLarge.fontSize.value * 1.3f else it.value
    }
    // Reserve the two-line title budget around the whole metadata block. The
    // artwork and controls stay fixed, while short metadata is centred as one
    // group instead of opening a gap between the title and artist.
    val metadataFrameHeight = with(LocalDensity.current) {
      val extra = if (alternateTitle != null) bodyLineSp else 0f
      if (compact) (titleLineSp * 1.55f + bodyLineSp * 1.45f + extra + 2f).sp.toDp()
      else (titleLineSp * 2f + bodyLineSp * 2f + extra + 6f).sp.toDp()
    }
    val metadata: @Composable () -> Unit = {
      Column(Modifier.fillMaxWidth()) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
          val titleWidth = with(LocalDensity.current) { maxWidth.roundToPx() }
          val measuredTitle = rememberTextMeasurer().measure(
            text = AnnotatedString(shownTitle),
            style = titleStyle.copy(fontSize = titleSize),
            maxLines = Int.MAX_VALUE,
            softWrap = true,
            constraints = Constraints(maxWidth = titleWidth),
          )
          // Two lines are always preferred. Only a title that genuinely needs
          // a third line becomes a single-line marquee.
          val titleOverflows = measuredTitle.lineCount > 2
          Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Text(
              shownTitle,
              style = titleStyle.copy(fontSize = titleSize),
              color = MaterialTheme.colorScheme.onSurface,
              maxLines = if (titleOverflows) 1 else 2,
              softWrap = !titleOverflows,
              overflow = if (titleOverflows) TextOverflow.Clip else TextOverflow.Ellipsis,
              modifier = Modifier.weight(1f, fill = false).then(
                if (titleOverflows) {
                  Modifier.basicMarquee(
                    iterations = Int.MAX_VALUE,
                    initialDelayMillis = 1_200,
                    repeatDelayMillis = 2_000,
                    velocity = 30.dp,
                  )
                } else {
                  Modifier
                },
              ),
            )
            if (isExplicit(track)) {
              ExplicitBadge(
                modifier = Modifier.padding(start = 8.dp),
                size = 18.dp,
              )
            }
          }
        }
        if (alternateTitle != null) {
          Text(
            alternateTitle,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.fillMaxWidth().padding(top = 2.dp),
          )
        }
        val album = track.album.trim()
        val hasArtist = track.artistCredits.credits.isNotEmpty() || displayArtist(track).isNotBlank()
        if (hasArtist) {
          ArtistCreditText(
            track = track,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            onOpenArtist = onOpenArtist,
            modifier = Modifier.fillMaxWidth().padding(top = if (compact) 6.dp else 4.dp),
            maxLines = 2,
            scrollOnOverflow = true,
          )
        }
        if (album.isNotBlank()) {
          val albumLabel = album + (
            if (showAlbumYear) track.year?.let { " ($it)" } ?: "" else ""
            )
          Text(
            albumLabel,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyLarge,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Clip,
            modifier = Modifier.fillMaxWidth().padding(top = if (compact) 4.dp else 2.dp)
              .basicMarquee(
                iterations = Int.MAX_VALUE,
                initialDelayMillis = 1_500,
                repeatDelayMillis = 2_000,
                velocity = 30.dp,
              )
              .clickable(onClick = onOpenAlbum),
          )
        }
      }
    }
    if (compact) {
      // Landscape gets its own flexible metadata stage: the chips stay close
      // to the header, controls dock at the bottom, and title/artist/album
      // centre in the space between. Long metadata scrolls inside this stage
      // instead of pushing controls off-screen or squeezing the rows together.
      Box(
        Modifier.weight(1f).fillMaxWidth(),
        contentAlignment = Alignment.CenterStart,
      ) {
        Column(
          Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
        ) {
          metadata()
        }
      }
    } else {
      // Reserve the two-line title budget around the whole metadata block. The
      // artwork and controls stay fixed, while short metadata is centred as one
      // group instead of opening a gap between the title and artist.
      Box(
        Modifier.fillMaxWidth().heightIn(min = metadataFrameHeight),
        contentAlignment = Alignment.CenterStart,
      ) {
        metadata()
      }
    }
    SeekBar(playback, controller, Modifier.padding(top = if (compact) 6.dp else 8.dp))
    Transport(playback, controller, Modifier.padding(top = if (compact) 0.dp else 2.dp))
    if (!compact) {
      PlayerPanelHandle(
        onOpen = onShowPanel,
        enabled = gesturesEnabled,
        modifier = Modifier.padding(top = 6.dp),
      )
    }
  }
}

@Composable
private fun PlayerPanelHandle(
  onOpen: () -> Unit,
  enabled: Boolean = true,
  modifier: Modifier = Modifier,
) {
  val threshold = with(LocalDensity.current) { 36.dp.toPx() }
  var drag by remember { mutableFloatStateOf(0f) }
  Box(
    modifier.fillMaxWidth().heightIn(min = 48.dp)
      .semantics { contentDescription = "Swipe up for info, lyrics and credits" }
      .pointerInput(onOpen, enabled) {
        if (!enabled) return@pointerInput
        detectVerticalDragGestures(
          onDragStart = { drag = 0f },
          onDragCancel = { drag = 0f },
          onDragEnd = {
            if (drag <= -threshold) onOpen()
            drag = 0f
          },
          onVerticalDrag = { change, amount ->
            change.consume()
            drag += amount
          },
        )
      },
    contentAlignment = Alignment.Center,
  ) {
    Box(
      Modifier.width(44.dp).height(4.dp)
        .background(MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f),
          RoundedCornerShape(2.dp)),
    )
  }
}

@Composable
private fun QualityChip(
  track: CatalogTrack,
  quality: StreamQuality,
  buffering: Boolean,
  downloading: Boolean = false,
  downloadingPercent: Int? = null,
  deviceName: String,
  onDeviceClick: () -> Unit,
  onClick: () -> Unit,
) {
  Row(
    modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Surface(
      shape = RoundedCornerShape(50),
      color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.07f),
      modifier = Modifier.heightIn(min = 48.dp).clickable(onClick = onClick),
    ) {
      Row(
        modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          if (quality == StreamQuality.Mobile) "AAC · 256 kbps" else sourceQuality(track),
          color = MaterialTheme.colorScheme.onSurface,
          style = MaterialTheme.typography.labelMedium,
        )
        if (quality == StreamQuality.Original && isHiRes(track)) {
          Spacer(Modifier.width(8.dp))
          Text("HI-RES", color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelSmall)
        }
        if (quality == StreamQuality.Original && track.format.isNotBlank()) {
          Spacer(Modifier.width(8.dp))
          Text(
            track.format,
            color = MaterialTheme.colorScheme.primary,
            style = MaterialTheme.typography.labelSmall,
          )
        }
        if (downloading) {
          Spacer(Modifier.width(8.dp))
          CircularProgressIndicator(
            modifier = Modifier.size(14.dp),
            strokeWidth = 2.dp,
            color = MaterialTheme.colorScheme.primary,
          )
          downloadingPercent?.let { percent ->
            Spacer(Modifier.width(4.dp))
            Text(
              "$percent%",
              color = MaterialTheme.colorScheme.primary,
              style = MaterialTheme.typography.labelSmall,
            )
          }
        } else if (track.localUri != null) {
          Spacer(Modifier.width(8.dp))
          DownloadStateIcon(
            state = CollectionDownloadState.Downloaded,
            description = "Downloaded and available offline",
            size = 16.dp,
            modifier = Modifier,
          )
        }
        Spacer(Modifier.width(4.dp))
        Icon(
          Icons.Filled.KeyboardArrowDown,
          contentDescription = null,
          tint = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.size(16.dp),
        )
      }
    }
    if (buffering) {
      Spacer(Modifier.width(10.dp))
      CircularProgressIndicator(modifier = Modifier.size(14.dp), strokeWidth = 2.dp)
    }
    Spacer(Modifier.width(8.dp))
    Surface(
      shape = RoundedCornerShape(50),
      color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.07f),
      modifier = Modifier.weight(1f).widthIn(max = 190.dp).heightIn(min = 48.dp).clickable(onClick = onDeviceClick),
    ) {
      Row(
        modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Icon(
          Icons.Filled.Smartphone,
          contentDescription = null,
          tint = MaterialTheme.colorScheme.primary,
          modifier = Modifier.size(16.dp),
        )
        Spacer(Modifier.width(6.dp))
        Text(
          deviceName.trim().ifBlank { "This phone" },
          color = MaterialTheme.colorScheme.onSurface,
          style = MaterialTheme.typography.labelMedium,
          maxLines = 1,
          overflow = TextOverflow.Ellipsis,
        )
      }
    }
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QualitySheet(
  track: CatalogTrack,
  quality: StreamQuality,
  onSelect: (StreamQuality) -> Unit,
  onDismiss: () -> Unit,
) {
  ModalBottomSheet(
    onDismissRequest = onDismiss,
    containerColor = MaterialTheme.colorScheme.surfaceVariant,
  ) {
    Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 28.dp)) {
      Text("Streaming quality", style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.onSurface)
      Text(
        "Original sends the source file. Mobile converts it on the desktop to AAC.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.padding(top = 4.dp, bottom = 12.dp),
      )
      QualityOption(
        label = "Original",
        detail = sourceSummary(track),
        selected = quality == StreamQuality.Original,
        onClick = { onSelect(StreamQuality.Original) },
      )
      QualityOption(
        label = "Mobile",
        detail = "AAC · 256 kbps",
        selected = quality == StreamQuality.Mobile,
        onClick = { onSelect(StreamQuality.Mobile) },
      )
      Text(
        "Downloads will use the selected profile when downloads land.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.labelSmall,
        modifier = Modifier.padding(top = 12.dp),
      )
    }
  }
}

@Composable
private fun QualityOption(
  label: String,
  detail: String,
  selected: Boolean,
  onClick: () -> Unit,
) {
  Row(
    modifier = Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 12.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Column(Modifier.weight(1f)) {
      Text(label, color = MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.bodyLarge)
      Text(detail, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
    }
    if (selected) {
      Icon(Icons.Filled.Check, contentDescription = "Selected", tint = MaterialTheme.colorScheme.primary)
    }
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LyricsSheet(onDismiss: () -> Unit) {
  ModalBottomSheet(onDismissRequest = onDismiss) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 12.dp)) {
      Text("Lyrics", style = MaterialTheme.typography.headlineSmall,
        color = MaterialTheme.colorScheme.onSurface)
      Text(
        "No lyrics available yet. Local and synchronized lyrics will arrive in the next player update.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.padding(top = 12.dp, bottom = 32.dp),
      )
    }
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TrackInfoSheet(
  track: CatalogTrack,
  onDismiss: () -> Unit,
  onOpenArtist: ((String) -> Unit)? = null,
) {
  ModalBottomSheet(onDismissRequest = onDismiss) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 12.dp)) {
      Text("Track info", style = MaterialTheme.typography.headlineSmall,
        color = MaterialTheme.colorScheme.onSurface)
      Text("Library metadata and source audio properties",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.padding(top = 4.dp, bottom = 16.dp))
      TrackInfoFields(track, onOpenArtist)
      Text(
        "Playback output is not measured in this build.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.padding(top = 16.dp, bottom = 32.dp),
      )
    }
  }
}

@Composable
private fun TrackInfoFields(
  track: CatalogTrack,
  onOpenArtist: ((String) -> Unit)? = null,
) {
  Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
    val alternateMode = LocalAlternateTitleMode.current
    InfoRow("Title", trackDisplayTitle(track, alternateMode))
    trackAlternateTitle(track, alternateMode)?.let { alternate ->
      InfoRow(if (alternateMode == AlternateTitleMode.Primary) "Original title" else "Alternate title", alternate)
    }
    MetadataPerformerRow("Performers", trackPerformerChipNames(track), onOpenArtist)
    InfoRow("Album", track.album)
    InfoRow("Format", track.format)
    InfoRow("Source", if (track.localUri != null) "On this device" else "Desktop library")
    track.discNumber?.let { if (it > 0) InfoRow("Disc", "$it") }
    track.trackNumber?.let { if (it > 0) InfoRow("Track", "$it") }
    track.bitDepth?.let { InfoRow("Bit depth", "$it-bit") }
    track.sampleRateHz?.let { InfoRow("Sample rate", formatSampleRate(it)) }
    track.bitRateKbps?.let { InfoRow("Bitrate", "$it kbps") }
    track.channels?.let { InfoRow("Channels", if (it == 2) "Stereo" else "$it") }
    InfoRow("Size", formatBytes(track.sizeBytes))
    track.durationMs?.let { InfoRow("Duration", formatTime(it)) }
  }
}

internal fun creditRoleLabel(role: String): String = when (role.trim().lowercase()) {
  "composer", "writer", "songwriter" -> "Songwriter"
  "lyricist" -> "Lyricist"
  "producer" -> "Producer"
  "executive producer" -> "Executive producer"
  "co-producer" -> "Co-producer"
  "vocal", "vocals" -> "Vocals"
  "performer" -> "Performer"
  "instrument" -> "Instrument"
  else -> role.replaceFirstChar { it.uppercase() }
}

internal fun creditRoleOrder(role: String): Int = when (role) {
  "Songwriter" -> 0
  "Lyricist" -> 1
  "Producer" -> 2
  "Executive producer" -> 3
  "Co-producer" -> 4
  "Performer" -> 5
  "Vocals" -> 6
  "Instrument" -> 7
  else -> 20
}

@Composable
private fun PlayerPanelCredits(
  track: CatalogTrack,
  credits: TrackCreditsReply?,
  loading: Boolean,
  error: String?,
  onOpenArtist: ((String) -> Unit)? = null,
) {
  val localPerformers = trackPerformerChipNames(track)
  if (loading || credits == null || credits.status == "pending") {
    Column(Modifier.padding(top = 8.dp)) {
      if (localPerformers.isNotEmpty()) {
        MetadataPerformerRow("Performers", localPerformers, onOpenArtist)
      }
      Text(
        "Using local credits; detailed MusicBrainz credits are updating in the background.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.padding(top = 6.dp),
      )
    }
    return
  }
  if (credits.status != "found") {
    Column(Modifier.padding(top = 8.dp)) {
      if (localPerformers.isNotEmpty()) {
        MetadataPerformerRow("Performers", localPerformers, onOpenArtist)
      }
      Text(
        "Showing local credits. Detailed MusicBrainz credits are not available right now.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
        modifier = Modifier.padding(top = 6.dp),
      )
    }
    return
  }
  Column(Modifier.padding(top = 8.dp)) {
    val performers = creditPerformerChipNames(credits.performers)
      .ifEmpty { localPerformers }
    MetadataPerformerRow("Performers", performers, onOpenArtist)
    val grouped = credits.credits.groupBy { creditRoleLabel(it.role) }
    grouped.entries
      .sortedWith(compareBy({ creditRoleOrder(it.key) }, { it.key }))
      .forEach { (role, entries) ->
        val names = entries
          .map { entry ->
            val name = displayCreditText(entry.name)
            if (entry.detail.isBlank()) name else "$name (${entry.detail})"
          }
          .distinct()
        InfoRow(role, names.joinToString(" \u00b7 "))
      }
    if (credits.releaseTitle.isNotBlank()) InfoRow("Release", credits.releaseTitle)
    if (credits.label.isNotBlank()) InfoRow("Label", credits.label)
    if (credits.releaseDate.isNotBlank()) InfoRow("Release date", credits.releaseDate)
    if (credits.country.isNotBlank()) {
      val country = if (credits.countryName.isBlank()) {
        credits.country
      } else {
        "${credits.country} (${credits.countryName})"
      }
      InfoRow("Country", country)
    }
    if (credits.releaseType.isNotBlank()) InfoRow("Release type", credits.releaseType)
    if (credits.barcode.isNotBlank()) InfoRow("Barcode", credits.barcode)
    if (track.composer?.isNotBlank() == true && grouped.keys.none { it.contains("composer", ignoreCase = true) }) {
      InfoRow("Composer (tags)", track.composer)
    }
    Text(
      "Credits: ${credits.attribution.ifBlank { "MusicBrainz" }}",
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.labelSmall,
      modifier = Modifier.padding(top = 14.dp),
    )
  }
}

@Composable
private fun InfoRow(label: String, value: String, trailing: @Composable (() -> Unit)? = null) {
  if (value.isBlank()) return
  Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
    Text(
      label,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.labelMedium,
      modifier = Modifier.width(92.dp),
    )
    Text(value, color = MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.bodyMedium)
    if (trailing != null) {
      Spacer(Modifier.width(6.dp))
      trailing()
    }
  }
}

private fun openBluetoothSettings(context: Context) {
  runCatching {
    context.startActivity(
      Intent(Settings.ACTION_BLUETOOTH_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
    )
  }
}

private fun openCastSettings(context: Context) {
  runCatching {
    context.startActivity(
      Intent(Settings.ACTION_CAST_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
    )
  }.onFailure {
    runCatching {
      context.startActivity(
        Intent(Settings.ACTION_WIRELESS_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
      )
    }
  }
}

private fun shareTrack(context: Context, track: CatalogTrack) {
  val detail = listOf(displayArtist(track), track.album).filter { it.isNotBlank() }.joinToString(" · ")
  val text =
    buildString {
      append(track.title)
      if (detail.isNotBlank()) append(" — ").append(detail)
      append(" · via Eternal")
    }
  val intent = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
  context.startActivity(Intent.createChooser(intent, "Share track"))
}

private fun formatSampleRate(hz: Int): String {
  val khz = hz / 1000.0
  return if (khz == khz.toInt().toDouble()) "${khz.toInt()} kHz" else "%.1f kHz".format(khz)
}

private fun sourceQuality(track: CatalogTrack): String {
  val parts =
    buildList {
      track.bitDepth?.let { add("$it-bit") }
      track.sampleRateHz?.let { add(formatSampleRate(it)) }
    }
  return parts.joinToString(" / ").ifBlank { track.format.ifBlank { "Original" } }
}

private fun sourceSummary(track: CatalogTrack): String =
  listOf(track.format, sourceQuality(track))
    .filter { it.isNotBlank() }
    .distinct()
    .joinToString(" · ")

private fun isHiRes(track: CatalogTrack): Boolean =
  (track.bitDepth ?: 0) >= 24 || (track.sampleRateHz ?: 0) > 48_000

private fun formatBytes(bytes: Long): String =
  when {
    bytes >= 1_048_576L -> "%.1f MB".format(bytes / 1_048_576f)
    bytes >= 1024L -> "%.0f KB".format(bytes / 1024f)
    else -> "$bytes B"
  }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SeekBar(
  playback: PlaybackUi,
  controller: MediaController?,
  modifier: Modifier = Modifier,
) {
  var dragging by remember { mutableStateOf(false) }
  var dragPosition by remember { mutableFloatStateOf(0f) }
  val duration = playback.durationMs.coerceAtLeast(0)
  val position = if (dragging) dragPosition.toLong() else playback.positionMs
  val sliderMax = duration.coerceAtLeast(1).toFloat()
  val thumbSize = 10.dp
  val enabled = controller != null && duration > 0
  Column(modifier.fillMaxWidth()) {
    Slider(
      value = position.coerceIn(0L, duration.coerceAtLeast(1)).toFloat(),
      onValueChange = {
        dragging = true
        dragPosition = it
      },
      onValueChangeFinished = {
        controller?.seekTo(dragPosition.toLong())
        dragging = false
      },
      valueRange = 0f..sliderMax,
      enabled = enabled,
      thumb = {
        // Keep Material's thumb spacing and input handling. The visible
        // thumb is drawn in the track slot on the rail's exact centerline.
        Spacer(Modifier.size(thumbSize))
      },
      track = { slider ->
        val ink = MaterialTheme.colorScheme.onSurface
        val active = if (enabled) ink else ink.copy(alpha = 0.38f)
        SeekTrack(
          fraction = if (duration > 0) slider.value / sliderMax else 0f,
          inactiveColor = ink.copy(alpha = 0.23f),
          activeColor = active,
          thumbColor = active,
          thumbSize = thumbSize,
          modifier = Modifier.fillMaxWidth().height(thumbSize),
        )
      },
      modifier = Modifier.fillMaxWidth().height(48.dp),
    )
    Row(Modifier.fillMaxWidth()) {
      Text(
        formatTime(position),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
      )
      Spacer(Modifier.weight(1f))
      Text(
        "-" + formatTime((duration - position).coerceAtLeast(0)),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodySmall,
      )
    }
  }
}

@Composable
private fun Transport(
  playback: PlaybackUi,
  controller: MediaController?,
  modifier: Modifier = Modifier,
) {
  val context = LocalContext.current
  Row(
    modifier = modifier.fillMaxWidth(),
    horizontalArrangement = Arrangement.SpaceEvenly,
    verticalAlignment = Alignment.CenterVertically,
  ) {
    PlayerModeButton(
      active = playback.shuffle,
      contentDescription = if (playback.shuffle) "Shuffle on" else "Shuffle off",
      onClick = { controller?.let { it.shuffleModeEnabled = !playback.shuffle } },
      enabled = controller != null,
    ) {
      Icon(
        painterResource(R.drawable.eternal_shuffle),
        contentDescription = null,
        tint = modeIconTint(playback.shuffle),
      )
    }
    IconButton(
      onClick = { controller.previousOrRestart() },
      enabled = controller != null && playback.mediaId != null,
    ) {
      Icon(Icons.Filled.SkipPrevious, contentDescription = "Previous")
    }
    FilledIconButton(
      onClick = { if (playback.isPlaying) controller?.pause() else playOrRetry(controller, context) },
      enabled = controller != null,
      shape = RoundedCornerShape(28.dp),
      modifier = Modifier.width(104.dp).height(56.dp),
      colors =
        IconButtonDefaults.filledIconButtonColors(
          containerColor = MaterialTheme.colorScheme.primary,
          contentColor = MaterialTheme.colorScheme.background,
        ),
    ) {
      Icon(
        if (playback.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
        contentDescription = if (playback.isPlaying) "Pause" else "Play",
        modifier = Modifier.size(30.dp),
      )
    }
    IconButton(
      onClick = { controller?.seekToNextMediaItem() },
      enabled = controller != null && playback.hasNext,
    ) {
      Icon(Icons.Filled.SkipNext, contentDescription = "Next")
    }
    PlayerModeButton(
      active = playback.repeatMode != Player.REPEAT_MODE_OFF,
      contentDescription = when (playback.repeatMode) {
        Player.REPEAT_MODE_ONE -> "Repeat one"
        Player.REPEAT_MODE_ALL -> "Repeat all"
        else -> "Repeat off"
      },
      onClick = {
        controller?.repeatMode =
          when (playback.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
          }
      },
      enabled = controller != null,
    ) {
      Box(contentAlignment = Alignment.Center) {
        Icon(
          painterResource(R.drawable.eternal_repeat),
          contentDescription = null,
          tint = modeIconTint(playback.repeatMode != Player.REPEAT_MODE_OFF),
        )
        if (playback.repeatMode == Player.REPEAT_MODE_ONE) {
          Text(
            "1",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.background,
            modifier = Modifier
              .align(Alignment.BottomEnd)
              .background(MaterialTheme.colorScheme.onSurface, CircleShape)
              .padding(horizontal = 3.dp, vertical = 1.dp),
          )
        }
      }
    }
  }
}

@Composable
private fun modeIconTint(active: Boolean): Color =
  if (active) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant

@Composable
private fun PlayerModeButton(
  active: Boolean,
  contentDescription: String,
  onClick: () -> Unit,
  enabled: Boolean,
  content: @Composable () -> Unit,
) {
  IconButton(
    onClick = onClick,
    enabled = enabled,
    modifier = Modifier.semantics { this.contentDescription = contentDescription },
  ) {
    Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) {
      content()
      if (active) {
        Box(
          Modifier
            .align(Alignment.BottomCenter)
            .offset(y = 8.dp)
            .size(3.dp)
            .background(MaterialTheme.colorScheme.onSurface, CircleShape),
        )
      }
    }
  }
}

/** Remove every other queue entry without replacing, seeking or preparing the current item. */
internal fun clearUpNext(player: Player) {
  val count = player.mediaItemCount
  val current = player.currentMediaItemIndex
  if (current !in 0 until count) {
    player.clearMediaItems()
    return
  }
  if (current + 1 < count) player.removeMediaItems(current + 1, count)
  if (current > 0) player.removeMediaItems(0, current)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QueueSheet(
  controller: MediaController?,
  onDismiss: () -> Unit,
  mixEnabled: Boolean = false,
  onToggleMix: () -> Unit = {},
) {
  if (controller == null) return
  val playback = rememberPlaybackUi(controller)
  val count = playback.mediaItemCount
  val current = playback.currentIndex
  var queueOrder by remember(controller) {
    mutableStateOf(controller.sessionExtras.getIntArray(PLAYBACK_QUEUE_ORDER_KEY))
  }
  LaunchedEffect(controller) {
    while (true) {
      val next = controller.sessionExtras.getIntArray(PLAYBACK_QUEUE_ORDER_KEY)
      if (queueOrder == null || !queueOrder!!.contentEquals(next)) queueOrder = next
      delay(250)
    }
  }
  val displayOrder = upcomingQueueOrder(queueOrder, count, current, playback.repeatMode)
  var menuIndex by remember { mutableStateOf<Int?>(null) }
  ModalBottomSheet(
    onDismissRequest = onDismiss,
    containerColor = MaterialTheme.colorScheme.surfaceVariant,
  ) {
    Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 28.dp)) {
      Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("Up Next", style = MaterialTheme.typography.titleLarge,
          color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f))
        TextButton(
          onClick = { clearUpNext(controller) },
          enabled = count > if (current in 0 until count) 1 else 0,
          colors = ButtonDefaults.textButtonColors(contentColor =
            if (MaterialTheme.colorScheme.surface.luminance() > 0.5f)
              com.leaktechnologies.eternal.ui.theme.EternalCautionInk
            else com.leaktechnologies.eternal.ui.theme.EternalCautionOnDark),
        ) { Text("Clear Up Next") }
      }
      Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          "Continue with Mix after this queue",
          color = MaterialTheme.colorScheme.onSurface,
          style = MaterialTheme.typography.bodyMedium,
          modifier = Modifier.weight(1f),
        )
        Checkbox(checked = mixEnabled, onCheckedChange = { onToggleMix() })
      }
      if (count == 0) {
        Text("Nothing queued.", color = MaterialTheme.colorScheme.onSurfaceVariant)
      } else if (displayOrder.size <= 1) {
        Text("Nothing else queued. The current song keeps playing.",
          color = MaterialTheme.colorScheme.onSurfaceVariant)
      }
      if (count > 0 && displayOrder.isNotEmpty()) {
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
          items(displayOrder.size) { position ->
            val index = displayOrder[position]
            val item = controller.getMediaItemAt(index)
            val title = item.mediaMetadata.title?.toString().orEmpty().ifBlank { "Untitled" }
            val artist = item.mediaMetadata.artist?.toString().orEmpty()
            val disc = item.mediaMetadata.discNumber ?: 0
            val previousIndex = displayOrder.getOrNull(position - 1)
            val previous = previousIndex?.let { controller.getMediaItemAt(it) }
            val previousDisc = previous?.mediaMetadata?.discNumber ?: 0
            // Up Next is a mixed queue. Disc headings only make sense when the
            // previous item belongs to the same release; otherwise every new
            // album can start another misleading "Disc 1".
            val sameAlbum = previous != null &&
              previous.mediaMetadata.albumTitle?.toString() == item.mediaMetadata.albumTitle?.toString() &&
              previous.mediaMetadata.albumArtist?.toString() == item.mediaMetadata.albumArtist?.toString()
            Column {
            if (sameAlbum && disc > 1 && disc != previousDisc) {
              Text(
                "Disc $disc",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.labelLarge,
                modifier = Modifier.padding(top = 12.dp, bottom = 2.dp),
              )
            }
            Row(
              modifier =
                Modifier.fillMaxWidth()
                  .clickable {
                    controller.seekTo(index, 0)
                    onDismiss()
                  }
                  .padding(vertical = 10.dp),
              verticalAlignment = Alignment.CenterVertically,
            ) {
              item.mediaMetadata.trackNumber?.let { number ->
                Text(
                  number.toString().padStart(2, '0'),
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                  style = MaterialTheme.typography.bodySmall,
                  modifier = Modifier.width(28.dp),
                )
              }
              Column(Modifier.weight(1f)) {
                Text(
                  title,
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                  color =
                    if (index == current) MaterialTheme.colorScheme.primary
                    else MaterialTheme.colorScheme.onSurface,
                  style = MaterialTheme.typography.bodyLarge,
                )
                if (artist.isNotBlank()) {
                  Text(
                    artist,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                  )
                }
              }
              if (index == current) {
                Text("Playing", color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelSmall)
              }
              IconButton(onClick = { menuIndex = index }) {
                Icon(Icons.Filled.MoreVert, contentDescription = "Queue actions")
              }
            }
            }
          }
        }
      }
    }
  }
  menuIndex?.takeIf { it in displayOrder }?.let { index ->
    val position = displayOrder.indexOf(index)
    val item = controller.getMediaItemAt(index)
    val title = item.mediaMetadata.title?.toString().orEmpty().ifBlank { "Untitled" }
    val artist = item.mediaMetadata.artist?.toString().orEmpty()
    QueueRowContextSheet(
      title = title,
      subtitle = artist,
      onDismiss = { menuIndex = null },
      actions = buildList {
        add(ContextActionItem("Play now", onClick = {
          controller.seekTo(index, 0)
          menuIndex = null
          onDismiss()
        }))
        if (index != current) {
          if (!playback.shuffle && position > 1) {
            add(ContextActionItem("Move up", onClick = {
              controller.moveMediaItem(index, index - 1)
              menuIndex = null
            }))
          }
          if (!playback.shuffle && position in 1 until displayOrder.lastIndex) {
            add(ContextActionItem("Move down", onClick = {
              controller.moveMediaItem(index, index + 1)
              menuIndex = null
            }))
          }
          add(ContextActionItem("Remove from queue", onClick = {
            controller.removeMediaItem(index)
            menuIndex = null
          }))
        }
      },
    )
  }
}

internal fun mediaItem(
  client: SyncClient,
  host: String,
  track: CatalogTrack,
  quality: StreamQuality,
): MediaItem =
  MediaItem.Builder()
    .setMediaId(track.id)
    .setUri(track.localUri ?: "${client.streamUrl(host, track.id)}?quality=${quality.query}")
    .setMediaMetadata(
      MediaMetadata.Builder()
        .setTitle(track.title)
        .setArtist(displayArtist(track))
        .setAlbumTitle(track.album)
        .setAlbumArtist(displayAlbumArtist(track))
        .apply { (track.localArtworkUri ?: if (track.localUri == null) client.artworkUrl(host, track.id, 512) else null)?.let { setArtworkUri(Uri.parse(it)) } }
        .apply {
          track.discNumber?.let { setDiscNumber(it) }
          track.trackNumber?.let { setTrackNumber(it) }
        }
        .build()
    )
    .build()

private fun formatTime(ms: Long): String {
  val total = (ms / 1000).coerceAtLeast(0)
  val hours = total / 3600
  val minutes = (total % 3600) / 60
  val seconds = total % 60
  return if (hours > 0) {
    "%d:%02d:%02d".format(hours, minutes, seconds)
  } else {
    "%d:%02d".format(minutes, seconds)
  }
}


/** Library revision; artwork cache entries are invalidated when artwork can change. */
private val LocalArtworkRevision = compositionLocalOf { 0L }

/** Host portrait revision; host portrait caches include this so overrides refresh. */
internal val LocalArtistPortraitRevision = compositionLocalOf { 0L }

private val artworkCache =
  object : LruCache<String, ImageBitmap>(24 * 1024) {
    override fun sizeOf(key: String, value: ImageBitmap): Int =
      ((value.width * value.height * 4) / 1024).coerceAtLeast(1)
  }
private val artworkBytes =
  object : LruCache<String, ByteArray>(8 * 1024 * 1024) {
    override fun sizeOf(key: String, value: ByteArray): Int = value.size
  }
/**
 * The best decoded cover for a track at any requested size. Detail and player
 * surfaces start from this while their sharper derivative loads, so opening a
 * page never shows an empty field just because the row cached a small thumb.
 */
private val artworkByTrack =
  object : LruCache<String, ImageBitmap>(12 * 1024) {
    override fun sizeOf(key: String, value: ImageBitmap): Int =
      ((value.width * value.height * 4) / 1024).coerceAtLeast(1)
  }

private fun artworkTrackKey(host: String, revision: Long, id: String): String =
  "$host|$revision|$id"
private val artworkMisses = java.util.Collections.synchronizedMap(mutableMapOf<String, Long>())
private val artworkPaletteCache = LruCache<String, ArtworkPalette>(64)
/** Visible cards may warm the portrait cache, but never as a provider burst. */
private val portraitFetchGate = Semaphore(1)
/** Keep background warming from starving visible cards or the host. */
private val artworkPrefetchGate = Semaphore(4)
/**
 * Bound concurrent visible-tile loads. A section switch composes a new screen
 * of covers at once; unbounded decodes/state updates were the source of the
 * multi-hundred-millisecond frames during TV navigation.
 */
private val artworkLoadGate = Semaphore(4)
@Volatile private var artworkDiskTrimmed = false
private val artworkDiskLock = Any()

private fun artworkDiskDir(context: Context): File =
  // Keep derivatives out of the evictable cache directory; they are expensive
  // to reconstruct over the network. No-backup storage keeps them private and
  // avoids cloud backup without making them a transient cache.
  File(context.noBackupFilesDir, "eternal-artwork-v4").apply { mkdirs() }.also { dir ->
    if (!artworkDiskTrimmed) {
      synchronized(artworkDiskLock) {
        if (!artworkDiskTrimmed) {
          trimArtworkDiskDirectory(dir, ARTWORK_DISK_LIMIT_BYTES)
          artworkDiskTrimmed = true
        }
      }
    }
  }

private fun artworkDiskKey(host: String, revision: Long, id: String, maxPx: Int): String {
  val digest = MessageDigest.getInstance("SHA-256")
    .digest("$host|$revision|$id|$maxPx".toByteArray(Charsets.UTF_8))
  return digest.joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }
}

private fun readArtworkDisk(
  context: Context,
  host: String,
  revision: Long,
  id: String,
  maxPx: Int,
): ByteArray? {
  val file = File(artworkDiskDir(context), "${artworkDiskKey(host, revision, id, maxPx)}.img")
  if (!file.isFile) return null
  val bytes = file.readBytes()
  file.setLastModified(System.currentTimeMillis())
  return bytes
}

private fun writeArtworkDisk(
  context: Context,
  host: String,
  revision: Long,
  id: String,
  maxPx: Int,
  bytes: ByteArray,
) {
  runCatching {
    writeArtworkDiskFile(
      artworkDiskDir(context),
      "${artworkDiskKey(host, revision, id, maxPx)}.img",
      bytes,
    )
  }
}

internal fun decodeArtwork(bytes: ByteArray, maxPx: Int): ImageBitmap? {
  val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
  BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
  var sample = 1
  while (bounds.outWidth / (sample * 2) >= maxPx) sample *= 2
  val options = BitmapFactory.Options().apply { inSampleSize = sample }
  return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)?.asImageBitmap()
}

@Composable
internal fun rememberArtwork(
  client: SyncClient,
  host: String,
  token: String,
  trackId: String,
  maxPx: Int,
  localUri: String? = null,
  fallbackTrackId: String? = null,
): ImageBitmap? {
  if (trackId.startsWith("local:") && localUri == null) return null
  val localContext = LocalContext.current
  val revision = LocalArtworkRevision.current
  // A missing/transient request must not poison the whole player. The token and
  // fallback are part of the composition key so a reconnect or album fallback
  // can retry without waiting for the old miss window. The library revision is
  // part of the key so edited artwork replaces both memory and disk derivatives.
  val bytesKey =
    if (localUri != null) "local:$localUri|$maxPx" else "$host|$revision|$trackId|$maxPx"
  val key = "$host|$revision|$trackId|$maxPx|$token|${fallbackTrackId.orEmpty()}"
  val trackKey = artworkTrackKey(host, revision, trackId)
  val remembered = artworkCache.get(key) ?: artworkByTrack.get(trackKey)
  return androidx.compose.runtime.key(key, token, localUri, fallbackTrackId) {
    val bitmap by
      produceState<ImageBitmap?>(initialValue = remembered, key1 = key) {
        // A smaller derivative may be on screen; still fetch the requested size.
        if (artworkCache.get(key) != null) return@produceState
        val missedAt = artworkMisses[key]
        if (missedAt != null && System.currentTimeMillis() - missedAt < 60_000L) return@produceState
        val result =
          withContext(Dispatchers.IO) {
            artworkLoadGate.withPermit {
            runCatching {
              fun load(id: String): ByteArray? {
                val local = localUri != null && id == trackId
                val cacheKey = if (local) bytesKey else "$host|$revision|$id|$maxPx"
                artworkBytes.get(cacheKey)?.let { return it }
                if (!local) readArtworkDisk(localContext, host, revision, id, maxPx)?.let { bytes ->
                  artworkBytes.put(cacheKey, bytes)
                  return bytes
                }
                val offline = if (local || id != trackId) OfflineLibraryStore(localContext) else null
                offline?.artwork(id)?.let { bytes ->
                  artworkBytes.put(cacheKey, bytes)
                  return bytes
                }
                val bytes =
                  if (local) {
                    offline!!.artwork(trackId) ?: run {
                      val embedded = MediaMetadataRetriever().let { reader ->
                        try {
                          reader.setDataSource(localContext, Uri.parse(localUri))
                          reader.embeddedPicture
                        } finally {
                          reader.release()
                        }
                      }
                      embedded?.also { bytes -> offline?.cacheArtwork(trackId, bytes) }
                        ?: client.artwork(host, token, id, maxPx)?.also {
                          offline?.cacheArtwork(trackId, it)
                        }
                    }
                  } else {
                    client.artwork(host, token, id, maxPx)
                  }
                return bytes?.also {
                  artworkBytes.put(cacheKey, it)
                  if (!local) {
                    writeArtworkDisk(localContext, host, revision, id, maxPx, it)
                    if (localUri != null && id != trackId) {
                      OfflineLibraryStore(localContext).cacheArtwork(trackId, it)
                    }
                  }
                }
              }

              val bytes =
                load(trackId)
                  ?: fallbackTrackId
                    ?.takeIf { it != trackId }
                    ?.let(::load)
              bytes?.let { decodeArtwork(it, maxPx) }
            }
            }
          }
        // A thrown network/auth failure is transient and must not become a
        // 60-second "no artwork" answer. Only a completed lookup with no bytes
        // is a real miss.
        if (result.isFailure) return@produceState
        val loaded = result.getOrNull()
        if (loaded == null) {
          artworkMisses[key] = System.currentTimeMillis()
        } else {
          artworkMisses.remove(key)
          artworkCache.put(key, loaded)
          artworkByTrack.put(trackKey, loaded)
          value = loaded
        }
      }
    bitmap
  }
}

/** Warm the same byte and bitmap caches that the player composition uses. */
internal suspend fun prefetchArtwork(
  client: SyncClient,
  host: String,
  token: String,
  trackId: String,
  maxPx: Int,
  localUri: String?,
  fallbackTrackId: String?,
  context: Context,
  revision: Long = 0,
) {
  if (trackId.startsWith("local:") && localUri == null) return
  val bytesKey =
    if (localUri != null) "local:$localUri|$maxPx" else "$host|$revision|$trackId|$maxPx"
  val key = "$host|$revision|$trackId|$maxPx|$token|${fallbackTrackId.orEmpty()}"
  if (artworkCache.get(key) != null) return
  val missedAt = artworkMisses[key]
  if (missedAt != null && System.currentTimeMillis() - missedAt < 60_000L) return
  val loaded = withContext(Dispatchers.IO) {
    runCatching {
      fun load(id: String): ByteArray? {
        val local = localUri != null && id == trackId
        val cacheKey = if (local) bytesKey else "$host|$revision|$id|$maxPx"
        artworkBytes.get(cacheKey)?.let { return it }
        if (!local) readArtworkDisk(context, host, revision, id, maxPx)?.let { bytes ->
          artworkBytes.put(cacheKey, bytes)
          return bytes
        }
        val offline = if (local || id != trackId) OfflineLibraryStore(context) else null
        offline?.artwork(id)?.let { bytes ->
          artworkBytes.put(cacheKey, bytes)
          return bytes
        }
        val bytes =
          if (local) {
            offline!!.artwork(trackId) ?: run {
              val embedded = MediaMetadataRetriever().let { reader ->
                try {
                  reader.setDataSource(context, Uri.parse(localUri))
                  reader.embeddedPicture
                } finally {
                  reader.release()
                }
              }
              embedded ?: client.artwork(host, token, id, maxPx)?.also {
                offline?.cacheArtwork(trackId, it)
              }
            }
          } else {
            client.artwork(host, token, id, maxPx)
          }
        return bytes?.also {
          artworkBytes.put(cacheKey, it)
          if (!local) writeArtworkDisk(context, host, revision, id, maxPx, it)
        }
      }

      val bytes = load(trackId)
        ?: fallbackTrackId
          ?.takeIf { it != trackId && localUri == null }
          ?.let(::load)
      bytes?.let { decodeArtwork(it, maxPx) }
    }
  }.getOrNull() ?: return
  artworkCache.put(key, loaded)
  artworkByTrack.put(artworkTrackKey(host, revision, trackId), loaded)
}

/** Warm a portrait ahead of the horizontal artist row without blocking the UI. */
internal suspend fun prefetchArtistPortrait(
  client: SyncClient,
  host: String,
  token: String,
  artist: String,
  maxPx: Int,
  context: Context,
  cachedOnly: Boolean = false,
) {
  val name = artist.trim()
  if (name.isEmpty()) return
  val diskId = "portrait|${name.lowercase(java.util.Locale.ROOT)}"
  val bytesKey = "portrait|$host|${name.lowercase(java.util.Locale.ROOT)}"
  val key = "$bytesKey|$maxPx"
  if (artworkCache.get(key) != null) return
  val missKey = "$key|${if (cachedOnly) "cached" else "fetch"}"
  val missedAt = artworkMisses[missKey]
  if (missedAt != null && System.currentTimeMillis() - missedAt < 60_000L) return
  val loaded = withContext(Dispatchers.IO) {
    runCatching {
      val bytes = artworkBytes.get(bytesKey)
        ?: readArtworkDisk(context, host, 0, diskId, maxPx)?.also {
          artworkBytes.put(bytesKey, it)
        }
        ?: portraitFetchGate.withPermit {
          client.artistPortrait(host, token, name, cachedOnly)
        }?.also {
          artworkBytes.put(bytesKey, it)
          writeArtworkDisk(context, host, 0, diskId, maxPx, it)
        }
      bytes?.let { decodeArtwork(it, maxPx) }
    }.getOrNull()
  }
  if (loaded == null) {
    artworkMisses[missKey] = System.currentTimeMillis()
  } else {
    artworkMisses.remove(missKey)
    artworkCache.put(key, loaded)
  }
}

@Composable
internal fun rememberArtistPortrait(
  client: SyncClient,
  host: String,
  token: String,
  artist: String,
  maxPx: Int = 512,
  cachedOnly: Boolean = false,
): ImageBitmap? {
  val name = artist.trim()
  if (name.isEmpty()) return null
  val context = LocalContext.current
  val portraitRevision = LocalArtistPortraitRevision.current
  val diskId = "portrait|$portraitRevision|${name.lowercase(java.util.Locale.ROOT)}"
  val bytesKey = "portrait|$host|$portraitRevision|${name.lowercase(java.util.Locale.ROOT)}"
  val key = "$bytesKey|$maxPx"
  val overrideRevision = ArtistImageStore.revision.value
  val overrideKey = "artist-override|${name.lowercase(java.util.Locale.ROOT)}|$maxPx|$overrideRevision"
  val cachedOverride = artworkCache.get(overrideKey)
  // A manually chosen artist image is the identity source and must win before
  // the provider portrait or the album-art fallback.
  return androidx.compose.runtime.key(key, token, cachedOnly, overrideRevision) {
    val bitmap by
      produceState<ImageBitmap?>(initialValue = cachedOverride, key1 = "$key|$overrideRevision") {
        if (value != null) return@produceState
        val local = withContext(Dispatchers.IO) {
          ArtistImageStore.load(context, name, maxPx)
        }
        if (local != null) {
          artworkCache.put(overrideKey, local)
          value = local
          return@produceState
        }
        artworkCache.get(key)?.let {
          value = it
          return@produceState
        }
        val missKey = "$key|${if (cachedOnly) "cached" else "fetch"}"
        val missedAt = artworkMisses[missKey]
        if (missedAt != null && System.currentTimeMillis() - missedAt < 60_000L) return@produceState
        val loaded =
          withContext(Dispatchers.IO) {
            runCatching {
              val bytes =
                artworkBytes.get(bytesKey)
                  ?: readArtworkDisk(context, host, 0, diskId, maxPx)?.also {
                    artworkBytes.put(bytesKey, it)
                  }
                  ?: portraitFetchGate.withPermit {
                    client.artistPortrait(host, token, name, cachedOnly)
                  }?.also {
                    artworkBytes.put(bytesKey, it)
                    writeArtworkDisk(context, host, 0, diskId, maxPx, it)
                  }
              bytes?.let { decodeArtwork(it, maxPx) }
            }.getOrNull()
          }
        if (loaded == null) {
          artworkMisses[missKey] = System.currentTimeMillis()
        } else {
          artworkMisses.remove(missKey)
          artworkCache.put(key, loaded)
        }
        value = loaded
      }
    bitmap
  }
}

@Composable
internal fun rememberArtistBackdrop(
  client: SyncClient,
  host: String,
  token: String,
  artist: String,
  maxPx: Int = 1536,
  cachedOnly: Boolean = false,
): ImageBitmap? {
  val name = artist.trim()
  if (name.isEmpty()) return null
  val context = LocalContext.current
  val diskId = "backdrop|${name.lowercase(java.util.Locale.ROOT)}"
  val bytesKey = "backdrop|$host|${name.lowercase(java.util.Locale.ROOT)}"
  val key = "$bytesKey|$maxPx"
  return androidx.compose.runtime.key(key, token, cachedOnly) {
    val bitmap by
      produceState<ImageBitmap?>(initialValue = artworkCache.get(key), key1 = key) {
        if (value != null) return@produceState
        val missKey = "$key|${if (cachedOnly) "cached" else "fetch"}"
        val missedAt = artworkMisses[missKey]
        if (missedAt != null && System.currentTimeMillis() - missedAt < 60_000L) return@produceState
        val loaded =
          withContext(Dispatchers.IO) {
            runCatching {
              val bytes = artworkBytes.get(bytesKey)
                ?: readArtworkDisk(context, host, 0, diskId, maxPx)?.also {
                  artworkBytes.put(bytesKey, it)
                }
                ?: portraitFetchGate.withPermit {
                  client.artistBackdrop(host, token, name, cachedOnly)
                }?.also {
                  artworkBytes.put(bytesKey, it)
                  writeArtworkDisk(context, host, 0, diskId, maxPx, it)
                }
              bytes?.let { decodeArtwork(it, maxPx) }
            }.getOrNull()
          }
        if (loaded == null) {
          artworkMisses[missKey] = System.currentTimeMillis()
        } else {
          artworkMisses.remove(missKey)
          artworkCache.put(key, loaded)
        }
        value = loaded
      }
    bitmap
  }
}

/**
 * A square portrait frame. Browsing cards use [cachedOnly] so visible artists do
 * not trigger one provider request each; opening the artist page fetches and
 * caches the portrait, and the album cover remains the fallback.
 */
@Composable
internal fun ArtistPortraitSurface(
  client: SyncClient,
  host: String,
  token: String,
  artist: String,
  fallbackTrackId: String,
  fallbackLocalUri: String?,
  modifier: Modifier = Modifier,
  shape: Shape = CircleShape,
  cachedOnly: Boolean = false,
) {
  val portrait = rememberArtistPortrait(client, host, token, artist, 512, cachedOnly)
  ArtistPortraitFrame(portrait, client, host, token, fallbackTrackId, fallbackLocalUri,
    modifier, shape)
}

/** A portrait frame for a caller that already resolved the bitmap once. */
@Composable
internal fun ArtistPortraitFrame(
  portrait: ImageBitmap?,
  client: SyncClient,
  host: String,
  token: String,
  fallbackTrackId: String,
  fallbackLocalUri: String?,
  modifier: Modifier = Modifier,
  shape: Shape = CircleShape,
) {
  Box(
    modifier.aspectRatio(1f).clip(shape).background(MaterialTheme.colorScheme.surfaceVariant),
    contentAlignment = Alignment.Center,
  ) {
    if (portrait != null) {
      Image(
        bitmap = portrait,
        contentDescription = null,
        contentScale = ContentScale.Crop,
        modifier = Modifier.fillMaxSize(),
      )
    } else {
      val fallback =
        if (fallbackTrackId.isNotBlank()) {
          rememberArtwork(
            client = client,
            host = host,
            token = token,
            trackId = fallbackTrackId,
            maxPx = 256,
            localUri = fallbackLocalUri,
          )
        } else {
          null
        }
      if (fallback != null) {
        Image(
          bitmap = fallback,
          contentDescription = null,
          contentScale = ContentScale.Crop,
          modifier = Modifier.fillMaxSize(),
        )
      } else {
        ArtistPortraitFallback()
      }
    }
  }
}

@Composable
private fun ArtistPortraitFallback() {
  Icon(
    Icons.Filled.Person,
    contentDescription = "Artist image unavailable",
    tint = MaterialTheme.colorScheme.onSurfaceVariant,
    modifier = Modifier.size(32.dp),
  )
}

@Composable
internal fun TrackArtwork(
  client: SyncClient,
  host: String,
  token: String,
  trackId: String,
  size: Dp,
  modifier: Modifier = Modifier,
  localUri: String? = null,
  fallbackTrackId: String? = null,
) {
  val bitmap = rememberArtwork(client, host, token, trackId, 256, localUri, fallbackTrackId)
  Surface(
    modifier = modifier.size(size),
    shape = RoundedCornerShape(6.dp),
    color = MaterialTheme.colorScheme.surfaceVariant,
  ) {
    if (bitmap == null) {
      Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        // The music-note glyph has a stem, so its visual weight sits left of
        // the geometric centre. The symmetric disc mark reads as centred while
        // the real cover is still loading.
        Icon(
          Icons.Filled.Album,
          contentDescription = "Loading album artwork",
          tint = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.size(20.dp),
        )
      }
    } else {
      Image(
        bitmap = bitmap,
        contentDescription = null,
        contentScale = ContentScale.Crop,
        modifier = Modifier.fillMaxSize(),
      )
    }
  }
}

/** The dominant colourful tones, weighted toward saturated pixels. */
internal data class ArtworkPalette(
  val vibrant: Color,
  val muted: Color,
  /** Six to eight distinct artwork-derived tones for the TV lava field. */
  val colors: List<Color> = listOf(vibrant, muted),
  /** A light neutral from the cover, used as a highlight pool. */
  val light: Color? = null,
  /** The most populous neutral from the cover, if it has one. */
  val neutral: Color? = null,
)

@Composable
internal fun rememberArtworkPalette(
  art: ImageBitmap?,
  cacheKey: String? = null,
): ArtworkPalette? {
  val key = cacheKey ?: art?.let { "bitmap:${System.identityHashCode(it)}" }
  val cached = key?.let { synchronized(artworkPaletteCache) { artworkPaletteCache.get(it) } }
  return androidx.compose.runtime.key(art, key) {
    val palette by
      produceState<ArtworkPalette?>(initialValue = cached, art, key) {
        if (value != null) return@produceState
        val computed = art?.let { withContext(Dispatchers.Default) { artworkPalette(it) } }
        if (computed != null && key != null) {
          synchronized(artworkPaletteCache) { artworkPaletteCache.put(key, computed) }
        }
        value = computed
      }
    palette
  }
}

/**
 * The cover's vibrant and muted swatches. Only the full player background is
 * art-derived; active controls use a lighter version of the same swatch.
 * The background is independently bounded for text contrast.
 */
private fun artworkPalette(bitmap: ImageBitmap): ArtworkPalette? {
  val palette =
    Palette.from(bitmap.asAndroidBitmap())
      .maximumColorCount(24)
      .generate()
  val allColors = palette.swatches.map { Color(it.rgb) }
  val candidates = palette.swatches
    .sortedWith(
      compareByDescending<androidx.palette.graphics.Palette.Swatch> { Color(it.rgb).chroma() }
        .thenByDescending { it.population },
    )
    .map { Color(it.rgb) }
    .filter { it.chroma() >= 0.018f && it.luminance() >= 0.008f }
  val distinct = mutableListOf<Color>()
  for (candidate in candidates) {
    if (distinct.none { !it.isDistinctHue(candidate) }) {
      distinct += candidate
    }
    if (distinct.size >= 8) break
  }
  val monochrome = distinct.isEmpty()
  var selected = if (monochrome) {
    // A monochrome cover has no hue to recover, but it does have a tonal
    // range. Keep a compressed range instead of substituting the theme or
    // stretching the cover from pure black to pure white.
    val tones = allColors
      .filter { it.luminance() in 0.02f..0.98f }
      .sortedBy { it.luminance() }
    val darkest = tones.firstOrNull() ?: Color(0xFF101010)
    val lightest = tones.lastOrNull() ?: Color(0xFFE8E8E8)
    val middle = tones.getOrNull(tones.size / 2) ?: darkest.blend(lightest, 0.5f)
    listOf(
      darkest.blend(middle, 0.28f),
      middle,
      lightest.blend(middle, 0.28f),
    )
  } else {
    val boosted = distinct.map { it.withMinimumSaturation(0.46f, 0.34f) }
    if (boosted.size < 4 || hueSpread(boosted) < 55f) {
      boosted.take(3)
    } else {
      boosted.take(8)
    }
  }
  if (selected.size == 2) {
    selected = listOf(
      selected[0],
      selected[0].blend(selected[1], 0.5f),
      selected[1],
    )
  }
  val lightTone = allColors
    .filter { it.luminance() >= 0.62f && it.chroma() <= 0.32f }
    .maxByOrNull { it.luminance() }
  val neutralTone = palette.swatches
    .filter { Color(it.rgb).chroma() <= 0.08f && it.population > 0 }
    .maxByOrNull { it.population }
    ?.let { Color(it.rgb) } ?: lightTone
  if (lightTone != null && selected.none { it.luminance() >= 0.60f }) {
    selected = selected.take(3) + lightTone
  }
  // Keep one dark artwork tone when the sleeve actually has one. It remains
  // one centre out of eight on a coloured cover; monochrome covers retain their
  // full tonal range separately.
  if (!monochrome) {
    val darkTone = allColors
      .filter { it.luminance() in 0.01f..0.10f }
      .minByOrNull { it.luminance() }
    if (darkTone != null && selected.none { it.luminance() < 0.12f }) {
      selected = (selected.take(7) + darkTone).distinct()
    }
  }
  // Blob count stays eight even when the artwork only justifies a few colours,
  // but a neutral highlight is not allowed to become half the field. Fill with
  // the chromatic tones and keep the pale tone as a single accent.
  val colors = selected.toMutableList()
  val fillTones = if (monochrome) {
    selected
  } else {
    selected.filter { it.chroma() >= 0.05f }.ifEmpty { selected }
  }
  var index = 0
  while (colors.size < 8) {
    colors += fillTones[index % fillTones.size]
    index += 1
  }
  val chosen = if (monochrome) {
    selected.maxByOrNull { it.luminance() } ?: selected.first()
  } else {
    selected.maxByOrNull { it.chroma() } ?: selected.first()
  }
  val secondary = if (monochrome) {
    selected.minByOrNull { it.luminance() } ?: chosen
  } else {
    selected.filter { it != chosen }
      .maxByOrNull { it.hueDistanceTo(chosen) } ?: chosen
  }
  return ArtworkPalette(
    chosen,
    secondary,
    colors,
    lightTone,
    neutralTone,
  )
}

private fun Color.isDistinctHue(other: Color): Boolean {
  val left = FloatArray(3).also { AndroidColor.colorToHSV(toArgb(), it) }
  val right = FloatArray(3).also { AndroidColor.colorToHSV(other.toArgb(), it) }
  val hueGap = kotlin.math.abs(left[0] - right[0])
  val shortestHueGap = minOf(hueGap, 360f - hueGap)
  val valueGap = kotlin.math.abs(left[2] - right[2])
  return shortestHueGap >= 22f || valueGap >= 0.24f
}

private fun Color.hueDistanceTo(other: Color): Float {
  val left = FloatArray(3).also { AndroidColor.colorToHSV(toArgb(), it) }
  val right = FloatArray(3).also { AndroidColor.colorToHSV(other.toArgb(), it) }
  val hueGap = kotlin.math.abs(left[0] - right[0])
  return minOf(hueGap, 360f - hueGap)
}

private fun Color.chroma(): Float =
  maxOf(red, green, blue) - minOf(red, green, blue)

private fun hueSpread(colors: List<Color>): Float {
  val hues = colors.map { color ->
    FloatArray(3).also { AndroidColor.colorToHSV(color.toArgb(), it) }[0]
  }.sorted()
  if (hues.size < 2) return 0f
  var largestGap = 360f - hues.last() + hues.first()
  for (index in 1 until hues.size) {
    largestGap = maxOf(largestGap, hues[index] - hues[index - 1])
  }
  return 360f - largestGap
}

/** Preserve the artwork hue while lifting weak colours out of the grey range. */
private fun Color.withMinimumSaturation(minimumSaturation: Float, minimumValue: Float): Color {
  val hsv = FloatArray(3)
  AndroidColor.colorToHSV(toArgb(), hsv)
  if (hsv[1] <= 0.08f) return this
  hsv[1] = maxOf(hsv[1], minimumSaturation)
  hsv[2] = maxOf(hsv[2], minimumValue)
  return Color(AndroidColor.HSVToColor(hsv))
}

internal fun Color.blend(other: Color, amount: Float): Color =
  Color(
    red * (1f - amount) + other.red * amount,
    green * (1f - amount) + other.green * amount,
    blue * (1f - amount) + other.blue * amount,
    alpha,
  )

/** WCAG contrast ratio for an artwork-derived control and its surface. */
internal fun contrastRatio(first: Color, second: Color): Float {
  val a = first.luminance()
  val b = second.luminance()
  return (maxOf(a, b) + 0.05f) / (minOf(a, b) + 0.05f)
}

/**
 * Keep the artwork accent, but move it toward black or white until it is
 * readable on the page surface. The threshold is the WCAG normal-text value,
 * which is also comfortably above the non-text control minimum.
 */
internal fun readableAccent(
  accent: Color,
  background: Color,
  minimum: Float = 4.5f,
): Color {
  if (contrastRatio(accent, background) >= minimum) return accent
  val target = if (background.luminance() > 0.5f) Color.Black else Color.White
  var candidate = accent
  for (step in 1..10) {
    candidate = accent.blend(target, step / 10f)
    if (contrastRatio(candidate, background) >= minimum) return candidate
  }
  return target
}

/** Pick the readable ink for an accent fill rather than assuming white. */
internal fun controlInk(accent: Color): Color {
  val dark = Color(0xFF11111B)
  val light = Color(0xFFF5F5F5)
  val preferred = if (contrastRatio(accent, dark) >= contrastRatio(accent, light)) dark else light
  return readableAccent(preferred, accent, minimum = 4.5f)
}

/**
 * A dark player surface that keeps the artwork hue instead of blending toward
 * the neutral app background. This is what the bottom scrim and full-player
 * theme use.
 */
internal fun playerSurface(swatch: Color?, fallback: Color): Color {
  var color = (swatch ?: fallback).blend(Color.Black, 0.54f)
  repeat(14) {
    if (color.luminance() <= 0.065f) return color
    color = color.blend(Color.Black, 0.16f)
  }
  return color
}

/** Primary player ink, held at a stronger contrast than ordinary body text. */
internal fun playerInk(surface: Color): Color =
  readableAccent(Color.White, surface, minimum = 7f)

/** Secondary player ink with the artwork surface's hue retained. */
internal fun playerSecondaryInk(surface: Color): Color =
  readableAccent(surface.blend(Color.White, 0.70f), surface, minimum = 4.5f)

/** Keep the artwork hue while holding enough contrast for secondary text. */
internal fun playerBackdrop(swatch: Color?, background: Color): Color {
  var color = swatch?.blend(background, 0.28f) ?: background
  repeat(16) {
    if (color.luminance() <= 0.07f) return color
    color = color.blend(background, 0.12f)
  }
  return background
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun HomeView(
  state: ClientUiState.Connected,
  client: SyncClient,
  displayName: String,
  onPlayQueue: (List<CatalogTrack>) -> Unit,
  onOpenAlbum: (List<CatalogTrack>) -> Unit,
  onOpenArtist: (String) -> Unit,
  onOpenAlbums: () -> Unit,
  onOpenArtists: () -> Unit,
  onOpenNewReleases: () -> Unit = {},
  onOpenPopularAlbums: () -> Unit = {},
  onOpenPlaylist: (CatalogPlaylist) -> Unit = {},
  onShuffleLibrary: () -> Unit,
  onShuffleTracks: (List<CatalogTrack>) -> Unit,
  recent: List<CatalogTrack>,
  recentPlayTimes: Map<String, Long> = emptyMap(),
  recentCollections: List<RecentCollection> = emptyList(),
  playHistory: List<PlayEvent> = emptyList(),
  recentTrackPlays: Map<String, Int> = emptyMap(),
  artistPlayWindow: ArtistPlayWindow = ArtistPlayWindow.Month,
  onPlayRecent: (CatalogTrack, List<CatalogTrack>) -> Unit,
  onSaveToPlaylist: (List<CatalogTrack>) -> Unit = {},
  onCreatePlaylist: (List<CatalogTrack>) -> Unit = {},
  onDownload: (CatalogTrack) -> Unit = {},
  onDownloadAlbum: (List<CatalogTrack>) -> Unit = {},
  onRemoveLocal: (CatalogTrack) -> Unit = {},
  hiddenArtists: Set<String> = emptySet(),
  ignoreLeadingArtistArticles: Boolean = true,
  modifier: Modifier = Modifier,
) {
  val tracks = state.catalog.tracks
  val albums =
    remember(tracks) {
      catalogAlbums(tracks).map { it.tracks }
    }
  val hiddenArtistKeys = remember(hiddenArtists) { hiddenArtists.map(::catalogName).toSet() }
  val artists =
    remember(
      tracks, hiddenArtistKeys, playHistory, artistPlayWindow, state.identity,
      ignoreLeadingArtistArticles,
    ) {
      rankArtistsForHome(
        catalogArtists(tracks, ignoreLeadingArtistArticles)
          .filterNot { it.key in hiddenArtistKeys },
        tracks = tracks,
        playHistory = playHistory,
        host = state.identity,
        window = artistPlayWindow,
        ignoreLeadingArticles = ignoreLeadingArtistArticles,
      )
    }
  val context = LocalContext.current
  var contextTrack by remember { mutableStateOf<CatalogTrack?>(null) }
  var contextAlbum by remember { mutableStateOf<List<CatalogTrack>?>(null) }
  var contextArtist by remember { mutableStateOf<CatalogArtist?>(null) }
  var infoTrack by remember { mutableStateOf<CatalogTrack?>(null) }

  // Warm the cards just beyond the first Home viewport. Visible cards still
  // start their own requests; this only removes the blank-cell reveal on a
  // normal horizontal scroll.
  LaunchedEffect(
    state.host,
    state.token,
    state.catalog.artworkRevision,
    albums,
    artists,
  ) {
    val revision = state.catalog.artworkRevision
    coroutineScope {
      albums.drop(4).take(8).forEach { group ->
        val first = group.firstOrNull() ?: return@forEach
        launch {
          artworkPrefetchGate.withPermit {
            prefetchArtwork(
              client, state.host, state.token, first.id, 320,
              first.localUri,
              albumArtworkFallbackId(first, state.catalog.tracks),
              context, revision,
            )
          }
        }
      }
      artists.drop(4).take(4).forEach { group ->
        val fallback = catalogAlbums(group.tracks).firstOrNull()?.tracks?.firstOrNull()
        launch {
          if (fallback != null) {
            artworkPrefetchGate.withPermit {
              prefetchArtwork(
                client, state.host, state.token, fallback.id, 256,
                fallback.localUri, null, context, revision,
              )
            }
          }
          prefetchArtistPortrait(
            client, state.host, state.token, group.name, 512, context,
          )
        }
      }
    }
  }

  val nowMs = remember(tracks, playHistory, recentTrackPlays) { System.currentTimeMillis() }
  val newReleases = remember(tracks, nowMs) { newReleaseHighlightAlbums(tracks, nowMs) }
  val popularAlbumRows = remember(
    tracks, newReleases, playHistory, recentTrackPlays, artistPlayWindow, state.identity, nowMs,
  ) {
    popularAlbums(
      tracks = tracks,
      exclude = newReleases,
      playHistory = playHistory,
      host = state.identity,
      window = artistPlayWindow,
      now = nowMs,
      recentTrackPlays = recentTrackPlays,
    ).filter { it.isNotEmpty() }
  }
  val recentTiles = remember(
    recent, recentPlayTimes, recentCollections, tracks, state.catalog.playlists,
  ) {
    val albumByKey = catalogAlbums(tracks).associateBy { it.key.stableId }
    val byId = tracks.associateBy { it.id }
    val playlistById = state.catalog.playlists.associateBy { it.id }
    val items = mutableListOf<HomeRecentTile>()
    recentCollections.forEach { entry ->
      when (entry.kind) {
        "album" -> albumByKey[entry.id]?.let { album ->
          items += HomeRecentTile.Album(album.tracks, entry.playedAt)
        }
        "playlist" -> playlistById[entry.id]?.let { playlist ->
          val resolved = playlist.trackIds.mapNotNull(byId::get)
          if (resolved.isNotEmpty()) {
            items += HomeRecentTile.Playlist(playlist, resolved, entry.playedAt)
          }
        }
      }
    }
    recent.forEach { track ->
      items += HomeRecentTile.Track(track, recentPlayTimes[track.id] ?: 0L)
    }
    items.sortedByDescending { it.playedAt }.take(16)
  }
  LazyColumn(
    modifier = modifier,
    contentPadding = PaddingValues(horizontal = 20.dp, vertical = 12.dp),
    verticalArrangement = Arrangement.spacedBy(14.dp),
  ) {
    item {
      Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        Text(
          if (tracks.isEmpty()) {
            "Your desktop library is empty."
          } else {
            "${tracks.size} songs \u00b7 ${albums.size} albums \u00b7 ${artists.size} artists"
          },
          color = MaterialTheme.colorScheme.onSurfaceVariant,
          style = MaterialTheme.typography.bodyMedium,
          modifier = Modifier.weight(1f),
        )
        if (tracks.isNotEmpty()) {
          IconButton(onClick = { onPlayQueue(tracks) }) {
            Icon(Icons.Filled.PlayArrow, contentDescription = "Play all")
          }
          IconButton(onClick = onShuffleLibrary) {
            Icon(
              painterResource(R.drawable.eternal_shuffle),
              contentDescription = "Shuffle all",
            )
          }
        }
      }
    }

    if (newReleases.isNotEmpty()) {
      item {
        Column(Modifier.testTag("home-new-release")) {
          SectionHeader("New releases", onClick = onOpenNewReleases)
          LazyRow(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            items(newReleases, key = { "new-release-${albumKey(it.first()).stableId}" }) { group ->
              val first = group.first()
              Column(
                modifier = Modifier.width(148.dp)
                  .clip(RoundedCornerShape(14.dp))
                  .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                  .combinedClickable(
                    onClick = { onOpenAlbum(group) },
                    onLongClick = { contextAlbum = group },
                  )
                  .padding(8.dp),
              ) {
                ArtworkSurface(
                  client = client,
                  host = state.host,
                  token = state.token,
                  trackId = first.id,
                  size = 132.dp,
                  shape = RoundedCornerShape(10.dp),
                  localUri = first.localUri,
                  fallbackTrackId = albumArtworkFallbackId(first, state.catalog.tracks),
                )
                Text(
                  "NEW RELEASE",
                  color = MaterialTheme.colorScheme.primary,
                  style = MaterialTheme.typography.labelSmall,
                  maxLines = 1,
                  modifier = Modifier.padding(top = 8.dp),
                )
                Text(
                  first.album.ifBlank { "Unknown album" },
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                  color = MaterialTheme.colorScheme.onSurface,
                  style = MaterialTheme.typography.titleSmall,
                  modifier = Modifier.padding(top = 2.dp),
                )
                Text(
                  displayAlbumArtist(first).ifBlank { "Unknown artist" },
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                  style = MaterialTheme.typography.bodySmall,
                )
              }
            }
          }
        }
      }
    }
    if (popularAlbumRows.isNotEmpty()) {
      item {
        Column(Modifier.testTag("home-popular-albums")) {
          SectionHeader("Popular albums", onClick = onOpenPopularAlbums)
          LazyRow(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            items(popularAlbumRows, key = { "popular-${it.first().id}" }) { group ->
              val first = group.first()
              Column(
                modifier = Modifier.width(132.dp).combinedClickable(
                  onClick = { onOpenAlbum(group) },
                  onLongClick = { contextAlbum = group },
                ),
              ) {
                ArtworkSurface(
                  client = client,
                  host = state.host,
                  token = state.token,
                  trackId = first.id,
                  size = 132.dp,
                  shape = RoundedCornerShape(12.dp),
                  localUri = first.localUri,
                  fallbackTrackId = albumArtworkFallbackId(first, state.catalog.tracks),
                )
                Text(
                  first.album.ifBlank { "Unknown album" },
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                  color = MaterialTheme.colorScheme.onSurface,
                  style = MaterialTheme.typography.titleSmall,
                  modifier = Modifier.padding(top = 8.dp),
                )
                Text(
                  displayAlbumArtist(first).ifBlank { "Unknown artist" },
                  maxLines = 1,
                  overflow = TextOverflow.Ellipsis,
                  color = MaterialTheme.colorScheme.onSurfaceVariant,
                  style = MaterialTheme.typography.bodySmall,
                )
              }
            }
          }
        }
      }
    }

    if (recentTiles.isNotEmpty()) {
      item {
        Column(Modifier.testTag("home-recently-played")) {
          SectionHeader("Recently played")
          LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            items(
              recentTiles,
              key = { tile ->
                when (tile) {
                  is HomeRecentTile.Album -> "recent-album-${albumKey(tile.tracks.first()).stableId}"
                  is HomeRecentTile.Playlist -> "recent-playlist-${tile.playlist.id}"
                  is HomeRecentTile.Track -> "recent-track-${tile.track.id}"
                }
              },
            ) { tile ->
              when (tile) {
                is HomeRecentTile.Album -> {
                  val first = tile.tracks.first()
                  RecentCollectionCard(
                    title = first.album.ifBlank { "Unknown album" },
                    subtitle = "Album \u00b7 " + displayAlbumArtist(first).ifBlank { "Unknown artist" },
                    coverTrackId = first.id,
                    fallbackTrackId = albumArtworkFallbackId(first, state.catalog.tracks),
                    localUri = first.localUri,
                    client = client,
                    host = state.host,
                    token = state.token,
                    testTag = "home-recent-album-${albumKey(first).stableId}",
                    onClick = { onOpenAlbum(tile.tracks) },
                    onLongClick = { contextAlbum = tile.tracks },
                  )
                }
                is HomeRecentTile.Playlist -> {
                  val coverId = tile.playlist.coverTrackId ?: tile.tracks.first().id
                  val cover = tile.tracks.firstOrNull { it.id == coverId }
                  RecentCollectionCard(
                    title = tile.playlist.name,
                    subtitle = (if (tile.playlist.smart) "Smart playlist" else "Playlist") + " \u00b7 " +
                      if (tile.tracks.size == 1) "1 song" else "${tile.tracks.size} songs",
                    coverTrackId = coverId,
                    fallbackTrackId = tile.tracks.first().id,
                    localUri = cover?.localUri,
                    client = client,
                    host = state.host,
                    token = state.token,
                    testTag = "home-recent-playlist-${tile.playlist.id}",
                    onClick = { onOpenPlaylist(tile.playlist) },
                    onLongClick = null,
                  )
                }
                is HomeRecentTile.Track -> {
                  val track = tile.track
                  RecentTrackCard(
                    track = track,
                    fallbackTrackId = albumArtworkFallbackId(track, state.catalog.tracks),
                    client = client,
                    host = state.host,
                    token = state.token,
                    onClick = { onPlayRecent(track, recent) },
                    onOpenArtist = {
                      onOpenArtist(primaryArtistName(track))
                    },
                    onOpenMenu = { contextTrack = track },
                  )
                }
              }
            }
          }
        }
      }
    }

    if (artists.isNotEmpty()) {
      item {
        SectionHeader("Artists", onClick = onOpenArtists)
        LazyRow(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
          items(artists, key = { it.key }) { group ->
            val first = catalogAlbums(group.tracks).first().tracks.first()
            Column(
              modifier = Modifier.width(112.dp).combinedClickable(
                onClick = { onOpenArtist(group.key) },
                onLongClick = { contextArtist = group },
              ),
              horizontalAlignment = Alignment.CenterHorizontally,
            ) {
              ArtistPortraitSurface(
                client = client,
                host = state.host,
                token = state.token,
                artist = group.name,
                fallbackTrackId = first.id,
                fallbackLocalUri = first.localUri,
                modifier = Modifier.size(104.dp),
                shape = CircleShape,
                cachedOnly = false,
              )
              Text(
                group.name,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
                color = MaterialTheme.colorScheme.onSurface,
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.padding(top = 8.dp),
              )
              Text(
                if (group.tracks.size == 1) "1 song" else "${group.tracks.size} songs",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
              )
            }
          }
        }
      }
    }

    if (albums.isNotEmpty()) {
      item {
        SectionHeader("Albums", onClick = onOpenAlbums)
        LazyRow(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
          items(albums, key = { "album-${it.first().id}" }) { group ->
            val first = group.first()
            Column(
              modifier = Modifier.width(148.dp).combinedClickable(
                onClick = { onOpenAlbum(group) },
                onLongClick = { contextAlbum = group },
              ),
            ) {
              ArtworkSurface(
                client = client,
                host = state.host,
                token = state.token,
                trackId = first.id,
                size = 148.dp,
                shape = RoundedCornerShape(12.dp),
                localUri = first.localUri,
                fallbackTrackId = albumArtworkFallbackId(first, state.catalog.tracks),
              )
              Text(
                first.album.ifBlank { "Unknown album" },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                color = MaterialTheme.colorScheme.onSurface,
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.padding(top = 8.dp),
              )
              Text(
                displayAlbumArtist(first).ifBlank { "Unknown artist" },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodySmall,
              )
            }
          }
        }
      }
    }

  }

  contextTrack?.let { track ->
    val albumGroup = albums.firstOrNull { group ->
      group.firstOrNull()?.let { albumKey(it) == albumKey(track) } == true
    }
    val artistName = primaryArtistName(track)
    TrackContextSheet(
      track = track,
      onDismiss = { contextTrack = null },
      onPlay = { onPlayRecent(track, recent) },
      onSaveToPlaylist = { onSaveToPlaylist(listOf(track)) },
      onCreatePlaylist = { onCreatePlaylist(listOf(track)) },
      onOpenArtist = if (artistName.isNotBlank()) {
        { onOpenArtist(artistName) }
      } else {
        null
      },
      onOpenArtists = displayArtistNames(track).distinctBy { it.lowercase() }.map { name ->
        name to { onOpenArtist(name) }
      },
      onOpenAlbum = if (albumGroup != null) {
        { onOpenAlbum(albumGroup) }
      } else {
        null
      },
      onDownload = if (track.localUri == null && state.connection != HostConnection.Offline) {
        {
          contextTrack = null
          onDownload(track)
        }
      } else null,
      onRemoveLocal = if (track.localUri != null) {
        {
          contextTrack = null
          onRemoveLocal(track)
        }
      } else null,
      onInfo = { infoTrack = track },
      onShare = { shareTrack(context, track) },
    )
  }
  contextAlbum?.let { album ->
    val first = album.firstOrNull()
    AlbumContextSheet(
      album = album,
      onDismiss = { contextAlbum = null },
      onPlay = { first?.let { onPlayRecent(it, album) } },
      onShuffle = { onShuffleTracks(album) },
      onSaveToPlaylist = { onSaveToPlaylist(album) },
      onCreatePlaylist = { onCreatePlaylist(album) },
      onOpenArtist = first?.let {
        val name = it.artist.ifBlank { it.albumArtist }
        if (name.isNotBlank()) ({ onOpenArtist(name) }) else null
      },
      onOpenArtists = first?.let { t ->
        val names = displayArtistNames(t).ifEmpty { splitArtistNames(t.albumArtist.ifBlank { t.artist }) }
        names.distinctBy { it.lowercase() }.map { name -> name to { onOpenArtist(name) } }
      } ?: emptyList(),
      onDownload = if (album.any { it.localUri == null } && state.connection != HostConnection.Offline) {
        { contextAlbum = null; onDownloadAlbum(album) }
      } else null,
    )
  }
  contextArtist?.let { artist ->
    val first = artist.tracks.firstOrNull()
    ArtistContextSheet(
      artist = artist,
      onDismiss = { contextArtist = null },
      onPlay = { first?.let { onPlayRecent(it, artist.tracks) } },
      onShuffle = { onShuffleTracks(artist.tracks) },
      onSaveToPlaylist = { onSaveToPlaylist(artist.tracks) },
      onCreatePlaylist = { onCreatePlaylist(artist.tracks) },
    )
  }
  infoTrack?.let { track ->
    TrackInfoSheet(
      track,
      onDismiss = { infoTrack = null },
      onOpenArtist = { name ->
        infoTrack = null
        onOpenArtist(name)
      },
    )
  }
}

private sealed interface HomeRecentTile {
  val playedAt: Long
  data class Album(val tracks: List<CatalogTrack>, override val playedAt: Long) : HomeRecentTile
  data class Playlist(
    val playlist: CatalogPlaylist,
    val tracks: List<CatalogTrack>,
    override val playedAt: Long,
  ) : HomeRecentTile
  data class Track(val track: CatalogTrack, override val playedAt: Long) : HomeRecentTile
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun RecentCollectionCard(
  title: String,
  subtitle: String,
  coverTrackId: String,
  fallbackTrackId: String?,
  localUri: String?,
  client: SyncClient,
  host: String,
  token: String,
  testTag: String,
  onClick: () -> Unit,
  onLongClick: (() -> Unit)?,
) {
  Column(
    modifier = Modifier
      .width(116.dp)
      .testTag(testTag)
      .combinedClickable(
        onClickLabel = "Open $title",
        onLongClickLabel = if (onLongClick != null) "More options for $title" else null,
        onClick = onClick,
        onLongClick = onLongClick,
      ),
  ) {
    ArtworkSurface(
      client = client,
      host = host,
      token = token,
      trackId = coverTrackId,
      size = 116.dp,
      shape = RoundedCornerShape(10.dp),
      localUri = localUri,
      fallbackTrackId = fallbackTrackId,
    )
    Text(
      title,
      maxLines = 2,
      overflow = TextOverflow.Ellipsis,
      color = MaterialTheme.colorScheme.onSurface,
      style = MaterialTheme.typography.titleSmall,
      modifier = Modifier.padding(top = 8.dp),
    )
    Text(
      subtitle,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodySmall,
    )
  }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun RecentTrackCard(
  track: CatalogTrack,
  fallbackTrackId: String?,
  client: SyncClient,
  host: String,
  token: String,
  onClick: () -> Unit,
  onOpenArtist: () -> Unit,
  onOpenMenu: () -> Unit,
) {
  val artistLabel = displayArtist(track).ifBlank { "Unknown artist" }
  Column(
    modifier =
      Modifier
        .width(116.dp)
        .testTag("home-recent-${track.id}")
        .combinedClickable(
          onClickLabel = "Play ${track.title}",
          onLongClickLabel = "More options for ${track.title}",
          onClick = onClick,
          onLongClick = onOpenMenu,
        ),
  ) {
    ArtworkSurface(
      client = client,
      host = host,
      token = token,
      trackId = track.id,
      size = 116.dp,
      shape = RoundedCornerShape(10.dp),
      localUri = track.localUri,
      fallbackTrackId = fallbackTrackId,
    )
    @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
    androidx.compose.foundation.layout.FlowRow(
      modifier = Modifier.padding(top = 8.dp).fillMaxWidth(),
      verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
    ) {
      Text(
        track.title,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        color = MaterialTheme.colorScheme.onSurface,
        style = MaterialTheme.typography.titleSmall,
      )
      if (isExplicit(track)) {
        ExplicitBadge(
          modifier = Modifier.padding(start = 4.dp).align(Alignment.CenterVertically),
          size = 12.dp,
        )
      }
    }
    Text(
      artistLabel,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      style = MaterialTheme.typography.bodySmall,
      modifier = Modifier.clickable(
        onClickLabel = "Open $artistLabel artist",
        onClick = onOpenArtist,
      ),
    )
  }
}

@Composable
private fun SectionHeader(
  text: String,
  modifier: Modifier = Modifier,
  onClick: (() -> Unit)? = null,
) {
  Row(
    modifier =
      modifier
        .fillMaxWidth()
        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
        .padding(bottom = 10.dp),
    verticalAlignment = Alignment.CenterVertically,
  ) {
    Text(
      text,
      color = MaterialTheme.colorScheme.onSurface,
      style = MaterialTheme.typography.titleLarge,
      modifier = Modifier.weight(1f),
    )
    if (onClick != null) {
      Icon(
        Icons.Filled.KeyboardArrowRight,
        contentDescription = "Open $text",
        tint = MaterialTheme.colorScheme.onSurfaceVariant,
      )
    }
  }
}

@Composable
internal fun ArtworkSurface(
  client: SyncClient,
  host: String,
  token: String,
  trackId: String,
  size: Dp,
  shape: Shape,
  localUri: String? = null,
  fallbackTrackId: String? = null,
  onClick: (() -> Unit)? = null,
) {
  val art = rememberArtwork(client, host, token, trackId, 320, localUri, fallbackTrackId)
  Surface(
    modifier = Modifier
      .size(size)
      .then(
        if (onClick != null) {
          Modifier.clickable(onClickLabel = "Enlarge artwork", onClick = onClick)
        } else {
          Modifier
        },
      ),
    shape = shape,
    color = MaterialTheme.colorScheme.surfaceVariant,
  ) {
    if (art == null) {
      Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        // The music-note glyph has a stem, so its visual weight sits left of
        // the geometric centre. Use a symmetric disc mark for square artwork;
        // artist portraits keep the person mark.
        Icon(
          if (shape == CircleShape) Icons.Filled.Person else Icons.Filled.Album,
          contentDescription = if (shape == CircleShape) null else "Loading album artwork",
          tint = MaterialTheme.colorScheme.onSurfaceVariant,
          modifier = Modifier.size(28.dp),
        )
      }
    } else {
      Image(
        bitmap = art,
        contentDescription = null,
        contentScale = if (shape == CircleShape) ContentScale.Crop else ContentScale.Fit,
        modifier = Modifier.fillMaxSize(),
      )
    }
  }
}

@Composable
private fun EternalThemeLavaBackground(active: Boolean = true) {
  val lavaTier = rememberPhoneLavaTier()
  val scheme = MaterialTheme.colorScheme
  val background = scheme.background
  val colors = remember(
    scheme.primary, scheme.secondary, scheme.tertiary,
    scheme.primaryContainer, scheme.secondaryContainer, scheme.tertiaryContainer,
    background,
  ) {
    listOf(
      scheme.primary,
      scheme.secondary,
      scheme.tertiary,
      scheme.primaryContainer,
      scheme.secondaryContainer,
      scheme.tertiaryContainer,
    ).map { it.blend(background, 0.55f) }
  }
  Box(Modifier.fillMaxSize().background(background)) {
    PhoneLavaBackground(
      vibrant = colors[0],
      muted = colors[1],
      accent = colors[4],
      background = background,
      active = active,
      colors = colors,
      renderWidth = lavaTier.width,
      renderHeight = lavaTier.height,
      targetFps = lavaTier.fps,
      detail = 1f,
    )
    Box(Modifier.fillMaxSize().background(background.copy(alpha = 0.16f)))
  }
}

@Composable
private fun EmptyLibrary(text: String, modifier: Modifier = Modifier) {
  Box(modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
    Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant)
  }
}

@Preview(showBackground = true, showSystemUi = true)
@Composable
private fun RestoringPreview() {
  EternalTheme {
    RestoringScreen(
      host = "https://192.0.2.16:47831",
      onRetry = {},
      onUseAnother = {},
    )
  }
}















