package com.leaktechnologies.eternal.tv

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import android.os.PowerManager
import android.util.Log
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.leaktechnologies.eternal.BuildConfig
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.perf.PerfAudit
import com.leaktechnologies.eternal.playback.PlaybackService
import com.leaktechnologies.eternal.playback.rememberPlaybackUiState
import com.leaktechnologies.eternal.ui.main.ClientUiState
import com.leaktechnologies.eternal.ui.main.StreamQuality
import com.leaktechnologies.eternal.ui.main.mediaItem
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * TV-only, debug-only performance lab.
 *
 * It runs the same ordered scenario list on every TV and writes both the
 * per-frame window metrics from [PerfAudit] and the GL render-thread FPS to
 * `Android/data/<package>/files/lava-lab/tv-lava-lab-latest.json`. The report
 * can be pulled over ADB, so the assessment is identical whether a person is
 * watching the screen or not.
 *
 * After the fixed static lava scenarios, the lab runs one real playback
 * scenario: it resolves the paired desktop catalog, finds the timed lyric line
 * for the chorus lead-in, seeks to that timestamp, plays through the chorus
 * window and stops. If no paired desktop, track or timed lyric is available,
 * the playback entry is recorded as skipped with the reason.
 *
 * The scenario order, settle time and measurement length are deliberately
 * fixed. Change them only as a versioned tool change so runs remain comparable.
 */
class TvLavaLabActivity : ComponentActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    setContent {
      EternalTheme(fontChoice = FontChoice.Default, theme = ThemeChoice.EternalDark) {
        TvLavaLabScreen(this)
      }
    }
  }
}

private data class TvLabScenario(
  val id: String,
  val width: Int,
  val height: Int,
  val detail: Boolean,
  val targetFps: Int,
)

private data class TvLabResult(
  val id: String,
  val kind: String = "lava",
  val width: Int = 640,
  val height: Int = 360,
  val detail: Boolean = true,
  val targetFps: Int = 60,
  val glFps: String = "n/a",
  val summary: String,
  val trackId: String = "",
  val trackTitle: String = "",
  val lyricText: String = "",
  val lyricStartMs: Long? = null,
  val playedFromMs: Long? = null,
  val playedToMs: Long? = null,
  val seekDeltaMs: Long? = null,
  val skippedReason: String = "",
  val phaseSummaries: Map<String, String> = emptyMap(),
)

private data class LoadedPlayback(
  val trackId: String,
  val trackTitle: String,
  val item: MediaItem,
  val lyricText: String,
  val lyricStartMs: Long,
)

private data class ResolvedPlayback(
  val state: ClientUiState.Connected,
  val track: CatalogTrack,
  val loaded: LoadedPlayback,
)

private class PlaybackBenchmarkAbort(val reason: String) : Exception(reason)

private fun playbackScenarioId(targetFps: Int): String =
  "playback-just-jennie-chorus-${if (targetFps <= 0) "unlimited" else targetFps}"

private const val PlaybackPrepareTimeoutMillis = 20_000L
private const val PlaybackStartTimeoutMillis = 12_000L

// The list includes the current TV surfaces and the smaller fields an Android TV
// Chromecast can sustain. 960x540 is kept as headroom, not as the baseline.
private val TvLabScenarios = listOf(
  TvLabScenario("lava-320x180-detail-60", 320, 180, true, 60),
  TvLabScenario("lava-320x180-detail-30", 320, 180, true, 30),
  TvLabScenario("lava-480x270-detail-60", 480, 270, true, 60),
  TvLabScenario("lava-640x360-detail-60", 640, 360, true, 60),
  TvLabScenario("lava-640x360-detail-30", 640, 360, true, 30),
  TvLabScenario("lava-640x360-nodetail-60", 640, 360, false, 60),
  TvLabScenario("lava-960x540-detail-60", 960, 540, true, 60),
  TvLabScenario("lava-960x540-nodetail-60", 960, 540, false, 60),
)
// The real playback benchmark repeats the same timed chorus at each target so
// one lab run compares 30 fps, 60 fps and unlimited/display-refresh cadence.
private val PlaybackLavaScenarios = listOf(
  TvLabScenario("lava-640x360-detail-30", 640, 360, true, 30),
  TvLabScenario("lava-640x360-detail-60", 640, 360, true, 60),
  TvLabScenario("lava-640x360-detail-unlimited", 640, 360, true, 0),
)
private val TotalLabScenarios = TvLabScenarios.size + PlaybackLavaScenarios.size

