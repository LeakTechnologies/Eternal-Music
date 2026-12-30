package com.leaktechnologies.eternal.ui.theme

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import com.leaktechnologies.eternal.R

/**
 * The mobile mark follows the same three-tone treatment as the TV mark: the
 * source image's dark, mid and light regions are mapped to ordered theme tones.
 */
@Composable
internal fun EternalMark(modifier: Modifier = Modifier) {
  val context = LocalContext.current
  val primary = MaterialTheme.colorScheme.primary
  val light = MaterialTheme.colorScheme.onSurface
  val dark = MaterialTheme.colorScheme.background
  val image = remember(context, primary, light, dark) {
    themedMarkBitmap(context, listOf(primary, light, dark))
  }
  Image(bitmap = image, contentDescription = "Eternal", modifier = modifier)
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
