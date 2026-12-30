package com.leaktechnologies.eternal.ui.main

import android.graphics.Bitmap
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/** Whether player surfaces should use the generated Winter Frost field. */
internal val LocalWinterFrost = compositionLocalOf { false }

/** The logical render size every frost surface is capped to. */
private const val FrostMaxEdge = 480

/** The immediate, cheap preview generated synchronously so frost is never absent. */
private const val FrostPreviewEdge = 176

private data class FrostCrystal(
  val baseX: Float,
  val baseY: Float,
  val dirX: Float,
  val dirY: Float,
  val length: Float,
  val weight: Float,
)

/**
 * The procedural Winter Frost field used by the player surfaces.
 *
 * This is the CPU fallback that runs on every device. It renders to a bitmap
 * capped at [FrostMaxEdge] on the long edge, so the per-pixel cost is bounded
 * and the result is upscaled by the GPU. Motion is a slow drift of that static
 * bitmap rather than a re-render per frame; regenerating a noise field every
 * frame is what made the old dynamic lava expensive.
 *
 * The look follows the reference frost shader rather than palette blobs: the
 * palette supplies only a dark base and an icy tint, while fBm haze, needle
 * crystals and edge accumulation produce the frozen-window structure.
 */
internal fun renderFrostImage(
  colors: List<Color>,
  width: Int,
  height: Int,
  seed: Long,
): ImageBitmap {
  val safeWidth = width.coerceIn(8, 2048)
  val safeHeight = height.coerceIn(8, 2048)
  val palette = colors
    .filter { it.alpha > 0.05f }
    .take(8)
    .ifEmpty { listOf(Color(0xFF35505A), Color(0xFF8EA9AE), Color(0xFFD9E8E8)) }
  val light = palette.maxByOrNull(::luminance) ?: palette.first()
  val dark = palette.minByOrNull(::luminance) ?: palette.last()
  // The sleeve colour must stay recognisable but frost reads as ice: pull the
  // tint most of the way to white and pull the base down to a deep shadow.
  val iceR = light.red * 0.34f + 0.66f
  val iceG = light.green * 0.34f + 0.66f
  val iceB = light.blue * 0.36f + 0.64f
  val deepR = dark.red * 0.42f + 0.015f
  val deepG = dark.green * 0.42f + 0.02f
  val deepB = dark.blue * 0.45f + 0.035f
  val aspect = (safeWidth.toFloat() / safeHeight.toFloat()).coerceIn(0.25f, 4f)
  val metricX = sqrt(aspect)
  val metricY = 1f / metricX

  val crystals = ArrayList<FrostCrystal>(14)
  for (index in 0 until 14) {
    val top = index % 2 == 0
    val baseX = 0.04f + rand01(seed, index * 13L + 1) * 0.92f
    val baseY = if (top) 0.02f else 0.98f
    val angle = if (top) {
      1.2f + rand01(seed, index * 13L + 2) * 0.8f
    } else {
      -1.2f - rand01(seed, index * 13L + 3) * 0.8f
    }
    crystals += FrostCrystal(
      baseX = baseX,
      baseY = baseY,
      dirX = cos(angle),
      dirY = sin(angle),
      length = 0.25f + rand01(seed, index * 13L + 4) * 0.45f,
      weight = 0.5f + rand01(seed, index * 13L + 5) * 0.5f,
    )
  }

  val pixels = IntArray(safeWidth * safeHeight)
  for (y in 0 until safeHeight) {
    val v = (y + 0.5f) / safeHeight
    for (x in 0 until safeWidth) {
      val u = (x + 0.5f) / safeWidth
      // Frost creeps inward from the window edges. The centre stays quieter so
      // foreground text keeps contrast over the field.
      val edgeDistance = min(min(u, 1f - u) / metricX, min(v, 1f - v) * metricY)
      val coverage = 1f - smoothStep(min(edgeDistance / 0.55f, 1f))

      val haze = fbm(u * 7f * metricX, v * 7f, seed, 4)
      val grain = fbm(u * 26f * metricX, v * 26f, seed xor 0x51EDL, 2)

      var vein = 0f
      for (crystal in crystals) {
        val px = u - crystal.baseX
        val py = v - crystal.baseY
        val along = (px * crystal.dirX + py * crystal.dirY).coerceIn(0f, crystal.length)
        val perp = ((px - crystal.dirX * along) * metricX).let { it * it } +
          ((py - crystal.dirY * along) * metricY).let { it * it }
        val lineWidth = 0.004f * (1f - along / crystal.length) + 0.0015f
        val line = (1f - sqrt(perp) / lineWidth).coerceIn(0f, 1f)
        vein = max(vein, line * crystal.weight)
      }

      // Radial needles: thin shards fanning out from the centre.
      val angle = atan2(v - 0.5f, (u - 0.5f) * metricX)
      val needle = (1f - abs(sin(angle * 11f + haze * 7f))).pow(10f)

      val frost = (
        coverage * 0.55f +
          haze * 0.35f +
          vein * 0.9f +
          needle * 0.5f * coverage +
          grain * 0.18f
        ).coerceIn(0f, 1f)

      val baseMix = (0.25f + 0.75f * min(1f, haze * 0.6f + coverage * 0.7f)).coerceIn(0f, 1f)
      val baseR = deepR + (iceR - deepR) * baseMix
      val baseG = deepG + (iceG - deepG) * baseMix
      val baseB = deepB + (iceB - deepB) * baseMix
      val r = baseR + (1f - baseR) * frost * 0.85f
      val g = baseG + (1f - baseG) * frost * 0.85f
      val b = baseB + (1f - baseB) * frost * 0.88f
      pixels[y * safeWidth + x] = Color(
        r.coerceIn(0f, 1f),
        g.coerceIn(0f, 1f),
        b.coerceIn(0f, 1f),
        1f,
      ).toArgb()
    }
  }
  val bitmap = Bitmap.createBitmap(safeWidth, safeHeight, Bitmap.Config.ARGB_8888)
  bitmap.setPixels(pixels, 0, safeWidth, 0, 0, safeWidth, safeHeight)
  return bitmap.asImageBitmap()
}

