package com.leaktechnologies.eternal.tv

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.MarqueeSpacing
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlinx.coroutines.delay

/**
 * TV text that scrolls only when its item is active and the text does not fit.
 *
 * The focused state is deliberately supplied by the caller: scrolling every
 * truncated label on a television grid at once is noise, while a focused card
 * or row should reveal its full value. The overflow flag is recorded before the
 * item receives focus so the first focused frame can start the ticker.
 */
/** The desktop player bar holds a title still for two seconds before moving. */
internal fun Modifier.tvMarquee(): Modifier = basicMarquee(
  iterations = Int.MAX_VALUE,
  initialDelayMillis = 2_000,
  repeatDelayMillis = 2_000,
  velocity = 30.dp,
  spacing = MarqueeSpacing(24.dp),
)

/** The player title starts promptly and moves faster than a focused grid card. */
internal fun Modifier.tvMarqueeFaster(): Modifier = basicMarquee(
  iterations = Int.MAX_VALUE,
  initialDelayMillis = 700,
  repeatDelayMillis = 900,
  velocity = 65.dp,
  spacing = MarqueeSpacing(16.dp),
)

/**
 * One-line marquee for compact TV labels. [basicMarquee] records the text into
 * a texture before translating it; on a large TV that texture sampling makes
 * moving glyph edges shimmer. This path measures the line once and draws the
 * glyphs directly at the animated offset, so the text keeps its normal
 * anti-aliasing while it moves.
 */
@Composable
internal fun TvSmoothMarqueeText(
  text: String,
  active: Boolean,
  modifier: Modifier = Modifier,
  fontSize: TextUnit = TextUnit.Unspecified,
  fontWeight: FontWeight? = null,
  color: Color = Color.Unspecified,
  textAlign: TextAlign? = null,
) {
  val density = LocalDensity.current
  val layoutDirection = LocalLayoutDirection.current
  val style = LocalTextStyle.current.copy(
    fontSize = fontSize,
    fontWeight = fontWeight,
    color = color,
  )
  val measurer = rememberTextMeasurer()
  val layout = remember(text, style, layoutDirection) {
    measurer.measure(
      text = AnnotatedString(text),
      style = style,
      overflow = TextOverflow.Visible,
      softWrap = false,
      maxLines = 1,
      layoutDirection = layoutDirection,
    )
  }
  BoxWithConstraints(modifier.fillMaxWidth()) {
    val containerWidth = constraints.maxWidth
    val contentWidth = layout.size.width
    val overflow = contentWidth > containerWidth
    if (!active || !overflow) {
      Text(
        text = text,
        modifier = Modifier.fillMaxWidth(),
        maxLines = 1,
        softWrap = false,
        overflow = TextOverflow.Ellipsis,
        style = style,
        textAlign = textAlign,
      )
      return@BoxWithConstraints
    }

    val spacingPx = with(density) { 28.dp.toPx() }
    val velocityPxPerSecond = with(density) { 24.dp.toPx() }
    val distance = (contentWidth + spacingPx).toFloat()
    val durationMillis = ceil(distance / velocityPxPerSecond * 1000f).toInt()
    val offset = remember { Animatable(0f) }
    LaunchedEffect(text, active, contentWidth, containerWidth) {
      offset.snapTo(0f)
      while (true) {
        delay(1_000)
        offset.animateTo(
          targetValue = distance,
          animationSpec = tween(durationMillis = durationMillis, easing = LinearEasing),
        )
        offset.snapTo(0f)
        delay(700)
      }
    }
    Canvas(
      Modifier.fillMaxWidth().height(with(density) { layout.size.height.toDp() }),
    ) {
      clipRect(right = size.width) {
        translate(left = -offset.value) {
          drawText(layout, topLeft = Offset.Zero)
          drawText(layout, topLeft = Offset(contentWidth + spacingPx, 0f))
        }
      }
    }
  }
}

@Composable
internal fun TvRolloverText(
  text: String,
  active: Boolean,
  modifier: Modifier = Modifier,
  maxLines: Int = 1,
  fontSize: TextUnit = TextUnit.Unspecified,
  lineHeight: TextUnit = TextUnit.Unspecified,
  fontWeight: FontWeight? = null,
  color: Color = Color.Unspecified,
  textAlign: TextAlign? = null,
  fillWidth: Boolean = true,
) {
  var overflow by remember(text) { mutableStateOf(false) }
  val scrolling = active && overflow
  Text(
    text = text,
    modifier = modifier
      .then(if (fillWidth) Modifier.fillMaxWidth() else Modifier)
      .then(if (scrolling) Modifier.tvMarquee() else Modifier),
    maxLines = if (scrolling) 1 else maxLines,
    softWrap = !scrolling,
    overflow = if (scrolling) TextOverflow.Clip else TextOverflow.Ellipsis,
    style = LocalTextStyle.current.copy(
      lineBreak = LineBreak(
        strategy = LineBreak.Strategy.Balanced,
        strictness = LineBreak.Strictness.Strict,
        wordBreak = LineBreak.WordBreak.Phrase,
      ),
    ),
    onTextLayout = { result: TextLayoutResult ->
      if (!scrolling && result.hasVisualOverflow) overflow = true
    },
    fontSize = fontSize,
    lineHeight = lineHeight,
    fontWeight = fontWeight,
    color = color,
    textAlign = textAlign,
  )
}
