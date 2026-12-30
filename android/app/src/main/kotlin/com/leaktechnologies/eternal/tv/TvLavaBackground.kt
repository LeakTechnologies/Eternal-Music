package com.leaktechnologies.eternal.tv

import android.content.Context
import android.graphics.SurfaceTexture
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.GLES20
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Log
import android.view.TextureView
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.viewinterop.AndroidView
import com.leaktechnologies.eternal.BuildConfig
import com.leaktechnologies.eternal.ui.main.blend
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/**
 * Keep the field inside the subdued range expected behind text. A bright or
 * white artwork tone is pulled toward the page background until it can no
 * longer wash out the surface; normal coloured tones keep their hue.
 */
/** One process-wide phase origin, so replacing a camera/screen does not restart
 * the field's motion from zero. */
private val LavaOriginNanos by lazy { SystemClock.elapsedRealtimeNanos() }

internal enum class LavaSlot { DETAIL, PLAYER }

/**
 * One fixed TV field resolution for the base, detail and player slots. Switching
 * slots previously resized the shared TextureView buffer; keeping one internal
 * size avoids the resize hitch when minimizing the full player.
 */
internal const val TvLavaRenderWidth = 480
internal const val TvLavaRenderHeight = 270

internal enum class LavaPrecision(val label: String) {
  FullHighp("Full highp"),
  MixedNoise("Mixed noise"),
}

internal fun lavaPrecisionPrefix(precision: LavaPrecision, debug: Boolean): String =
  if (debug && precision == LavaPrecision.MixedNoise) "#define LAVA_MIXED_PRECISION\n" else ""

internal data class LavaParams(
  val colors: List<Color> = listOf(Color(0xFF123A36), Color(0xFF1D4A45), Color(0xFF0E1B20)),
  val background: Color = Color(0xFF0E1B20),
  val active: Boolean = true,
  val speed: Float = 0.55f,
  val dim: Float = 0f,
  val detail: Float = 1f,
  val renderWidth: Int = 640,
  val renderHeight: Int = 360,
  val scrimTone: Color = Color.Transparent,
  val scrimAlphas: List<Float> = emptyList(),
)

/**
 * One GL lava host serves every TV screen. Screens publish a base or overlay
 * palette instead of creating their own AndroidView, so the context, clock and
 * motion survive navigation and playback.
 */
internal class LavaController {
  private var base by mutableStateOf(
    LavaParams(renderWidth = TvLavaRenderWidth, renderHeight = TvLavaRenderHeight),
  )
  private var detail by mutableStateOf<LavaParams?>(null)
  private var player by mutableStateOf<LavaParams?>(null)

  val current: LavaParams
    get() = player ?: detail ?: base

  fun publishBase(params: LavaParams) { base = params }

  fun publishOverlay(slot: LavaSlot, params: LavaParams) {
    when (slot) {
      LavaSlot.DETAIL -> detail = params
      LavaSlot.PLAYER -> player = params
    }
  }

  fun removeOverlay(slot: LavaSlot) {
    when (slot) {
      LavaSlot.DETAIL -> detail = null
      LavaSlot.PLAYER -> player = null
    }
  }
}

internal val LocalLavaController = compositionLocalOf<LavaController> {
  error("LocalLavaController is not provided")
}

@Composable
internal fun LavaBase(
  colors: List<Color>,
  background: Color,
  active: Boolean,
  speed: Float = 0.55f,
  dim: Float = 0f,
  detail: Float = 1f,
  renderWidth: Int = 320,
  renderHeight: Int = 180,
  scrimTone: Color = Color.Transparent,
  scrimAlphas: List<Float> = emptyList(),
) {
  val controller = LocalLavaController.current
  val params = remember(
    colors, background, active, speed, dim, detail, renderWidth, renderHeight,
    scrimTone, scrimAlphas,
  ) {
    LavaParams(colors, background, active, speed, dim, detail, renderWidth, renderHeight, scrimTone, scrimAlphas)
  }
  SideEffect { controller.publishBase(params) }
}

@Composable
internal fun LavaOverlay(
  slot: LavaSlot,
  colors: List<Color>,
  background: Color,
  active: Boolean,
  speed: Float = 0.55f,
  dim: Float = 0f,
  detail: Float = 1f,
  renderWidth: Int = 640,
  renderHeight: Int = 360,
  scrimTone: Color = Color.Transparent,
  scrimAlphas: List<Float> = emptyList(),
) {
  val controller = LocalLavaController.current
  val params = remember(
    colors, background, active, speed, dim, detail, renderWidth, renderHeight,
    scrimTone, scrimAlphas,
  ) {
    LavaParams(colors, background, active, speed, dim, detail, renderWidth, renderHeight, scrimTone, scrimAlphas)
  }
  DisposableEffect(slot) { onDispose { controller.removeOverlay(slot) } }
  SideEffect { controller.publishOverlay(slot, params) }
}