private fun cappedSize(width: Int, height: Int, maxEdge: Int): Pair<Int, Int> {
  val w = width.coerceAtLeast(1)
  val h = height.coerceAtLeast(1)
  val scale = (maxEdge.toFloat() / max(w, h)).coerceAtMost(1f)
  return (w * scale).roundToInt().coerceAtLeast(8) to
    (h * scale).roundToInt().coerceAtLeast(8)
}

/**
 * Draws the frost field filling [modifier]. The bitmap is generated once per
 * palette/seed at a bounded resolution; only a slow drift is animated, so the
 * surface costs no per-frame pixel work.
 */
@Composable
internal fun FrostSurface(
  colors: List<Color>,
  seed: Long,
  modifier: Modifier = Modifier,
  renderWidth: Int = FrostMaxEdge,
  renderHeight: Int = (FrostMaxEdge * 9 / 16),
  drift: Boolean = true,
) {
  val palette = colors.toList()
  val hasMotion = drift && rememberAnimationsEnabled()

  // A cheap synchronous preview guarantees the field is present on the first
  // frame instead of appearing after the full render finishes.
  val preview = remember(palette, seed) {
    val (pw, ph) = cappedSize(renderWidth, renderHeight, FrostPreviewEdge)
    renderFrostImage(palette, pw, ph, seed)
  }
  val image by produceState(preview, palette, seed, renderWidth, renderHeight) {
    val (w, h) = cappedSize(renderWidth, renderHeight, FrostMaxEdge)
    value = withContext(Dispatchers.Default) {
      renderFrostImage(palette, w, h, seed)
    }
  }

  val transition = if (hasMotion) {
    rememberInfiniteTransition(label = "frostDrift").animateFloat(
      initialValue = 0f,
      targetValue = 1f,
      animationSpec = infiniteRepeatable(
        animation = tween(42000, easing = LinearEasing),
        repeatMode = RepeatMode.Reverse,
      ),
      label = "frostDriftPhase",
    )
  } else {
    null
  }
  val phase = transition?.value ?: 0f

  Canvas(modifier) {
    if (size.width <= 0f || size.height <= 0f) return@Canvas
    val bitmap = image
    val cover = max(size.width / bitmap.width, size.height / bitmap.height)
    val zoom = 1.04f + 0.05f * phase
    val drawWidth = bitmap.width * cover * zoom
    val drawHeight = bitmap.height * cover * zoom
    val travel = 5.dp.toPx()
    val dx = (size.width - drawWidth) / 2f + sin(phase * 2f * Math.PI.toFloat()) * travel
    val dy = (size.height - drawHeight) / 2f + cos(phase * 2f * Math.PI.toFloat()) * travel
    drawImage(
      image = bitmap,
      srcOffset = IntOffset.Zero,
      srcSize = IntSize(bitmap.width, bitmap.height),
      dstOffset = IntOffset(dx.roundToInt(), dy.roundToInt()),
      dstSize = IntSize(drawWidth.roundToInt(), drawHeight.roundToInt()),
      filterQuality = FilterQuality.High,
    )
  }
}

