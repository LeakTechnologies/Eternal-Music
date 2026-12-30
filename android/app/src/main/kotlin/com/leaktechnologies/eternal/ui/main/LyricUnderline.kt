package com.leaktechnologies.eternal.ui.main

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp

/**
 * A lyric text run whose active underline is drawn independently of the glyph
 * colour. Compose's TextDecoration uses the text colour, so the active cue is
 * painted as a line under each rendered text line instead.
 */
@Composable
internal fun UnderlinedLyricText(
  text: String,
  color: Color,
  fontSize: TextUnit,
  lineHeight: TextUnit,
  fontWeight: FontWeight,
  underlined: Boolean,
  modifier: Modifier = Modifier,
) {
  var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
  val underlineColor = if (MaterialTheme.colorScheme.background.luminance() < 0.5f) {
    Color.White
  } else {
    // White would disappear on a light player; retain the same cue with the
    // surface's strongest neutral instead.
    MaterialTheme.colorScheme.onSurface
  }
  Text(
    text = text,
    color = color,
    fontSize = fontSize,
    lineHeight = lineHeight,
    fontWeight = fontWeight,
    modifier = modifier.then(
      if (!underlined) {
        Modifier
      } else {
        Modifier.drawWithContent {
          drawContent()
          val result = layout ?: return@drawWithContent
          val stroke = 1.dp.toPx()
          for (line in 0 until result.lineCount) {
            val y = result.getLineBaseline(line) + 2.dp.toPx()
            drawLine(
              color = underlineColor,
              start = Offset(result.getLineLeft(line), y),
              end = Offset(result.getLineRight(line), y),
              strokeWidth = stroke,
            )
          }
        }
      },
    ),
    onTextLayout = { if (underlined) layout = it },
  )
}
