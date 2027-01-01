package com.leaktechnologies.eternal.ui.main

import android.app.ActivityManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas as AndroidCanvas
import android.graphics.Color as AndroidColor
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import android.provider.Settings
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntSize
import com.leaktechnologies.eternal.tv.TvLavaBackground
import com.leaktechnologies.eternal.tv.subduedLavaTone
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// The field is intentionally slow. Updating it at roughly 30 fps halves the
// UI-thread cost of the mesh while leaving the visible drift unchanged; the
// surrounding player animation still runs at the display refresh rate.
private const val PlayerBackgroundMinFrameNanos = 32_000_000L
private const val LavaMeshSize = 48
// Ice needs slightly finer detail than the lava blend, but stays far below a
// full-resolution bitmap. The field is still evaluated on the UI thread.
private const val FrostMeshSize = 96
private const val ScrimHeight = 256

/**
 * A conservative palette-derived darkening envelope shared by the player
 * surfaces. It is based on the brightest artwork tones so the treatment does
 * not flicker as individual centres move.
 */
/** The shared static artwork palette field used by phone and TV detail pages. */
internal fun Modifier.paletteArtworkField(
  vibrant: Color,
  muted: Color,
  accent: Color,
  background: Color,
): Modifier = drawBehind {
  drawRect(background)
  drawRect(
    androidx.compose.ui.graphics.Brush.linearGradient(
      0.00f to vibrant.copy(alpha = 0.20f),
      0.45f to Color.Transparent,
      1.00f to muted.copy(alpha = 0.18f),
    ),
  )
  drawRect(
    androidx.compose.ui.graphics.Brush.radialGradient(
      0.00f to vibrant.copy(alpha = 0.46f),
      0.55f to vibrant.copy(alpha = 0.12f),
      1.00f to Color.Transparent,
      center = androidx.compose.ui.geometry.Offset(size.width * 0.18f, size.height * 0.10f),
      radius = size.maxDimension * 0.90f,
    ),
  )
  drawRect(
    androidx.compose.ui.graphics.Brush.radialGradient(
      0.00f to muted.copy(alpha = 0.38f),
      0.55f to muted.copy(alpha = 0.10f),
      1.00f to Color.Transparent,
      center = androidx.compose.ui.geometry.Offset(size.width * 0.88f, size.height * 0.84f),
      radius = size.maxDimension * 0.80f,
    ),
  )
  drawRect(
    androidx.compose.ui.graphics.Brush.radialGradient(
      0.00f to accent.copy(alpha = 0.10f),
      0.60f to accent.copy(alpha = 0.04f),
      1.00f to Color.Transparent,
      center = androidx.compose.ui.geometry.Offset(size.width * 0.58f, size.height * 0.48f),
      radius = size.maxDimension * 0.62f,
    ),
  )
}

internal fun paletteContrastAlpha(palette: ArtworkPalette?): Float {
  val tones = palette?.colors.orEmpty() +
    listOfNotNull(palette?.vibrant, palette?.muted, palette?.light)
  if (tones.isEmpty()) return 0.12f
  val average = tones.map { it.luminance() }.average().toFloat()
  val peak = tones.maxOf { it.luminance() }
  val luminance = average * 0.55f + peak * 0.45f
  return 0.16f + ((luminance - 0.16f) / 0.74f).coerceIn(0f, 1f) * 0.34f
}

/**
 * Select the same eight-tone field the phone and TV lava shaders render.
 * Keeping this shared between the renderer and the scrim solver prevents the
 * contrast alpha from being computed against tones that were filtered out.
 */
internal fun phoneLavaField(
  colors: List<Color>,
  neutral: Color?,
  vibrant: Color,
  muted: Color,
  accent: Color,
): List<Color> {
  val distinct = colors.distinct()
  val chromatic = distinct.filter {
    it.fieldChroma() >= 0.08f && it.luminance() >= 0.04f
  }
  // Once there are enough real hues, a neutral cover field gets at most one
  // centre. Keep the sleeve's most populous neutral rather than banning
  // black/white: a black cover can still contribute its own dark tone, just
  // not dominate a blue/yellow field. Monochrome covers keep the full range.
  val field = if (chromatic.size >= 3) {
    val accentNeutral = neutral?.takeIf {
      it.fieldChroma() < 0.08f || it.luminance() < 0.04f
    }
    chromatic.take(if (accentNeutral == null) 8 else 7) + listOfNotNull(accentNeutral)
  } else {
    distinct
  }
  return field.take(8).ifEmpty { listOf(vibrant, muted, accent) }
}