private const val WarmupMillis = 4_000L
private const val SettleMillis = 1_500L
private const val MeasureMillis = 6_000L
private const val SampleMillis = 500L

@Composable
private fun TvLavaLabScreen(activity: Activity) {
  val context = LocalContext.current
  val palette = remember {
    listOf(
      Color(0xFF2E6F8E),
      Color(0xFF6B3FA0),
      Color(0xFF2F8F83),
      Color(0xFFB05A7A),
      Color(0xFF395C9A),
      Color(0xFF7A4E2D),
      Color(0xFF1F3B57),
      Color(0xFF8C6A3F),
    )
  }
  val background = Color(0xFF0B1116)
  val accent = Color(0xFF9FD8D2)
  var activeScenario by remember { mutableStateOf(TvLabScenarios.first()) }
  var precision by remember { mutableStateOf(LavaPrecision.FullHighp) }
  val glFpsValue = remember { AtomicInteger(0) }
  var glFpsDisplay by remember { mutableIntStateOf(0) }
  var status by remember { mutableStateOf("Waiting to start") }
  var reportPath by remember { mutableStateOf("") }
  var running by remember { mutableStateOf(false) }
  var finished by remember { mutableStateOf(false) }
  var runToken by remember { mutableIntStateOf(0) }
  val scenario = activeScenario
  val results = remember { mutableListOf<TvLabResult>() }
  var mediaController by remember { mutableStateOf<MediaController?>(null) }
  val controllerState = rememberUpdatedState(mediaController)
  val playbackState = rememberPlaybackUiState(mediaController)
  val playbackMediaId by remember(playbackState) {
    derivedStateOf { playbackState.value.mediaId }
  }
  val playerFocus = remember { FocusRequester() }
  val lavaController = remember { LavaController() }
  val syncClient = remember(context) {
    SyncClient { ConnectionStore(context).load()?.tlsPin }
  }
  var connectedState by remember { mutableStateOf<ClientUiState.Connected?>(null) }
  var benchmarkTrack by remember { mutableStateOf<CatalogTrack?>(null) }
  var showFullPlayer by remember { mutableStateOf(false) }

  DisposableEffect(context) {
    val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
    val future = MediaController.Builder(context, token).buildAsync()
    future.addListener(
      { runCatching { mediaController = future.get() } },
      ContextCompat.getMainExecutor(context),
    )
    onDispose {
      runCatching {
        mediaController?.pause()
        mediaController?.stop()
        mediaController?.clearMediaItems()
      }
      mediaController?.release()
      MediaController.releaseFuture(future)
    }
  }

  DisposableEffect(activity) {
    onDispose { PerfAudit.stop(activity, log = false) }
  }

  LaunchedEffect(runToken) {
    if (running) return@LaunchedEffect
    running = true
    finished = false
    results.clear()
    if (!BuildConfig.DEBUG) {
      status = "Debug builds only"
      running = false
      return@LaunchedEffect
    }
    val started = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
    for ((index, item) in TvLabScenarios.withIndex()) {
      activeScenario = item
      status = if (index == 0) "Warming up ${item.id}" else "Settling ${item.id}"
      delay(if (index == 0) WarmupMillis else SettleMillis)
      status = "Measuring ${item.id}"
      PerfAudit.start(activity, "tvlab-$started-${item.id}")
      PerfAudit.mark("scenario-start")
      val samples = mutableListOf<Int>()
      val startNanos = System.nanoTime()
      while ((System.nanoTime() - startNanos) / 1_000_000L < MeasureMillis) {
        delay(SampleMillis)
        samples.add(glFpsValue.get())
      }
      val summary = PerfAudit.stop(activity) ?: "no frame metrics"
      val gl = averageGlFps(samples)
      results += TvLabResult(
        id = item.id,
        width = item.width,
        height = item.height,
        detail = item.detail,
        targetFps = item.targetFps,
        glFps = gl,
        summary = summary,
      )
      writeLabReport(context, started, precision, results)
    }

    status = "Resolving $PlaybackBenchmarkTrackTitle"
    val resolved = resolvePlaybackTarget(syncClient, context.applicationContext)
    val target = resolved.getOrNull()
    if (target == null) {
      val reason = resolved.exceptionOrNull()?.message ?: "playback setup failed"
      for (config in PlaybackLavaScenarios) {
        activeScenario = config
        results += playbackSkipped(reason, config)
        writeLabReport(context, started, precision, results)
      }
    } else {
      connectedState = target.state
      benchmarkTrack = target.track
      showFullPlayer = true
      // Let the real full-player composition, artwork request and palette
      // settle before measuring the first stream load.
      delay(1_200)
      for (config in PlaybackLavaScenarios) {
        activeScenario = config
        delay(350)
        val playback = runPlaybackBenchmark(
          activity = activity,
          loaded = target.loaded,
          controller = controllerState.value,
          glFps = { glFpsValue.get() },
          started = started,
          lavaScenario = config,
        )
        results += playback
        writeLabReport(context, started, precision, results)
      }
      showFullPlayer = false
      connectedState = null
      benchmarkTrack = null
      delay(400)
    }

    finished = true
    running = false
    reportPath = reportFile(context, started).absolutePath
    status = "Finished"
  }

  val usePlayer = showFullPlayer && connectedState != null
  val playerLava = lavaController.current
  val shownColors = if (usePlayer) playerLava.colors else palette
  val shownBackground = if (usePlayer) playerLava.background else background
  val shownWidth = if (usePlayer) playerLava.renderWidth else scenario.width
  val shownHeight = if (usePlayer) playerLava.renderHeight else scenario.height
  val shownDetail = if (usePlayer) playerLava.detail else if (scenario.detail) 1f else 0f
  val shownActive = if (usePlayer) playerLava.active else true
  val shownSpeed = if (usePlayer) playerLava.speed else 0.55f
  val shownDim = if (usePlayer) playerLava.dim else 0f

  Box(Modifier.fillMaxSize().background(shownBackground)) {
    TvLavaBackground(
      colors = shownColors,
      background = shownBackground,
      active = shownActive,
      renderWidth = shownWidth,
      renderHeight = shownHeight,
      speed = shownSpeed,
      dim = shownDim,
      detail = shownDetail,
      precision = precision,
      scrimTone = if (usePlayer) playerLava.scrimTone else Color.Transparent,
      scrimAlphas = if (usePlayer) playerLava.scrimAlphas else emptyList(),
      targetFps = scenario.targetFps,
      onFps = {
        glFpsValue.set(it)
        if (!usePlayer) glFpsDisplay = it
      },
    )
    if (usePlayer) {
      val state = connectedState
      if (state != null) {
        CompositionLocalProvider(LocalLavaController provides lavaController) {
          TvFullPlayer(
            state = state,
            client = syncClient,
            controller = mediaController,
            playbackState = playbackState,
            pendingTrack = benchmarkTrack?.takeIf { it.id != playbackMediaId },
            firstFocus = playerFocus,
            showAlbumYear = true,
            colourCodedLyrics = true,
            onOpenArtist = {},
            onOpenAlbum = {},
            onRatingApplied = { _, _ -> },
            onClose = {},
          )
        }
      }
      return@Box
    }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.52f)))
    Column(
      Modifier.fillMaxSize().padding(horizontal = 42.dp, vertical = 28.dp)
        .verticalScroll(rememberScrollState()),
      verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
      Text(
        "ETERNAL TV LAVA LAB",
        color = Color.White,
        fontSize = 18.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = 2.sp,
      )
      Text(
        "Fixed per-frame benchmark for Android TV and streaming devices",
        color = accent,
        fontSize = 15.sp,
      )
      Text(
        "${scenario.width}x${scenario.height} | detail ${if (scenario.detail) "on" else "off"} | target " +
          "${if (scenario.targetFps <= 0) "unlimited" else "${scenario.targetFps} fps"}",
        color = Color.White,
        fontSize = 24.sp,
        fontWeight = FontWeight.SemiBold,
      )
      Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
        Text("UI ${if (running) "measuring" else status}", color = Color.White, fontSize = 16.sp)
        Text("GL $glFpsDisplay fps", color = Color.White, fontSize = 16.sp)
      }
      Text(status, color = Color.White.copy(alpha = 0.72f), fontSize = 13.sp)
      if (finished && reportPath.isNotBlank()) {
        Text("Report: $reportPath", color = Color.White.copy(alpha = 0.72f), fontSize = 13.sp)
      }
      if (!running) {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
          LavaPrecision.entries.forEach { variant ->
            Button(onClick = { precision = variant }, enabled = precision != variant) {
              Text(variant.label)
            }
          }
        }
        Button(onClick = { runToken++ }) {
          Text(if (finished) "Run again" else "Start benchmark")
        }
      }
      if (results.isNotEmpty()) {
        Text(
          "Results written so far: ${results.size}/$TotalLabScenarios",
          color = Color.White.copy(alpha = 0.72f),
          fontSize = 13.sp,
        )
        for (result in results.takeLast(4)) {
          Text(
            "${result.id}: ${result.summary}",
            color = Color.White.copy(alpha = 0.62f),
            fontSize = 11.sp,
          )
        }
      }
    }
  }
}