@Composable
internal fun ClearLavaOverlay(slot: LavaSlot) {
  val controller = LocalLavaController.current
  DisposableEffect(slot) { onDispose { controller.removeOverlay(slot) } }
  SideEffect { controller.removeOverlay(slot) }
}

internal fun subduedLavaTone(color: Color, background: Color): Color {
  var result = color.blend(background, 0.12f)
  repeat(12) {
    if (result.luminance() <= 0.34f) return result
    result = result.blend(background, 0.10f)
  }
  return background
}

/**
 * TV-only artwork field.
 *
 * Artwork-derived colours drift independently through a normalized Gaussian
 * field. A slow domain warp and aspect correction keep the surface continuous
 * rather than producing fixed corners or discrete blobs on a flat base. The
 * renderer is one full-screen shader pass behind the Compose content.
 *
 * It renders into a [TextureView], not a GLSurfaceView. A SurfaceView is a
 * separate window layer, so it cannot slide, clip or fade with the Compose
 * player sheet: it snaps into its final bounds while the UI animates. A
 * TextureView is part of the view hierarchy, so the frost background moves with
 * the sheet and shares its transform exactly.
 */
@Composable
internal fun TvLavaBackground(
  colors: List<Color>,
  background: Color,
  active: Boolean,
  modifier: Modifier = Modifier,
  renderWidth: Int = 960,
  renderHeight: Int = 540,
  speed: Float = 0.55f,
  dim: Float = 0f,
  scrimTone: Color = Color.Transparent,
  scrimAlphas: List<Float> = emptyList(),
  frost: Boolean = false,
  frostSeed: Long = 0L,
  temperature: Float = 0f,
  detail: Float = 0f,
  precision: LavaPrecision = LavaPrecision.FullHighp,
  // The TV panel is 60 Hz and the field is now the main background; 30 fps
  // read as stepping during slow drift.
  targetFps: Int = 60,
  onFps: ((Int) -> Unit)? = null,
  onGlInfo: ((String) -> Unit)? = null,
) {
  val palette = remember(colors, background, dim) {
    val data = FloatArray(8 * 3)
    for (index in 0 until 8) {
      val source = colors.getOrNull(index) ?: colors.lastOrNull() ?: background
      val color = subduedLavaTone(source.blend(background, dim.coerceIn(0f, 0.8f)), background)
      data[index * 3] = color.red
      data[index * 3 + 1] = color.green
      data[index * 3 + 2] = color.blue
    }
    data
  }
  val viewRef = remember { arrayOfNulls<TvLavaTextureView>(1) }
  val seed = remember(frostSeed) { (frostSeed and 0xFFFFL).toFloat() }
  // Render into a fixed low-resolution TextureView and let Compose scale the
  // layer to the screen. Relying on TextureView's own buffer-to-view transform
  // broke after the activity returned from background: the 640x360 buffer was
  // drawn 1:1 in the bottom-left corner instead of filling the surface.
  BoxWithConstraints(
    modifier = modifier.fillMaxSize().background(background).clipToBounds(),
  ) {
    val density = LocalDensity.current.density
    val scaleX = constraints.maxWidth / renderWidth.toFloat()
    val scaleY = constraints.maxHeight / renderHeight.toFloat()
    // The precision variant is compiled into the GL program, so changing it in
    // the lab replaces the view and its context instead of reusing a program.
    key(precision) {
      AndroidView(
        factory = { context ->
          TvLavaTextureView(context, renderWidth, renderHeight, speed, precision).also {
            viewRef[0] = it
            it.setPalette(palette)
            it.setActive(active)
            it.setFrost(frost, seed)
            it.setTemperature(temperature)
            it.setDetail(detail)
            it.setScrim(scrimTone, scrimAlphas)
            it.setTargetFps(targetFps)
          }
        },
        update = { view ->
          view.setRenderSize(renderWidth, renderHeight)
          view.setPalette(palette)
          view.setSpeed(speed)
          view.setActive(active)
          view.setFrost(frost, seed)
          view.setTemperature(temperature)
          view.setDetail(detail)
          view.setScrim(scrimTone, scrimAlphas)
          view.setTargetFps(targetFps)
        },
        modifier = Modifier
          .requiredSize((renderWidth / density).dp, (renderHeight / density).dp)
          .graphicsLayer {
            this.scaleX = scaleX
            this.scaleY = scaleY
            transformOrigin = TransformOrigin(0f, 0f)
          },
      )
    }
  }
  val fpsCallback by rememberUpdatedState(onFps)
  val glCallback by rememberUpdatedState(onGlInfo)
  LaunchedEffect(Unit) {
    var lastFrames = 0L
    var lastNanos = System.nanoTime()
    var reportedGl = false
    while (true) {
      delay(500)
      val view = viewRef[0] ?: continue
      if (!reportedGl) {
        val info = view.glInfo()
        if (info.isNotBlank()) {
          reportedGl = true
          glCallback?.invoke(info)
        }
      }
      if (fpsCallback == null) continue
      val frames = view.renderedFrames()
      val now = System.nanoTime()
      val elapsed = (now - lastNanos).coerceAtLeast(1)
      val fps = (((frames - lastFrames) * 1_000_000_000L) / elapsed).toInt()
      lastFrames = frames
      lastNanos = now
      fpsCallback?.invoke(fps)
    }
  }
  DisposableEffect(Unit) {
    onDispose { viewRef[0]?.release() }
  }
}