/**
 * The scrim strength needed for the actual lava field behind player text.
 * Mirrors the TV shader's subdued palette before solving for the smallest
 * surface-coloured overlay that keeps every rendered field tone readable at AA.
 */
internal fun playerLavaScrimAlpha(
  tones: List<Color>,
  surface: Color,
  ink: Color,
  minimum: Float = 4.6f,
): Float {
  val field = tones.take(8).ifEmpty { listOf(surface) }
    .map { subduedLavaTone(it.blend(surface, 0f), surface) }
  fun worstContrast(alpha: Float): Float =
    field.minOf { contrastRatio(ink, it.blend(surface, alpha)) }
  if (worstContrast(0f) >= minimum) return 0f
  if (worstContrast(1f) < minimum) return 1f
  var low = 0f
  var high = 1f
  repeat(20) {
    val mid = (low + high) / 2f
    if (worstContrast(mid) >= minimum) high = mid else low = mid
  }
  return high
}

/** Solve the scrim from the exact field [phoneLavaField] will render. */
internal fun phoneLavaScrimAlpha(
  colors: List<Color>,
  neutral: Color?,
  vibrant: Color,
  muted: Color,
  accent: Color,
  surface: Color,
  ink: Color,
  minimum: Float = 4.6f,
): Float = playerLavaScrimAlpha(
  phoneLavaField(colors, neutral, vibrant, muted, accent),
  surface,
  ink,
  minimum,
)

private data class LavaCentre(
  val baseX: Float,
  val baseY: Float,
  val amplitudeX: Float,
  val amplitudeY: Float,
  val frequencyX: Float,
  val frequencyY: Float,
  val phase: Float,
)

// These are the same centres and drift paths as the TV shader. The mobile
// renderer evaluates the field on a higher-resolution bitmap instead of using a
// GL surface, so it remains a normal Compose drawing layer that can move and
// clip with the draggable player.
private val LavaCentres = listOf(
  LavaCentre(0.15f, 0.16f, 0.34f, 0.30f, 0.47f, 0.35f, 0.1f),
  LavaCentre(0.22f, 0.78f, 0.32f, 0.28f, 0.39f, 0.52f, 1.2f),
  LavaCentre(0.82f, 0.72f, 0.30f, 0.32f, 0.31f, 0.44f, 2.4f),
  LavaCentre(0.57f, 0.40f, 0.36f, 0.32f, 0.55f, 0.37f, 3.7f),
  LavaCentre(0.90f, 0.13f, 0.30f, 0.33f, 0.36f, 0.48f, 5.0f),
  LavaCentre(0.36f, 0.56f, 0.30f, 0.32f, 0.44f, 0.29f, 4.1f),
  LavaCentre(0.72f, 0.24f, 0.32f, 0.28f, 0.51f, 0.33f, 5.6f),
  LavaCentre(0.45f, 0.86f, 0.30f, 0.30f, 0.34f, 0.46f, 6.2f),
)

@Composable
internal fun rememberAnimationsEnabled(): Boolean {
  val context = LocalContext.current
  return remember(context) {
    runCatching {
      Settings.Global.getFloat(
        context.contentResolver,
        Settings.Global.ANIMATOR_DURATION_SCALE,
        1f,
      ) > 0f
    }.getOrDefault(true)
  }
}

/**
 * A slow, artwork-coloured lava field. The eight centres follow the same wide,
 * independent drift paths as the TV shader; their normalized Gaussian weights
 * are evaluated into a small bitmap and scaled up with filtering. This keeps
 * the mobile background visibly alive without a GL surface, so it still moves
 * and clips with the draggable player. The phase stops advancing when playback
 * pauses, and the system animation scale can freeze it.
 */