private fun averageGlFps(samples: List<Int>): String =
  if (samples.isEmpty()) "n/a" else samples.average().roundToInt().toString()

private suspend fun resolvePlaybackTarget(
  client: SyncClient,
  context: Context,
): Result<ResolvedPlayback> = withContext(Dispatchers.IO) {
  runCatching {
    val saved = ConnectionStore(context).load()
      ?: throw IllegalStateException("no paired desktop session")
    var reachable: String? = null
    var lastError: Throwable? = null
    for (candidate in saved.candidates()) {
      val status = runCatching { client.status(candidate, saved.token) }
      if (status.isSuccess) {
        reachable = candidate
        break
      }
      lastError = status.exceptionOrNull()
    }
    val host = reachable ?: throw IllegalStateException(
      "desktop unreachable${lastError?.message?.let { ": $it" } ?: ""}",
    )
    val catalog = client.catalog(host, saved.token)
    val track = catalog.tracks.firstOrNull {
      it.title.trim().equals(PlaybackBenchmarkTrackTitle, ignoreCase = true)
    } ?: throw IllegalStateException(
      "track \"$PlaybackBenchmarkTrackTitle\" not found in the desktop catalog",
    )
    val reply = client.lyrics(host, saved.token, track.id)
      ?: throw IllegalStateException("lyrics not available for $PlaybackBenchmarkTrackTitle")
    val document = reply.document
      ?: throw IllegalStateException("lyrics document missing for $PlaybackBenchmarkTrackTitle")
    if (!document.synced) {
      throw IllegalStateException("lyrics for $PlaybackBenchmarkTrackTitle are not timed")
    }
    val line = findPlaybackBenchmarkLyricLine(document)
      ?: throw IllegalStateException("lyric line not found in $PlaybackBenchmarkTrackTitle")
    ResolvedPlayback(
      state = ClientUiState.Connected(host, saved.token, catalog),
      track = track,
      loaded = LoadedPlayback(
        trackId = track.id,
        trackTitle = track.title,
        item = mediaItem(client, host, track, StreamQuality.Original),
        lyricText = line.text,
        lyricStartMs = playbackBenchmarkLyricStartMs(document, line),
      ),
    )
  }
}

