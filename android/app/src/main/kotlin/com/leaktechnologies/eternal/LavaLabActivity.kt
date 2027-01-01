package com.leaktechnologies.eternal

import android.app.ActivityManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.Debug
import android.os.PowerManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leaktechnologies.eternal.tv.TvLavaBackground
import com.leaktechnologies.eternal.tv.LavaPrecision
import com.leaktechnologies.eternal.ui.main.AnimatedPlayerBackground
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import com.leaktechnologies.eternal.ui.theme.FontChoice
import com.leaktechnologies.eternal.ui.theme.ThemeChoice
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.MoreExecutors
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.playback.PlaybackService
import com.leaktechnologies.eternal.playback.rememberPlaybackUiState
import com.leaktechnologies.eternal.ui.main.ClientUiState
import com.leaktechnologies.eternal.ui.main.FullPlayer
import com.leaktechnologies.eternal.ui.main.StreamQuality
import com.leaktechnologies.eternal.ui.main.mediaItem

/**
 * Debug-only lava benchmark. It compares the current Compose CPU mesh with the
 * shared GL shader and the updated detail layer, with on-screen metrics and a
 * copyable report. No host connection is required.
 */
class LavaLabActivity : ComponentActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    setContent {
      EternalTheme(fontChoice = FontChoice.Default, theme = ThemeChoice.EternalDark) {
        LavaLabScreen(onClose = { finish() })
      }
    }
  }
}

private enum class LavaMode(val label: String) {
  CpuLegacy("CPU legacy"),
  GpuUpdated("GPU updated"),
}

private data class LavaResolution(val label: String, val width: Int, val height: Int)

private data class Scenario(
  val label: String,
  val mode: LavaMode,
  val width: Int,
  val height: Int,
  val detail: Boolean,
  val targetFps: Int,
  val precision: LavaPrecision = LavaPrecision.FullHighp,
)

private val Resolutions = listOf(
  LavaResolution("640x360", 640, 360),
  LavaResolution("960x540", 960, 540),
  LavaResolution("1280x720", 1280, 720),
  LavaResolution("1440x3120", 1440, 3120),
)

private val Scenarios = listOf(
  Scenario("CPU mesh 48", LavaMode.CpuLegacy, 0, 0, false, 0),
  Scenario("GPU 640x360 detail 30", LavaMode.GpuUpdated, 640, 360, true, 30),
  Scenario("GPU 640x360 no detail 30", LavaMode.GpuUpdated, 640, 360, false, 30),
  Scenario("GPU 960x540 detail 30", LavaMode.GpuUpdated, 960, 540, true, 30),
  Scenario("GPU 960x540 detail 60", LavaMode.GpuUpdated, 960, 540, true, 60),
  Scenario("GPU 960x540 detail unlimited", LavaMode.GpuUpdated, 960, 540, true, 0),
  Scenario("GPU mixed 960x540 detail 60", LavaMode.GpuUpdated, 960, 540, true, 60, LavaPrecision.MixedNoise),
  Scenario("GPU mixed 960x540 detail unlimited", LavaMode.GpuUpdated, 960, 540, true, 0, LavaPrecision.MixedNoise),
)