private class TvLavaTextureView(
  context: Context,
  initialWidth: Int,
  initialHeight: Int,
  speed: Float,
  precision: LavaPrecision,
) : TextureView(context), TextureView.SurfaceTextureListener {
  @Volatile private var renderWidth = initialWidth
  @Volatile private var renderHeight = initialHeight

  fun setRenderSize(width: Int, height: Int) {
    val w = width.coerceAtLeast(16)
    val h = height.coerceAtLeast(16)
    if (w == renderWidth && h == renderHeight) return
    renderWidth = w
    renderHeight = h
    surfaceTexture?.setDefaultBufferSize(w, h)
    renderer.requestSize(w, h)
  }
  private val renderer = LavaRenderer(speed, precision)
  private val drawing = AtomicBoolean(true)
  private var thread: LavaRenderThread? = null
  private var animationActive = true

  init {
    surfaceTextureListener = this
    isOpaque = true
  }

  fun setPalette(values: FloatArray) {
    renderer.setPalette(values)
  }

  fun setSpeed(value: Float) {
    renderer.speed = value
  }

  fun setActive(value: Boolean) {
    animationActive = value
    updateDrawing()
  }

  fun setFrost(value: Boolean, seed: Float) {
    renderer.frost = value
    renderer.seed = seed
  }

  fun setTemperature(value: Float) {
    renderer.temperature = value.coerceIn(-1f, 1f)
  }

  fun setDetail(value: Float) {
    renderer.detail = value.coerceIn(0f, 1f)
  }

  fun setScrim(tone: Color, alphas: List<Float>) {
    val active = alphas.any { it > 0.0001f }
    renderer.scrimR = if (active) tone.red else 0f
    renderer.scrimG = if (active) tone.green else 0f
    renderer.scrimB = if (active) tone.blue else 0f
    renderer.scrimA0 = alphas.getOrElse(0) { 0f }
    renderer.scrimA1 = alphas.getOrElse(1) { 0f }
    renderer.scrimA2 = alphas.getOrElse(2) { 0f }
    renderer.scrimA3 = alphas.getOrElse(3) { 0f }
    renderer.scrimA4 = alphas.getOrElse(4) { 0f }
    renderer.scrimA5 = if (active) alphas.getOrElse(5) { 0f } else 0f
  }

  fun setTargetFps(value: Int) {
    renderer.targetFps = value
  }

  fun renderedFrames(): Long = renderer.renderedFrames.get()

  fun glInfo(): String = renderer.glInfo

  fun release() {
    stopThread()
  }

  private fun updateDrawing() {
    drawing.set(isShown && animationActive)
  }

  override fun onVisibilityChanged(changedView: android.view.View, visibility: Int) {
    super.onVisibilityChanged(changedView, visibility)
    updateDrawing()
  }

  override fun onWindowVisibilityChanged(visibility: Int) {
    super.onWindowVisibilityChanged(visibility)
    updateDrawing()
  }

  override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) {
    surface.setDefaultBufferSize(renderWidth, renderHeight)
    stopThread()
    thread = LavaRenderThread(surface, renderer, renderWidth, renderHeight, drawing).also { it.start() }
  }

  override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) = Unit

  override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
    stopThread()
    return true
  }

  override fun onSurfaceTextureUpdated(surface: SurfaceTexture) = Unit

  override fun onDetachedFromWindow() {
    stopThread()
    super.onDetachedFromWindow()
  }

  private fun stopThread() {
    thread?.shutdown()
    thread = null
  }
}

/**
 * Decide which display-vsync callbacks should render. The old render loop slept
 * in 4 ms steps and landed around 18.4 ms per frame (about 55 fps), which beat
 * against a 60 Hz panel and read as judder. Working from vsync timestamps keeps
 * 60/30/120 Hz targets on exact refresh boundaries and only skips a refresh when
 * the target is lower than the display rate.
 */
internal class LavaFrameSchedule {
  private var nextRenderNanos = 0L
  private var lastTargetFps = 0

  fun reset() {
    nextRenderNanos = 0L
    lastTargetFps = 0
  }

  fun shouldRender(frameTimeNanos: Long, targetFps: Int): Boolean {
    if (targetFps != lastTargetFps) {
      lastTargetFps = targetFps
      nextRenderNanos = 0L
    }
    if (targetFps <= 0) return true
    val interval = 1_000_000_000L / targetFps.coerceIn(1, 240)
    val tolerance = minOf(interval / 4, 2_000_000L)
    if (nextRenderNanos == 0L) {
      nextRenderNanos = frameTimeNanos + interval
      return true
    }
    if (frameTimeNanos < nextRenderNanos - tolerance) return false
    nextRenderNanos += interval
    if (nextRenderNanos <= frameTimeNanos) {
      nextRenderNanos = frameTimeNanos + interval
    }
    return true
  }
}

