package com.leaktechnologies.eternal.ui.main

import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import kotlinx.coroutines.delay
import kotlin.random.Random

private const val GrainFrameCount = 4
private const val GrainFrameMillis = 250L
private const val GrainTileSize = 256

/**
 * Low-opacity grain confined to the decorative background layer. When [active]
 * is true, four pre-generated tiles cycle slowly; the tiles are created once
 * and only the selected shader changes, so the loop does not create a new
 * texture or gradient each frame. Static surfaces leave [active] false.
 */
@Composable
internal fun Modifier.frostedGrain(active: Boolean = false): Modifier {
  var frame by remember { mutableIntStateOf(0) }
  val shaders = remember { grainShaders() }
  val paint = remember { Paint() }
  LaunchedEffect(active) {
    if (!active) return@LaunchedEffect
    while (true) {
      delay(GrainFrameMillis)
      frame = (frame + 1) % GrainFrameCount
    }
  }
  return drawWithCache {
    onDrawBehind {
      paint.shader = shaders[frame]
      drawIntoCanvas { canvas ->
        canvas.nativeCanvas.drawRect(0f, 0f, size.width, size.height, paint)
      }
    }
  }
}

private fun grainShaders(): Array<BitmapShader> = Array(GrainFrameCount) { index ->
  // A fixed seed per frame prevents shimmer during recomposition/playback ticks
  // while keeping the four generated tiles stable across redraws.
  val random = Random(0x45544552 + index * 7919)
  val pixels = IntArray(GrainTileSize * GrainTileSize) {
    val shade = if (random.nextBoolean()) 0x00FFFFFF else 0
    (random.nextInt(2, 6) shl 24) or shade
  }
  val tile = Bitmap.createBitmap(
    pixels,
    GrainTileSize,
    GrainTileSize,
    Bitmap.Config.ARGB_8888,
  )
  BitmapShader(tile, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT)
}