private suspend fun runPlaybackBenchmark(
  activity: Activity,
  loaded: LoadedPlayback,
  controller: MediaController?,
  glFps: () -> Int,
  started: String,
  lavaScenario: TvLabScenario,
): TvLabResult {
  val scenarioId = playbackScenarioId(lavaScenario.targetFps)
  val player = controller ?: return playbackSkipped("media controller unavailable", lavaScenario)
  PerfAudit.start(activity, "tvlab-$started-$scenarioId")
  PerfAudit.mark("playback-load-start")
  val samples = mutableListOf<Int>()
  var playedFrom: Long? = null
  var playedTo: Long? = null
  var seekDelta: Long? = null
  try {
    runCatching { player.stop() }
    runCatching { player.clearMediaItems() }
    player.playWhenReady = false
    player.setMediaItem(loaded.item)
    player.prepare()
    if (!awaitPlaybackState(player, Player.STATE_READY, PlaybackPrepareTimeoutMillis)) {
      throw PlaybackBenchmarkAbort("prepare-timeout")
    }
    PerfAudit.mark("playback-prepared")
    PerfAudit.mark("seek-start")
    PerfAudit.mark("seek-to-${loaded.lyricStartMs}ms")
    player.seekTo(loaded.lyricStartMs)
    player.play()
    player.playWhenReady = true
    if (!awaitPlaying(player, PlaybackStartTimeoutMillis)) {
      throw PlaybackBenchmarkAbort("start-timeout")
    }
    PerfAudit.mark("playback-started")
    playedFrom = player.currentPosition.coerceAtLeast(0)
    seekDelta = playedFrom - loaded.lyricStartMs
    PerfAudit.mark("seek-delta-${seekDelta}ms")
    val windowStart = System.nanoTime()
    while ((System.nanoTime() - windowStart) / 1_000_000L < PlaybackBenchmarkWindowMillis) {
      delay(SampleMillis)
      samples.add(glFps())
    }
    playedTo = player.currentPosition.coerceAtLeast(0)
    PerfAudit.mark("playback-stop")
  } catch (cancelled: kotlinx.coroutines.CancellationException) {
    throw cancelled
  } catch (aborted: PlaybackBenchmarkAbort) {
    PerfAudit.mark("playback-${aborted.reason}")
  } catch (failure: Throwable) {
    PerfAudit.mark("playback-error-${failure.javaClass.simpleName}")
    Log.w("EternalTvLavaLab", "playback benchmark failed", failure)
  } finally {
    runCatching {
      player.pause()
      player.stop()
      player.clearMediaItems()
      player.playWhenReady = false
    }
    PerfAudit.mark("playback-ended")
  }
  val stopped = PerfAudit.stopWithPhases(
    activity,
    listOf(
      PerfAudit.PhaseWindow("prepare", "playback-load-start", "playback-prepared"),
      PerfAudit.PhaseWindow("seek", "seek-start", "playback-started"),
      PerfAudit.PhaseWindow("steady", "playback-started", "playback-stop"),
    ),
  )
  val summary = stopped?.summary ?: "no frame metrics"
  val phases = stopped?.phases.orEmpty()
  val gl = averageGlFps(samples)
  Log.i(
    "EternalTvLavaLab",
    "playback benchmark $scenarioId ${loaded.trackTitle} lyric=${loaded.lyricStartMs}ms " +
      "from=${playedFrom ?: -1} to=${playedTo ?: -1} gl=$gl",
  )
  return TvLabResult(
    id = scenarioId,
    kind = "playback",
    width = lavaScenario.width,
    height = lavaScenario.height,
    detail = lavaScenario.detail,
    targetFps = lavaScenario.targetFps,
    glFps = gl,
    summary = summary,
    trackId = loaded.trackId,
    trackTitle = loaded.trackTitle,
    lyricText = loaded.lyricText,
    lyricStartMs = loaded.lyricStartMs,
    playedFromMs = playedFrom,
    playedToMs = playedTo,
    seekDeltaMs = seekDelta,
    phaseSummaries = phases,
  )
}