private class LavaRenderThread(
  private val surfaceTexture: SurfaceTexture,
  private val renderer: LavaRenderer,
  private val width: Int,
  private val height: Int,
  private val drawing: AtomicBoolean,
) : HandlerThread("eternal-lava") {
  @Volatile private var running = true
  private var display = EGL14.EGL_NO_DISPLAY
  private var surface = EGL14.EGL_NO_SURFACE
  private var context = EGL14.EGL_NO_CONTEXT
  private var handler: android.os.Handler? = null
  private var nextFrameMs = 0L

  private val frameRunnable = object : Runnable {
    override fun run() {
      if (!running) return
      val start = SystemClock.elapsedRealtime()
      if (drawing.get()) {
        renderer.draw((SystemClock.elapsedRealtimeNanos() - LavaOriginNanos) / 1_000_000_000f)
        EGL14.eglSwapBuffers(display, surface)
      }
      val h = handler ?: return
      val fps = renderer.targetFps.coerceIn(1, 120)
      val interval = 1000L / fps
      nextFrameMs = if (nextFrameMs == 0L) start + interval else nextFrameMs + interval
      val now = SystemClock.elapsedRealtime()
      if (nextFrameMs <= now) nextFrameMs = now + interval
      val delay = (nextFrameMs - now).coerceAtLeast(0L)
      if (running) h.postDelayed(this, delay)
    }
  }

  fun shutdown() {
    running = false
    handler?.removeCallbacks(frameRunnable)
    quitSafely()
  }

  override fun onLooperPrepared() {
    super.onLooperPrepared()
    if (!running) {
      quitSafely()
      return
    }
    try {
      display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
      val version = IntArray(2)
      if (display == EGL14.EGL_NO_DISPLAY || !EGL14.eglInitialize(display, version, 0, version, 1)) {
        running = false
        quitSafely()
        return
      }
      val attribs = intArrayOf(
        EGL14.EGL_RED_SIZE, 8,
        EGL14.EGL_GREEN_SIZE, 8,
        EGL14.EGL_BLUE_SIZE, 8,
        EGL14.EGL_ALPHA_SIZE, 8,
        EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
        EGL14.EGL_NONE,
      )
      val configs = arrayOfNulls<EGLConfig>(1)
      val count = IntArray(1)
      if (!EGL14.eglChooseConfig(display, attribs, 0, configs, 0, 1, count, 0)) {
        running = false
        quitSafely()
        return
      }
      val config = configs[0]
      if (config == null) {
        running = false
        quitSafely()
        return
      }
      val contextAttribs = intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE)
      context = EGL14.eglCreateContext(
        display, config, EGL14.EGL_NO_CONTEXT, contextAttribs, 0,
      )
      surface = EGL14.eglCreateWindowSurface(
        display, config, surfaceTexture, intArrayOf(EGL14.EGL_NONE), 0,
      )
      if (context == EGL14.EGL_NO_CONTEXT || surface == EGL14.EGL_NO_SURFACE ||
        !EGL14.eglMakeCurrent(display, surface, surface, context)
      ) {
        running = false
        quitSafely()
        return
      }
      renderer.create()
      renderer.resize(width, height)
      val h = android.os.Handler(looper)
      handler = h
      nextFrameMs = SystemClock.elapsedRealtime()
      h.post(frameRunnable)
    } catch (failure: Throwable) {
      // Losing the surface is not fatal: the composable still draws its scrim
      // and the last frame remains until the texture is recreated. A shader
      // that fails to compile lands here too, so keep the cause visible.
      Log.e("EternalLava", "lava renderer stopped before its first frame", failure)
      running = false
      quitSafely()
    }
  }

  override fun run() {
    try {
      super.run()
    } finally {
      EGL14.eglMakeCurrent(
        display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT,
      )
      if (surface != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, surface)
      if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context)
      if (display != EGL14.EGL_NO_DISPLAY) EGL14.eglTerminate(display)
    }
  }
}