@Composable
private fun LavaLabScreen(onClose: () -> Unit) {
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
  val context = LocalContext.current
  val scope = rememberCoroutineScope()
  var mode by remember { mutableStateOf(LavaMode.GpuUpdated) }
  var detail by remember { mutableStateOf(true) }
  var resolutionIndex by remember { mutableIntStateOf(1) }
  var targetFps by remember { mutableIntStateOf(30) }
  var precision by remember { mutableStateOf(LavaPrecision.FullHighp) }
  var uiFps by remember { mutableIntStateOf(0) }
  var gpuFps by remember { mutableIntStateOf(0) }
  var glInfo by remember { mutableStateOf("") }
  var report by remember { mutableStateOf("") }
  var showReport by remember { mutableStateOf(false) }
  var running by remember { mutableStateOf(false) }
  var status by remember { mutableStateOf("Ready") }
  val uiFrames = remember { AtomicLong() }
  val resolution = Resolutions[resolutionIndex]

  var playerMode by remember { mutableStateOf(false) }
  var playerLoading by remember { mutableStateOf(false) }
  var playerError by remember { mutableStateOf<String?>(null) }
  var connectedState by remember { mutableStateOf<ClientUiState.Connected?>(null) }
  var playerTrack by remember { mutableStateOf<CatalogTrack?>(null) }
  val mediaController = remember { mutableStateOf<MediaController?>(null) }
  val playbackUi = rememberPlaybackUiState(mediaController.value)
  val currentPlayback by remember(playbackUi) { derivedStateOf { playbackUi.value } }
  val syncClient = remember { SyncClient() }

  DisposableEffect(Unit) {
    val token = SessionToken(context, android.content.ComponentName(context, PlaybackService::class.java))
    val future = MediaController.Builder(context, token).buildAsync()
    future.addListener(
      { mediaController.value = runCatching { future.get() }.getOrNull() },
      MoreExecutors.directExecutor(),
    )
    onDispose {
      runCatching { MediaController.releaseFuture(future) }
      mediaController.value?.release()
      mediaController.value = null
    }
  }

  fun startPlayerPlayback() {
    if (playerLoading) return
    playerLoading = true
    playerError = null
    scope.launch {
      val result = withContext(Dispatchers.IO) {
        runCatching {
          val saved = ConnectionStore(context).load() ?: error("No paired desktop session")
          var host: String? = null
          for (candidate in saved.candidates()) {
            val ok = runCatching { syncClient.status(candidate, saved.token) }.isSuccess
            if (ok) { host = candidate; break }
          }
          val reachable = host ?: error("Desktop unreachable")
          val catalog = syncClient.catalog(reachable, saved.token)
          val track = catalog.tracks.firstOrNull() ?: error("No tracks in catalog")
          Triple(ClientUiState.Connected(reachable, saved.token, catalog), track, reachable)
        }
      }
      result.onSuccess { (state, track, host) ->
        connectedState = state
        playerTrack = track
        val controller = mediaController.value
        if (controller != null) {
          controller.setMediaItems(listOf(mediaItem(syncClient, host, track, StreamQuality.Original)))
          controller.prepare()
          controller.playWhenReady = true
        } else {
          playerError = "Media controller unavailable"
        }
        playerMode = true
        status = "Player playback: ${track.title}"
      }.onFailure {
        playerError = it.message ?: "Playback setup failed"
        status = "Playback setup failed"
      }
      playerLoading = false
    }
  }

  LaunchedEffect(Unit) {
    var frames = 0
    var last = withFrameNanos { it }
    while (true) {
      withFrameNanos { now ->
        frames++
        uiFrames.incrementAndGet()
        if (now - last >= 1_000_000_000L) {
          uiFps = frames
          frames = 0
          last = now
        }
      }
    }
  }

  fun copyReport() {
    if (report.isBlank()) return
    val clipboard = context.getSystemService(ClipboardManager::class.java)
    clipboard?.setPrimaryClip(ClipData.newPlainText("Lava Lab report", report))
    Toast.makeText(context, "Lava Lab report copied", Toast.LENGTH_SHORT).show()
  }

  fun runBenchmark() {
    if (running) return
    running = true
    report = ""
    showReport = false
    scope.launch {
      val lines = mutableListOf<String>()
      for (scenario in Scenarios) {
        status = "Running ${scenario.label}..."
        mode = scenario.mode
        detail = scenario.detail
        targetFps = scenario.targetFps
        precision = scenario.precision
        if (scenario.mode == LavaMode.GpuUpdated) {
          resolutionIndex = Resolutions.indexOfFirst {
            it.width == scenario.width && it.height == scenario.height
          }.coerceAtLeast(0)
        }
        delay(1400)
        val uiStart = uiFrames.get()
        val gpuSamples = mutableListOf<Int>()
        val startNanos = System.nanoTime()
        repeat(12) {
          delay(500)
          if (scenario.mode == LavaMode.GpuUpdated) gpuSamples += gpuFps
        }
        val seconds = (System.nanoTime() - startNanos) / 1_000_000_000.0
        val uiDelta = uiFrames.get() - uiStart
        val ui = if (seconds > 0) (uiDelta / seconds).roundToInt() else 0
        val gpu = if (gpuSamples.isEmpty()) "-"
        else gpuSamples.average().roundToInt().toString()
        val target = if (scenario.targetFps == 0) "unlimited" else scenario.targetFps.toString()
        val internal = if (scenario.mode == LavaMode.CpuLegacy) "48 cells"
        else "${scenario.width}x${scenario.height}"
        lines += "${scenario.label} | precision=${scenario.precision.label} | internal=$internal | detail=${if (scenario.detail) "on" else "off"} " +
          "| target=$target | uiFps=$ui | gpuFps=$gpu | uiFrameMs=${
            if (ui > 0) "%.2f".format(Locale.US, 1000.0 / ui) else "-"
          }"
      }
      report = buildReport(context, glInfo, lines)
      status = "Finished"
      running = false
      showReport = true
    }
  }

  Box(Modifier.fillMaxSize().background(background)) {
    val activeState = connectedState
    val activeTrack = playerTrack
    val controller = mediaController.value
    if (playerMode && activeState != null && activeTrack != null) {
      FullPlayer(
        state = activeState,
        client = syncClient,
        controller = controller,
        playback = currentPlayback,
        track = activeTrack,
        preparing = false,
        deviceName = Build.MODEL,
        showAlbumYear = true,
        colourCodedLyrics = true,
        quality = StreamQuality.Original,
        downloadStatus = null,
        onQualityChange = {},
        showQueue = false,
        onShowQueue = {},
        onDismissQueue = {},
        onClose = { playerMode = false; controller?.pause() },
      )
      Surface(
        color = Color.Black.copy(alpha = 0.45f),
        shape = RoundedCornerShape(10.dp),
        modifier = Modifier.padding(10.dp).align(Alignment.TopStart),
      ) {
        Text(
          "LAB UI ${uiFps} fps / GPU ${gpuFps} fps / ${resolution.width}x${resolution.height}",
          color = Color.White,
          fontSize = 11.sp,
          modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
        )
      }
    } else {
      when (mode) {
        LavaMode.CpuLegacy -> AnimatedPlayerBackground(
          vibrant = palette[0],
          muted = palette[2],
          washVibrant = palette[0],
          washMuted = palette[2],
          accent = accent,
          background = background,
          active = true,
          colors = palette,
          neutral = palette[6],
        )

        LavaMode.GpuUpdated -> TvLavaBackground(
          colors = palette,
          background = background,
          active = true,
          renderWidth = resolution.width,
          renderHeight = resolution.height,
          frost = false,
          temperature = 0f,
          detail = if (detail) 1f else 0f,
          precision = precision,
          targetFps = targetFps,
          onFps = { gpuFps = it },
          onGlInfo = { glInfo = it },
        )
      }

    Surface(
      color = Color.Black.copy(alpha = 0.62f),
      shape = RoundedCornerShape(14.dp),
      modifier = Modifier.padding(16.dp).align(Alignment.TopStart),
    ) {
      Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text(
          "LAVA LAB",
          color = Color.White,
          fontSize = 13.sp,
          fontWeight = FontWeight.Bold,
          letterSpacing = 2.sp,
        )
        Text(mode.label, color = accent, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
        Text("UI ${uiFps} fps", color = Color.White, fontSize = 14.sp)
        if (mode == LavaMode.GpuUpdated) {
          Text("GPU ${gpuFps} fps", color = Color.White, fontSize = 14.sp)
          Text(
            "${resolution.width}x${resolution.height} / ${precision.label} / detail ${if (detail) "on" else "off"} / target ${
              if (targetFps == 0) "unlimited" else targetFps
            }",
            color = Color.White.copy(alpha = 0.75f),
            fontSize = 12.sp,
          )
        } else {
          Text("Compose mesh - 48 cells", color = Color.White.copy(alpha = 0.75f), fontSize = 12.sp)
        }
        Text(status, color = Color.White.copy(alpha = 0.65f), fontSize = 11.sp)
      }
    }

    Column(
      Modifier.align(Alignment.BottomCenter).padding(16.dp),
      verticalArrangement = Arrangement.spacedBy(8.dp),
      horizontalAlignment = Alignment.CenterHorizontally,
    ) {
      Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        LavaMode.entries.forEach { entry ->
          FilterChip(
            selected = mode == entry,
            onClick = { if (!running) mode = entry },
            label = { Text(entry.label) },
          )
        }
      }
      if (mode == LavaMode.GpuUpdated) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
          LavaPrecision.entries.forEach { variant ->
            FilterChip(
              selected = precision == variant,
              onClick = { if (!running) precision = variant },
              label = { Text(variant.label) },
            )
          }
        }
        Row(
          horizontalArrangement = Arrangement.spacedBy(8.dp),
          verticalAlignment = Alignment.CenterVertically,
        ) {
          Resolutions.forEachIndexed { index, item ->
            FilterChip(
              selected = resolutionIndex == index,
              onClick = { if (!running) resolutionIndex = index },
              label = { Text(item.label) },
            )
          }
          FilterChip(
            selected = targetFps == 0,
            onClick = { if (!running) targetFps = if (targetFps == 0) 30 else 0 },
            label = { Text(if (targetFps == 0) "Unlimited" else "30 fps") },
          )
          Text("Detail", color = Color.White, fontSize = 13.sp)
          Switch(checked = detail, onCheckedChange = { if (!running) detail = it })
        }
      }
      Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(onClick = { runBenchmark() }, enabled = !running) { Text("Run benchmark") }
        Button(onClick = { startPlayerPlayback() }, enabled = !running && !playerLoading) {
          Text(if (playerLoading) "Loading..." else "Player view")
        }
        Button(onClick = { copyReport() }, enabled = report.isNotBlank()) { Text("Copy report") }
        Button(onClick = onClose, enabled = !running) { Text("Close") }
      }
      if (playerError != null) {
        Text(playerError ?: "", color = Color(0xFFFFB4AB), fontSize = 11.sp)
      }
    }
    }
  }

  if (showReport) {
    AlertDialog(
      onDismissRequest = { showReport = false },
      title = { Text("Lava Lab report") },
      text = {
        SelectionContainer {
          Text(
            report,
            fontSize = 11.sp,
            modifier = Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState()),
          )
        }
      },
      confirmButton = {
        TextButton(onClick = { copyReport() }) { Text("Copy") }
      },
      dismissButton = {
        TextButton(onClick = { showReport = false }) { Text("Close") }
      },
    )
  }
}