private fun playbackSkipped(reason: String, lavaScenario: TvLabScenario): TvLabResult {
  Log.w("EternalTvLavaLab", "playback benchmark skipped: $reason")
  return TvLabResult(
    id = playbackScenarioId(lavaScenario.targetFps),
    kind = "playback",
    width = lavaScenario.width,
    height = lavaScenario.height,
    detail = lavaScenario.detail,
    targetFps = lavaScenario.targetFps,
    glFps = "n/a",
    summary = "skipped: $reason",
    skippedReason = reason,
  )
}

private suspend fun awaitPlaybackState(player: Player, state: Int, timeoutMillis: Long): Boolean {
  val start = System.nanoTime()
  while (player.playbackState != state) {
    if ((System.nanoTime() - start) / 1_000_000L >= timeoutMillis) return false
    delay(25)
  }
  return true
}

private suspend fun awaitPlaying(player: Player, timeoutMillis: Long): Boolean {
  val start = System.nanoTime()
  while (!player.isPlaying) {
    if ((System.nanoTime() - start) / 1_000_000L >= timeoutMillis) return false
    delay(25)
  }
  return true
}

private fun reportFile(context: Context, started: String): File {
  val root = File(context.getExternalFilesDir(null), "lava-lab").apply { mkdirs() }
  return File(root, "tv-lava-lab-$started.json")
}