private class LavaRenderer(
  @Volatile var speed: Float = 0.55f,
  private val precision: LavaPrecision,
) {
  @Volatile private var pendingPalette: FloatArray? = null
  private val currentPalette = FloatArray(8 * 3) { 0.05f }
  private val fromPalette = FloatArray(8 * 3) { 0.05f }
  private val toPalette = FloatArray(8 * 3) { 0.05f }
  private var hasPalette = false
  private var blending = false
  private var blendStartNanos = 0L
  @Volatile var frost: Boolean = false
  @Volatile var seed: Float = 0f
  @Volatile var temperature: Float = 0f
  @Volatile var detail: Float = 0f
  @Volatile var scrimR: Float = 0f
  @Volatile var scrimG: Float = 0f
  @Volatile var scrimB: Float = 0f
  @Volatile var scrimA0: Float = 0f
  @Volatile var scrimA1: Float = 0f
  @Volatile var scrimA2: Float = 0f
  @Volatile var scrimA3: Float = 0f
  @Volatile var scrimA4: Float = 0f
  @Volatile var scrimA5: Float = 0f
  @Volatile var targetFps: Int = 30
  @Volatile var glInfo: String = ""
  @Volatile private var pendingWidth = 0
  @Volatile private var pendingHeight = 0

  fun requestSize(width: Int, height: Int) {
    pendingWidth = width
    pendingHeight = height
  }
  val renderedFrames = AtomicLong()

  private var program = 0
  private var position = 0
  private var timeUniform = 0
  private var aspectUniform = 0
  private var colorsUniform = 0
  private var frostUniform = 0
  private var seedUniform = 0
  private var temperatureUniform = 0
  private var detailUniform = 0
  private var scrimColorUniform = 0
  private var scrimA0Uniform = 0
  private var scrimA1Uniform = 0
  private var scrimA2Uniform = 0
  private var scrimA3Uniform = 0
  private var scrimA4Uniform = 0
  private var scrimA5Uniform = 0
  private var aspect = 1f
  private val vertices: FloatBuffer =
    ByteBuffer.allocateDirect(8 * 4)
      .order(ByteOrder.nativeOrder())
      .asFloatBuffer()
      .apply {
        put(floatArrayOf(-1f, -1f, 1f, -1f, -1f, 1f, 1f, 1f))
        position(0)
      }

  fun setPalette(values: FloatArray) {
    // Recomposition calls this on every update. Ignore a palette that matches
    // the current target so a 900 ms crossfade is not restarted every frame.
    val pending = pendingPalette
    if (pending != null && pending.contentEquals(values)) return
    if (pending == null && hasPalette && !blending && currentPalette.contentEquals(values)) return
    pendingPalette = values.copyOf()
  }

  private fun advancePalette() {
    val target = pendingPalette
    if (target != null) {
      pendingPalette = null
      if (!hasPalette) {
        // First real palette: crossfade from the neutral fallback instead of
        // snapping in after artwork/palette load.
        currentPalette.copyInto(fromPalette)
        target.copyInto(toPalette)
        hasPalette = true
        blendStartNanos = System.nanoTime()
        blending = true
      } else {
        currentPalette.copyInto(fromPalette)
        target.copyInto(toPalette)
        blendStartNanos = System.nanoTime()
        blending = true
      }
    }
    if (blending) {
      val raw = ((System.nanoTime() - blendStartNanos) / 900_000_000f).coerceIn(0f, 1f)
      val eased = raw * raw * (3f - 2f * raw)
      for (i in currentPalette.indices) {
        currentPalette[i] = fromPalette[i] + (toPalette[i] - fromPalette[i]) * eased
      }
      if (raw >= 1f) blending = false
    }
  }

  fun create() {
    val extensions = GLES20.glGetString(GLES20.GL_EXTENSIONS).orEmpty()
    glInfo = "renderer=${GLES20.glGetString(GLES20.GL_RENDERER)}; " +
      "vendor=${GLES20.glGetString(GLES20.GL_VENDOR)}; " +
      "version=${GLES20.glGetString(GLES20.GL_VERSION)}; " +
      "disjointTimer=${extensions.contains("GL_EXT_disjoint_timer_query")}; " +
      "derivatives=${extensions.contains("GL_OES_standard_derivatives")}"
    if (BuildConfig.DEBUG) Log.i("EternalPerfAudit", "gl $glInfo")
    GLES20.glClearColor(0.03f, 0.03f, 0.04f, 1f)
    val fragment = lavaPrecisionPrefix(precision, BuildConfig.DEBUG) + FRAGMENT_SHADER
    program = buildProgram(VERTEX_SHADER, fragment)
    position = GLES20.glGetAttribLocation(program, "aPosition")
    timeUniform = GLES20.glGetUniformLocation(program, "uTime")
    aspectUniform = GLES20.glGetUniformLocation(program, "uAspect")
    colorsUniform = GLES20.glGetUniformLocation(program, "uColors")
    frostUniform = GLES20.glGetUniformLocation(program, "uFrost")
    seedUniform = GLES20.glGetUniformLocation(program, "uSeed")
    temperatureUniform = GLES20.glGetUniformLocation(program, "uTemperature")
    detailUniform = GLES20.glGetUniformLocation(program, "uDetail")
    scrimColorUniform = GLES20.glGetUniformLocation(program, "uScrimColor")
    scrimA0Uniform = GLES20.glGetUniformLocation(program, "uScrimA0")
    scrimA1Uniform = GLES20.glGetUniformLocation(program, "uScrimA1")
    scrimA2Uniform = GLES20.glGetUniformLocation(program, "uScrimA2")
    scrimA3Uniform = GLES20.glGetUniformLocation(program, "uScrimA3")
    scrimA4Uniform = GLES20.glGetUniformLocation(program, "uScrimA4")
    scrimA5Uniform = GLES20.glGetUniformLocation(program, "uScrimA5")
  }

  fun resize(width: Int, height: Int) {
    GLES20.glViewport(0, 0, width, height)
    aspect = if (height > 0) width.toFloat() / height.toFloat() else 1f
  }

  fun draw(elapsedSeconds: Float) {
    val seconds = elapsedSeconds.toDouble()
    val newWidth = pendingWidth
    val newHeight = pendingHeight
    if (newWidth > 0 && newHeight > 0) {
      pendingWidth = 0
      pendingHeight = 0
      resize(newWidth, newHeight)
    }
    advancePalette()
    GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
    GLES20.glUseProgram(program)
    GLES20.glUniform1f(timeUniform, (seconds * speed).toFloat())
    GLES20.glUniform1f(aspectUniform, aspect)
    GLES20.glUniform3fv(colorsUniform, 8, currentPalette, 0)
    GLES20.glUniform1f(frostUniform, if (frost) 1f else 0f)
    GLES20.glUniform1f(seedUniform, seed)
    GLES20.glUniform1f(temperatureUniform, temperature)
    GLES20.glUniform1f(detailUniform, detail)
    GLES20.glUniform3f(scrimColorUniform, scrimR, scrimG, scrimB)
    GLES20.glUniform1f(scrimA0Uniform, scrimA0)
    GLES20.glUniform1f(scrimA1Uniform, scrimA1)
    GLES20.glUniform1f(scrimA2Uniform, scrimA2)
    GLES20.glUniform1f(scrimA3Uniform, scrimA3)
    GLES20.glUniform1f(scrimA4Uniform, scrimA4)
    GLES20.glUniform1f(scrimA5Uniform, scrimA5)

    vertices.position(0)
    GLES20.glVertexAttribPointer(position, 2, GLES20.GL_FLOAT, false, 0, vertices)
    GLES20.glEnableVertexAttribArray(position)
    GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
    GLES20.glDisableVertexAttribArray(position)
    renderedFrames.incrementAndGet()
  }

  private fun buildProgram(vertexSource: String, fragmentSource: String): Int {
    val vertex = compile(GLES20.GL_VERTEX_SHADER, vertexSource)
    val fragment = compile(GLES20.GL_FRAGMENT_SHADER, fragmentSource)
    val result = GLES20.glCreateProgram()
    GLES20.glAttachShader(result, vertex)
    GLES20.glAttachShader(result, fragment)
    GLES20.glLinkProgram(result)
    val linked = IntArray(1)
    GLES20.glGetProgramiv(result, GLES20.GL_LINK_STATUS, linked, 0)
    check(linked[0] == GLES20.GL_TRUE) {
      "TV lava shader link failed: ${GLES20.glGetProgramInfoLog(result)}"
    }
    return result
  }

  private fun compile(type: Int, source: String): Int {
    val shader = GLES20.glCreateShader(type)
    GLES20.glShaderSource(shader, source)
    GLES20.glCompileShader(shader)
    val compiled = IntArray(1)
    GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, compiled, 0)
    check(compiled[0] == GLES20.GL_TRUE) {
      "TV lava shader compile failed: ${GLES20.glGetShaderInfoLog(shader)}"
    }
    return shader
  }

  companion object {
    private const val VERTEX_SHADER = """
      attribute vec2 aPosition;
      varying vec2 vUv;
      void main() {
        vUv = aPosition * 0.5 + 0.5;
        gl_Position = vec4(aPosition, 0.0, 1.0);
      }
    """

    private const val FRAGMENT_SHADER = """
      #ifdef LAVA_MIXED_PRECISION
      precision mediump float;
      #else
      #ifdef GL_FRAGMENT_PRECISION_HIGH
      precision highp float;
      #else
      precision mediump float;
      #endif
      #endif
      #ifdef GL_FRAGMENT_PRECISION_HIGH
      #define NOISE_PRECISION highp
      #else
      #define NOISE_PRECISION mediump
      #endif
      #if defined(LAVA_MIXED_PRECISION) && defined(GL_FRAGMENT_PRECISION_HIGH)
      varying highp vec2 vUv;
      #else
      varying vec2 vUv;
      #endif
      uniform NOISE_PRECISION float uTime;
      uniform float uAspect;
      uniform float uFrost;
      uniform NOISE_PRECISION float uSeed;
      uniform float uTemperature;
      uniform float uDetail;
      uniform vec3 uColors[8];
      uniform vec3 uScrimColor;
      uniform float uScrimA0;
      uniform float uScrimA1;
      uniform float uScrimA2;
      uniform float uScrimA3;
      uniform float uScrimA4;
      uniform float uScrimA5;

      vec2 drift(vec2 base, vec2 amp, vec2 frequency, float phase) {
        return base + 1.75 * amp * vec2(
          sin(uTime * frequency.x + phase),
          cos(uTime * frequency.y + phase * 1.37)
        );
      }

      void accumulate(vec2 p, vec2 center, vec2 metric, vec3 color,
                      inout vec3 sum, inout float total,
                      inout float peak, inout float second) {
        vec2 delta = (p - center) * metric;
        float weight = exp2(-10.8 * dot(delta, delta));
        sum += weight * color;
        total += weight;
        if (weight > peak) {
          second = peak;
          peak = weight;
        } else if (weight > second) {
          second = weight;
        }
      }

      NOISE_PRECISION float hash21(NOISE_PRECISION vec2 p) {
        p = fract(p * vec2(123.34, 456.21));
        p += dot(p, p + 45.32);
        return fract(p.x * p.y);
      }

      NOISE_PRECISION vec2 rot36(NOISE_PRECISION vec2 p) {
        // Fixed rotation breaks axis-aligned value-noise grid artifacts.
        return vec2(p.x * 0.8090170 - p.y * 0.5877853, p.x * 0.5877853 + p.y * 0.8090170);
      }

      NOISE_PRECISION float vnoise(NOISE_PRECISION vec2 p) {
        NOISE_PRECISION vec2 i = floor(p);
        NOISE_PRECISION vec2 f = fract(p);
        NOISE_PRECISION vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
        NOISE_PRECISION float a = hash21(i);
        NOISE_PRECISION float b = hash21(i + vec2(1.0, 0.0));
        NOISE_PRECISION float c = hash21(i + vec2(0.0, 1.0));
        NOISE_PRECISION float d = hash21(i + vec2(1.0, 1.0));
        return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
      }

      NOISE_PRECISION float fbm(NOISE_PRECISION vec2 p) {
        NOISE_PRECISION float sum = 0.0;
        NOISE_PRECISION float amplitude = 0.5;
        for (int i = 0; i < 2; i++) {
          sum += amplitude * vnoise(p);
          amplitude *= 0.5;
          p *= 2.0;
        }
        return sum / 0.75;
      }

      float luma(vec3 c) {
        return dot(c, vec3(0.2126, 0.7152, 0.0722));
      }

      vec3 applyTemperature(vec3 color, float temperature) {
        // Negative is cold, positive is warm. A white-balance scale plus a
        // slight desaturation is enough; it is applied to the background only.
        vec3 cold = vec3(color.r * 0.82, color.g * 0.96, color.b * 1.18);
        vec3 warm = vec3(color.r * 1.18, color.g * 1.02, color.b * 0.82);
        vec3 graded = temperature < 0.0
          ? mix(color, cold, -temperature)
          : mix(color, warm, temperature);
        float grey = luma(graded);
        graded = mix(vec3(grey), graded, 1.0 - 0.18 * abs(temperature));
        return clamp(graded, 0.0, 1.0);
      }

      void main() {
        vec2 uv = vUv;
        float t = uTime;
        vec2 flow = vec2(
          sin(uv.y * 6.2 + t * 0.68) + 0.5 * cos(uv.x * 7.1 - t * 0.43),
          cos(uv.x * 5.4 - t * 0.57) + 0.5 * sin(uv.y * 8.0 + t * 0.39)
        );
        vec2 p = uv + 0.12 * flow;
        float a = sqrt(clamp(uAspect, 0.3, 3.5));
        vec2 metric = vec2(a, 1.0 / a);

        vec3 sum = vec3(0.0);
        float total = 0.0;
        float peak = 0.0;
        float second = 0.0;
        accumulate(p, drift(vec2(0.15, 0.16), vec2(0.34, 0.30), vec2(0.47, 0.35), 0.1), metric, uColors[0], sum, total, peak, second);
        accumulate(p, drift(vec2(0.22, 0.78), vec2(0.32, 0.28), vec2(0.39, 0.52), 1.2), metric, uColors[1], sum, total, peak, second);
        accumulate(p, drift(vec2(0.82, 0.72), vec2(0.30, 0.32), vec2(0.31, 0.44), 2.4), metric, uColors[2], sum, total, peak, second);
        accumulate(p, drift(vec2(0.57, 0.40), vec2(0.36, 0.32), vec2(0.55, 0.37), 3.7), metric, uColors[3], sum, total, peak, second);
        accumulate(p, drift(vec2(0.90, 0.13), vec2(0.30, 0.33), vec2(0.36, 0.48), 5.0), metric, uColors[4], sum, total, peak, second);
        accumulate(p, drift(vec2(0.36, 0.56), vec2(0.30, 0.32), vec2(0.44, 0.29), 4.1), metric, uColors[5], sum, total, peak, second);
        accumulate(p, drift(vec2(0.72, 0.24), vec2(0.32, 0.28), vec2(0.51, 0.33), 5.6), metric, uColors[6], sum, total, peak, second);
        accumulate(p, drift(vec2(0.45, 0.86), vec2(0.30, 0.30), vec2(0.34, 0.46), 6.2), metric, uColors[7], sum, total, peak, second);
        vec3 color = applyTemperature(sum / max(total, 0.000001), uTemperature);

        if (uDetail > 0.001) {
          // Smooth detail modulation: no hash grid, so no axis/cell artifacts.
          // Two low-amplitude waves ride the existing flow and stay subtle.
          float luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
          float presence = 0.55 + 0.45 * smoothstep(0.18, 0.72, luma);
          float waveA = sin(vUv.x * 9.0 * a + t * 0.16 + flow.y * 1.4)
            * cos(vUv.y * 8.0 - t * 0.11 + flow.x * 1.2);
          float waveB = sin((vUv.x + vUv.y) * 14.0 + t * 0.09)
            * cos((vUv.x - vUv.y) * 12.0 * a - t * 0.07);
          float amount = (waveA * 0.045 + waveB * 0.02) * presence * uDetail;
          color = clamp((color - 0.5) * 1.05 + 0.5, 0.0, 1.0) * (1.0 + amount);
          color = clamp(color, 0.0, 1.0);
        }

        if (uFrost > 0.5) {
          // A join is where the runner-up centre is nearly as strong as the
          // strongest. Using the top share alone made ice cover the whole
          // field and read as vertical curtains.
          float runnerUp = second / max(peak, 0.000001);
          float join = smoothstep(0.55, 0.95, runnerUp);
          vec2 seedOffset = vec2(uSeed * 0.017, uSeed * 0.031);
          float n = fbm(vec2(uv.x * 20.0 * a + t * 0.31, uv.y * 20.0 + t * 0.23) + seedOffset);
          float n2 = vnoise(vec2(uv.x * 11.0 * a - t * 0.17, uv.y * 11.0 + t * 0.19) + seedOffset * 1.7);
          float shardBase = 1.0 - abs(sin(uv.x * 26.0 * a + n * 6.0));
          float shard2 = shardBase * shardBase;
          float shard = shard2 * shard2 * shard2;
          float pulse = 0.72 + 0.28 * sin(t * 0.7 + n2 * 3.0);
          float toothRaw = abs(fract(uv.x * 46.0 * a + n * 11.0 + uv.y * 9.0 / a) * 2.0 - 1.0);
          float tooth = toothRaw * toothRaw;
          float drip = join * (0.35 + 0.65 * tooth);
          float down = 0.55 + 0.45 * smoothstep(0.15, 1.0, uv.y);
          float ice = clamp(
            (drip * (0.45 + 0.55 * n) + shard * join * 0.45 + n2 * 0.05) * pulse * down,
            0.0, 0.85
          );
          vec3 iceTint = mix(vec3(0.78, 0.86, 0.90), uColors[3], 0.18);
          color = mix(color, iceTint, ice);

          // Crystal glints ride on the ice already computed above. One hash
          // per pixel supplies the sparse grain; the twinkle reuses that hash
          // as its phase, so the glitter costs one sine and one power, not a
          // second sparkle layer or a texture fetch.
          vec2 grain = uv * vec2(150.0 * a, 96.0) + seedOffset * 3.0;
          float cell = hash21(floor(grain));
          float twinkle = 0.5 + 0.5 * sin(t * 2.8 + cell * 6.2831);
          float tw2 = twinkle * twinkle;
          float tw4 = tw2 * tw2;
          float tw8 = tw4 * tw4;
          float sparkle = smoothstep(0.988, 0.999, cell) * tw8 * (0.25 + 0.75 * ice);
          color += vec3(0.92, 0.97, 1.0) * sparkle * 1.1;
        }

        // Optional player scrim applied at render resolution before the texture
        // is upscaled, so the full player does not stack full-screen Compose
        // gradient and black alpha layers over every lava frame.
        if (uScrimA5 > 0.0001) {
          float topWash = 0.025 * clamp(2.0 * uv.y - 1.0, 0.0, 1.0);
          color = mix(color, vec3(1.0), topWash);
          float x = uv.x;
          float alpha = uScrimA0;
          if (x >= 0.38 && x < 0.47) {
            alpha = mix(uScrimA1, uScrimA2, (x - 0.38) / 0.09);
          } else if (x >= 0.47 && x < 0.56) {
            alpha = mix(uScrimA2, uScrimA3, (x - 0.47) / 0.09);
          } else if (x >= 0.56 && x < 0.70) {
            alpha = mix(uScrimA3, uScrimA4, (x - 0.56) / 0.14);
          } else if (x >= 0.70) {
            alpha = mix(uScrimA4, uScrimA5, (x - 0.70) / 0.30);
          }
          color = mix(color, uScrimColor, alpha) * 0.82;
        }
        gl_FragColor = vec4(clamp(color, 0.0, 1.0), 1.0);
      }
    """
  }
}