@Composable
internal fun AnimatedPlayerBackground(
  vibrant: Color,
  muted: Color,
  washVibrant: Color,
  washMuted: Color,
  accent: Color,
  background: Color,
  active: Boolean,
  colors: List<Color> = emptyList(),
  neutral: Color? = null,
  frostSeed: Long = 0L,
) {
  val phase = remember { mutableFloatStateOf(0f) }
  val phaseValue = phase.floatValue
  val animationsEnabled = rememberAnimationsEnabled()
  val meshPalette = remember(colors, neutral, washVibrant, washMuted, accent) {
    phoneLavaField(colors, neutral, washVibrant, washMuted, accent)
  }
  // Frost is the lava field plus a freezing pass. It shares the same centres,
  // flow, palette blend and animation clock instead of baking a second image,
  // so it appears on the first frame and cannot band the palette.
  val frostEnabled = LocalWinterFrost.current
  val meshSize = if (frostEnabled) FrostMeshSize else LavaMeshSize
  val meshBitmap = remember(meshSize) {
    Bitmap.createBitmap(meshSize, meshSize, Bitmap.Config.ARGB_8888)
  }
  val meshImage = remember(meshBitmap) { meshBitmap.asImageBitmap() }
  val meshPixels = remember(meshSize) { IntArray(meshSize * meshSize) }
  val scrim = remember(background) { scrimGradient(background) }
  LaunchedEffect(active, animationsEnabled) {
    if (!active || !animationsEnabled) return@LaunchedEffect
    // Field-time is continuous. Wrapping it at an arbitrary period makes the
    // centres jump to unrelated positions because their drift frequencies do
    // not share that period; the result is a visible colour snap.
    val startPhase = phase.floatValue
    val start = withFrameNanos { it }
    var lastUpdate = start
    while (true) {
      val now = withFrameNanos { it }
      if (now - lastUpdate < PlayerBackgroundMinFrameNanos) continue
      lastUpdate = now
      phase.floatValue = startPhase + (now - start) / 1_000_000_000f
    }
  }
  Box(
    Modifier.fillMaxSize().drawBehind {
      val time = phaseValue * 0.55f
      val aspect = if (size.height > 0f) size.width / size.height else 1f
      val metric = sqrt(aspect.coerceIn(0.3f, 3.5f))
      val metricX = metric
      val metricY = 1f / metric
      val palette = meshPalette
      val paletteCount = palette.size.coerceAtLeast(1)
      val ice = if (frostEnabled) frostIceColor(palette) else null
      val iceR = ice?.red ?: 0f
      val iceG = ice?.green ?: 0f
      val iceB = ice?.blue ?: 0f
      val paletteR = FloatArray(paletteCount)
      val paletteG = FloatArray(paletteCount)
      val paletteB = FloatArray(paletteCount)
      for (index in 0 until paletteCount) {
        val color = palette[index]
        paletteR[index] = color.red
        paletteG[index] = color.green
        paletteB[index] = color.blue
      }

      // Centre drift and the separable flow terms only depend on time. Compute
      // them once per frame instead of repeating the trigonometry inside every
      // mesh pixel; the rendered field is identical.
      val centreCount = LavaCentres.size
      val centreX = FloatArray(centreCount)
      val centreY = FloatArray(centreCount)
      for (index in 0 until centreCount) {
        val centre = LavaCentres[index]
        centreX[index] = centre.baseX + 1.75f * centre.amplitudeX *
          sin(time * centre.frequencyX + centre.phase)
        centreY[index] = centre.baseY + 1.75f * centre.amplitudeY *
          cos(time * centre.frequencyY + centre.phase * 1.37f)
      }
      val rowFlowX = FloatArray(meshSize)
      val rowFlowY = FloatArray(meshSize)
      val columnFlowX = FloatArray(meshSize)
      val columnFlowY = FloatArray(meshSize)
      for (index in 0 until meshSize) {
        val unit = (index + 0.5f) / meshSize
        rowFlowX[index] = sin(unit * 6.2f + time * 0.68f)
        rowFlowY[index] = 0.5f * sin(unit * 8.0f + time * 0.39f)
        columnFlowX[index] = 0.5f * cos(unit * 7.1f - time * 0.43f)
        columnFlowY[index] = cos(unit * 5.4f - time * 0.57f)
      }

      for (y in 0 until meshSize) {
        val v = (y + 0.5f) / meshSize
        val rowX = rowFlowX[y]
        val rowY = rowFlowY[y]
        for (x in 0 until meshSize) {
          val u = (x + 0.5f) / meshSize
          val flowX = rowX + columnFlowX[x]
          val flowY = columnFlowY[x] + rowY
          val px = u + 0.12f * flowX
          val py = v + 0.12f * flowY
          var sumR = 0f
          var sumG = 0f
          var sumB = 0f
          var total = 0f
          var maxWeight = 0f
          for (index in 0 until centreCount) {
            val dx = (px - centreX[index]) * metricX
            val dy = (py - centreY[index]) * metricY
            val weight = exp(-7.5f * (dx * dx + dy * dy))
            val colorIndex = index % paletteCount
            sumR += weight * paletteR[colorIndex]
            sumG += weight * paletteG[colorIndex]
            sumB += weight * paletteB[colorIndex]
            total += weight
            if (weight > maxWeight) maxWeight = weight
          }
          val inverse = if (total > 0.000001f) 1f / total else 0f
          var r = (sumR * inverse).coerceIn(0f, 1f)
          var g = (sumG * inverse).coerceIn(0f, 1f)
          var b = (sumB * inverse).coerceIn(0f, 1f)
          if (frostEnabled) {
            val share = if (total > 0.000001f) maxWeight * inverse else 1f
            val cover = frostIceAmount(
              u = u,
              v = v,
              maxShare = share,
              metricX = metricX,
              metricY = metricY,
              time = time,
              seed = frostSeed,
            )
            if (cover > 0f) {
              r += (iceR - r) * cover
              g += (iceG - g) * cover
              b += (iceB - b) * cover
            }
          }
          meshPixels[y * meshSize + x] =
            (0xFF shl 24) or
              ((r * 255f).roundToInt() shl 16) or
              ((g * 255f).roundToInt() shl 8) or
              (b * 255f).roundToInt()
        }
      }
      meshBitmap.setPixels(meshPixels, 0, meshSize, 0, 0, meshSize, meshSize)
      drawImage(
        image = meshImage,
        dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
        filterQuality = FilterQuality.High,
      )
      // Keep the lower text/transport area readable without replacing the field.
      drawImage(
        image = scrim,
        dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
        filterQuality = FilterQuality.Low,
      )
    },
  )
}