private fun buildReport(context: Context, glInfo: String, lines: List<String>): String {
  val metrics = context.resources.displayMetrics
  val display = context.display
  val refresh = display?.refreshRate ?: 0f
  val thermal = if (Build.VERSION.SDK_INT >= 29) {
    (context.getSystemService(Context.POWER_SERVICE) as? PowerManager)?.currentThermalStatus ?: -1
  } else {
    -1
  }
  val battery = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
  val batteryTemp = battery?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0)?.div(10f) ?: -1f
  val memory = Debug.MemoryInfo()
  Debug.getMemoryInfo(memory)
  val activityManager = context.getSystemService(ActivityManager::class.java)
  val timestamp = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date())
  return buildString {
    appendLine("Eternal Lava Lab report")
    appendLine("Device: ${Build.MANUFACTURER} ${Build.MODEL}")
    appendLine("Android: ${Build.VERSION.RELEASE} (SDK ${Build.VERSION.SDK_INT})")
    appendLine("ABI: ${Build.SUPPORTED_ABIS.joinToString()}")
    appendLine("Display: ${metrics.widthPixels}x${metrics.heightPixels} @ ${"%.1f".format(Locale.US, refresh)} Hz, density ${metrics.densityDpi}")
    appendLine("GPU: ${glInfo.ifBlank { "not reported" }}")
    appendLine("Thermal: status=$thermal, battery=${"%.1f".format(Locale.US, batteryTemp)} C")
    appendLine("PSS: ${memory.totalPss} KB, memory class: ${activityManager?.memoryClass ?: -1} MB")
    appendLine("Timestamp: $timestamp")
    appendLine()
    appendLine("scenario | internal | detail | target | uiFps | gpuFps | uiFrameMs")
    lines.forEach { appendLine(it) }
    appendLine()
    appendLine("Notes: GPU FPS is measured on the GL render thread; UI FPS is the Compose frame loop. Unlimited target means the render loop was allowed to run as fast as it could.")
  }
}