/**
 * How much ice covers one lava-mesh cell. [maxShare] is the dominant centre's
 * share of the blended weights: near 1 the lava is a single colour, near 0.5
 * two centres meet. Ice only accumulates at those joins, shaped by a jagged
 * downward mask so it reads as icicles rather than contour lines.
 */
internal fun frostIceAmount(
  u: Float,
  v: Float,
  maxShare: Float,
  metricX: Float,
  metricY: Float,
  time: Float,
  seed: Long,
): Float {
  val join = smoothStep((0.60f - maxShare) / 0.20f)
  if (join <= 0f) return 0f
  val evolve = time
  val n = fbm(u * 20f * metricX + evolve * 0.31f, v * 20f + evolve * 0.23f, seed, 2)
  val n2 = fbm(u * 11f * metricX - evolve * 0.17f, v * 11f + evolve * 0.19f, seed xor 0x9E37L, 2)
  val shard = (1f - abs(sin(u * 26f * metricX + n * 6f))).pow(6f)
  val pulse = 0.72f + 0.28f * sin(evolve * 0.7f + n2 * 3f)
  val tooth = abs(((u * 46f * metricX + n * 11f + v * 9f * metricY) % 1f) * 2f - 1f).pow(2f)
  val drip = join * (0.35f + 0.65f * tooth)
  val down = 0.55f + 0.45f * smoothStep((v - 0.15f) / 0.85f)
  return ((drip * (0.30f + 0.45f * n) + shard * join * 0.35f + n2 * 0.04f) * pulse * down)
    .coerceIn(0f, 0.75f)
}

/** The cold tint ice pulls the lava toward, derived once per palette. */
internal fun frostIceColor(colors: List<Color>): Color {
  val light = colors
    .filter { it.alpha > 0.05f }
    .maxByOrNull(::luminance) ?: Color(0xFFD9E8E8)
  return Color(
    red = light.red * 0.28f + 0.72f,
    green = light.green * 0.30f + 0.70f,
    blue = light.blue * 0.32f + 0.68f,
    alpha = 1f,
  )
}

/** Backwards-compatible single-image helper for surfaces that cannot drift. */
@Composable
internal fun rememberFrostImage(
  colors: List<Color>,
  width: Int,
  height: Int,
  seed: Long,
): ImageBitmap? {
  val palette = colors.toList()
  return produceState<ImageBitmap?>(null, palette, width, height, seed) {
    val (w, h) = cappedSize(width, height, FrostMaxEdge)
    value = withContext(Dispatchers.Default) {
      renderFrostImage(palette, w, h, seed)
    }
  }.value
}

private fun luminance(color: Color): Float =
  0.2126f * color.red + 0.7152f * color.green + 0.0722f * color.blue

private fun smoothStep(t: Float): Float {
  val x = t.coerceIn(0f, 1f)
  return x * x * (3f - 2f * x)
}

private fun rand01(seed: Long, index: Long): Float {
  var value = seed xor (index * -7046029254386353131L)
  value = value xor (value ushr 30)
  value *= -4658895280553007687L
  value = value xor (value ushr 27)
  value *= -7723592293110705685L
  value = value xor (value ushr 31)
  return ((value ushr 40).toDouble() / (1L shl 24).toDouble()).toFloat()
}

private fun fbm(x: Float, y: Float, seed: Long, octaves: Int): Float {
  var amplitude = 0.5f
  var frequency = 1f
  var sum = 0f
  var norm = 0f
  for (octave in 0 until octaves) {
    sum += amplitude * valueNoise(x * frequency, y * frequency, seed + octave * 101L)
    norm += amplitude
    amplitude *= 0.5f
    frequency *= 2f
  }
  return if (norm == 0f) 0f else sum / norm
}

private fun valueNoise(x: Float, y: Float, seed: Long): Float {
  val x0 = floor(x)
  val y0 = floor(y)
  val fx = x - x0
  val fy = y - y0
  val hash = { xi: Long, yi: Long ->
    rand01(seed, xi * 0x9e3779b1L xor yi * 0x85ebca6bL)
  }
  val sx = smoothStep(fx)
  val sy = smoothStep(fy)
  val top = hash(x0.toLong(), y0.toLong()) * (1f - sx) +
    hash(x0.toLong() + 1, y0.toLong()) * sx
  val bottom = hash(x0.toLong(), y0.toLong() + 1) * (1f - sx) +
    hash(x0.toLong() + 1, y0.toLong() + 1) * sx
  return top * (1f - sy) + bottom * sy
}