private fun Color.fieldChroma(): Float =
  maxOf(red, green, blue) - minOf(red, green, blue)

private fun scrimGradient(background: Color): ImageBitmap {
  val bitmap = Bitmap.createBitmap(1, ScrimHeight, Bitmap.Config.ARGB_8888)
  val canvas = AndroidCanvas(bitmap)
  val paint = Paint().apply {
    shader = LinearGradient(
      0f,
      0f,
      0f,
      ScrimHeight.toFloat(),
      intArrayOf(
        Color.Transparent.toArgb(),
        background.copy(alpha = 0.24f).toArgb(),
        background.copy(alpha = 0.62f).toArgb(),
      ),
      floatArrayOf(0f, 0.58f, 1f),
      Shader.TileMode.CLAMP,
    )
  }
  canvas.drawRect(0f, 0f, 1f, ScrimHeight.toFloat(), paint)
  return bitmap.asImageBitmap()
}


/** Device tier for the GL lava. Low-RAM phones keep the lighter field. */
internal data class PhoneLavaTier(val width: Int, val height: Int, val fps: Int)

@Composable
internal fun rememberPhoneLavaTier(): PhoneLavaTier {
  val context = LocalContext.current
  val lowRam = remember(context) {
    (context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager)
      ?.isLowRamDevice == true
  }
  return remember(lowRam) {
    if (lowRam) PhoneLavaTier(640, 360, 30) else PhoneLavaTier(960, 540, 60)
  }
}

/**
 * The updated GL lava on phone surfaces. It shares the TV material and the
 * process clock; palette changes crossfade in the renderer instead of rebuilding
 * the view. Low-RAM phones use 640x360/30, others 960x540/60.
 */
/**
 * Match the lava buffer to the actual phone surface instead of stretching a
 * 16:9 landscape buffer onto a portrait screen. The long edge keeps the tier's
 * pixel budget; the short edge follows the view aspect so the shader's aspect
 * metric and detail field are evaluated for the shape being drawn.
 */
internal fun phoneLavaRenderSize(viewWidth: Int, viewHeight: Int, budget: Int): Pair<Int, Int> {
  val width = viewWidth.coerceAtLeast(1)
  val height = viewHeight.coerceAtLeast(1)
  val longEdge = budget.coerceAtLeast(16)
  val scale = longEdge.toFloat() / maxOf(width, height).toFloat()
  val renderWidth = (width * scale).roundToInt().coerceIn(16, longEdge)
  val renderHeight = (height * scale).roundToInt().coerceIn(16, longEdge)
  return renderWidth to renderHeight
}

@Composable
internal fun PhoneLavaBackground(
  vibrant: Color,
  muted: Color,
  accent: Color,
  background: Color,
  active: Boolean,
  colors: List<Color> = emptyList(),
  neutral: Color? = null,
  renderWidth: Int,
  renderHeight: Int,
  targetFps: Int,
  detail: Float = 1f,
) {
  val field = remember(colors, neutral, vibrant, muted, accent) {
    phoneLavaField(colors, neutral, vibrant, muted, accent)
  }
  val budget = maxOf(renderWidth, renderHeight)
  BoxWithConstraints(Modifier.fillMaxSize()) {
    val (surfaceWidth, surfaceHeight) = phoneLavaRenderSize(
      constraints.maxWidth,
      constraints.maxHeight,
      budget,
    )
    TvLavaBackground(
      colors = field,
      background = background,
      active = active,
      modifier = Modifier.fillMaxSize(),
      renderWidth = surfaceWidth,
      renderHeight = surfaceHeight,
      detail = detail,
      targetFps = targetFps,
    )
  }
}