private fun writeLabReport(
  context: Context,
  started: String,
  precision: LavaPrecision,
  results: List<TvLabResult>,
) {
  val json = JSONObject()
  json.put("schema", 3)
  json.put("tool", "eternal-tv-lava-lab")
  json.put("precision", precision.name)
  json.put("started", started)
  json.put("device", "${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}")
  json.put("android", android.os.Build.VERSION.RELEASE)
  json.put("sdk", android.os.Build.VERSION.SDK_INT)
  val metrics = context.resources.displayMetrics
  json.put("display", "${metrics.widthPixels}x${metrics.heightPixels} @ ${context.display?.refreshRate ?: 0f} Hz")
  val thermal = (context.getSystemService(Context.POWER_SERVICE) as? PowerManager)?.currentThermalStatus ?: -1
  json.put("thermal", thermal)
  val array = JSONArray()
  results.forEach { result ->
    array.put(
      JSONObject().apply {
        put("id", result.id)
        put("kind", result.kind)
        put("width", result.width)
        put("height", result.height)
        put("detail", result.detail)
        put("targetFps", result.targetFps)
        put("glFps", result.glFps)
        put("summary", result.summary)
        if (result.kind == "playback") {
          put("full_player", true)
          if (result.trackId.isNotBlank()) put("track_id", result.trackId)
          if (result.trackTitle.isNotBlank()) put("track_title", result.trackTitle)
          if (result.lyricText.isNotBlank()) put("lyric_text", result.lyricText)
          result.lyricStartMs?.let { put("lyric_start_ms", it) }
          result.playedFromMs?.let { put("played_from_ms", it) }
          result.playedToMs?.let { put("played_to_ms", it) }
          result.seekDeltaMs?.let { put("seek_delta_ms", it) }
          if (result.skippedReason.isNotBlank()) put("skipped_reason", result.skippedReason)
          if (result.phaseSummaries.isNotEmpty()) {
            put("phases", JSONObject(result.phaseSummaries))
          }
        }
      },
    )
  }
  json.put("scenarios", array)
  val file = reportFile(context, started)
  val latest = File(file.parentFile, "tv-lava-lab-latest.json")
  runCatching {
    file.writeText(json.toString(2), Charsets.UTF_8)
    latest.writeText(json.toString(2), Charsets.UTF_8)
  }.onFailure { Log.w("EternalTvLavaLab", "could not write report", it) }
}
