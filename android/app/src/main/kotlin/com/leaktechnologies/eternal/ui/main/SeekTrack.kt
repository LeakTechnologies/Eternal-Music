package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp

/** The rail, played fill and diamond share one position and centerline. */
@Composable
internal fun SeekTrack(
  fraction: Float,
  inactiveColor: Color,
  activeColor: Color,
  thumbColor: Color,
  thumbSize: Dp,
  modifier: Modifier = Modifier,
  endInset: Dp = 0.dp,
  mirrorInRtl: Boolean = true,
  shadowColor: Color? = null,
) {
  Canvas(modifier) {
    // A Material slider already reserves room for its thumb. Standalone
    // tracks inset the endpoints to keep the whole diamond in bounds.
    val inset = endInset.toPx().coerceAtMost(size.width / 2f)
    val reversed = mirrorInRtl && layoutDirection == LayoutDirection.Rtl
    val start = if (reversed) size.width - inset else inset
    val end = if (reversed) inset else size.width - inset
    val y = center.y
    val x = start + (end - start) * fraction.coerceIn(0f, 1f)
    val stroke = 3.dp.toPx()
    if (shadowColor != null) {
      drawLine(
        shadowColor,
        Offset(start, y),
        Offset(end, y),
        stroke + 2.dp.toPx(),
        StrokeCap.Round,
      )
    }
    drawLine(inactiveColor, Offset(start, y), Offset(end, y), stroke, StrokeCap.Round)
    if (x != start) {
      drawLine(activeColor, Offset(start, y), Offset(x, y), stroke, StrokeCap.Round)
    }

    val half = thumbSize.toPx() / 2f
    val diamond = Path().apply {
      moveTo(x, y - half)
      lineTo(x + half, y)
      lineTo(x, y + half)
      lineTo(x - half, y)
      close()
    }
    drawPath(diamond, thumbColor)
  }
}
