package com.leaktechnologies.eternal.ui.main

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import kotlinx.coroutines.delay
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos

private const val InfluenceRadiusDp = 68
private const val MaxScale = 2.3f
private const val InwardShiftDp = 20

/**
 * Shared show/fade and hold behaviour for the alphabetical rail. Songs,
 * artists and albums all use the same thresholds and timings so the control
 * feels identical across the library.
 */
@Composable
internal fun AlphabetRailHost(
  keys: List<AlphabetRailKey>,
  scrolling: Boolean,
  itemCount: Int,
  contextMenuOpen: Boolean,
  onSelect: (String) -> Unit,
  modifier: Modifier = Modifier,
  minItems: Int = 40,
) {
  var visible by remember { mutableStateOf(false) }
  var held by remember { mutableStateOf(false) }
  var tick by remember { mutableIntStateOf(0) }
  val railKeys = remember(keys) { buildRailKeys(keys) }
  LaunchedEffect(scrolling) {
    if (scrolling) {
      visible = true
      tick++
    }
  }
  LaunchedEffect(visible, held, tick) {
    if (visible && !held) {
      delay(1_200)
      visible = false
    }
  }
  val enterPx = with(LocalDensity.current) { 16.dp.roundToPx() }
  val exit = if (contextMenuOpen) {
    ExitTransition.None
  } else {
    fadeOut(tween(160)) +
      slideOutHorizontally(targetOffsetX = { enterPx }, animationSpec = tween(160))
  }
  Box(modifier.fillMaxSize()) {
    AnimatedVisibility(
      visible = visible && !contextMenuOpen && itemCount >= minItems && railKeys.size > 1,
      enter = fadeIn(tween(160)) +
        slideInHorizontally(initialOffsetX = { enterPx }, animationSpec = tween(180)),
      exit = exit,
      modifier = Modifier.align(Alignment.CenterEnd).fillMaxHeight(),
    ) {
      Box(
        Modifier.fillMaxHeight().width(44.dp),
        contentAlignment = Alignment.CenterEnd,
      ) {
        // Keep the scrim behind the labels rather than clipping it with them:
        // the letter column needs an opaque backdrop so list row content and
        // overflow icons do not show through and read as broken glyphs.
        Box(
          Modifier
            .fillMaxSize()
            .clip(RoundedCornerShape(topStart = 24.dp, bottomStart = 24.dp))
            .background(
              androidx.compose.ui.graphics.Brush.horizontalGradient(
                0f to Color.Transparent,
                0.14f to MaterialTheme.colorScheme.background.copy(alpha = 0.10f),
                0.42f to MaterialTheme.colorScheme.background.copy(alpha = 0.42f),
                0.78f to MaterialTheme.colorScheme.background.copy(alpha = 0.58f),
                1f to MaterialTheme.colorScheme.background.copy(alpha = 0.74f),
              ),
            ),
        )
        AlphabetRail(
          keys = railKeys,
          onSelect = onSelect,
          onInteractionStart = {
            held = true
            visible = true
            tick++
          },
          onInteractionEnd = {
            held = false
            tick++
          },
        )
      }
    }
  }
}

/**
 * A touch index with a cosine "wave" around the finger. Hit testing uses the
 * resting letter centres; magnification is visual only, so a scrub never
 * changes the target geometry under the finger.
 */
@Composable
internal fun AlphabetRail(
  keys: List<AlphabetRailKey>,
  onSelect: (String) -> Unit,
  onInteractionStart: () -> Unit,
  onInteractionEnd: () -> Unit,
  modifier: Modifier = Modifier,
) {
  if (keys.isEmpty()) return
  val haptic = LocalHapticFeedback.current
  val density = LocalDensity.current
  val radiusPx = with(density) { InfluenceRadiusDp.dp.toPx() }
  val shiftPx = with(density) { InwardShiftDp.dp.toPx() }
  var active by remember(keys) { mutableIntStateOf(-1) }
  var touchY by remember(keys) { mutableStateOf<Float?>(null) }

  BoxWithConstraints(
    modifier
      .width(44.dp)
      .fillMaxHeight(),
  ) {
    val rowHeight = maxHeight / keys.size
    val rowHeightPx = with(density) { rowHeight.toPx() }
    val fontSize = when {
      rowHeight < 13.dp -> 9.sp
      rowHeight < 17.dp -> 10.sp
      rowHeight < 22.dp -> 11.sp
      else -> 14.sp
    }

    Box(
      Modifier
        .fillMaxSize()
        .pointerInput(keys, rowHeightPx) {
          awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            down.consume()
            onInteractionStart()

            fun choose(y: Float) {
              touchY = y
              val index = (y / rowHeightPx).toInt().coerceIn(0, keys.lastIndex)
              if (index != active) {
                active = index
                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                onSelect(keys[index].key)
              }
            }

            choose(down.position.y)
            while (true) {
              val event = awaitPointerEvent()
              val change = event.changes.firstOrNull { it.id == down.id } ?: break
              change.consume()
              choose(change.position.y)
              if (change.changedToUpIgnoreConsumed()) break
            }

            active = -1
            touchY = null
            onInteractionEnd()
          }
        },
    ) {
      Column(Modifier.fillMaxSize()) {
        keys.forEachIndexed { index, key ->
          val influenceTarget = if (active >= 0) {
            val touch = touchY ?: 0f
            val center = (index + 0.5f) * rowHeightPx
            val distance = abs(touch - center)
            if (distance < radiusPx) {
              cos((distance / radiusPx) * (PI / 2)).toFloat()
            } else {
              0f
            }
          } else {
            0f
          }
          val influence by animateFloatAsState(
            targetValue = influenceTarget,
            animationSpec = tween(durationMillis = if (active >= 0) 70 else 200),
            label = "rail-${key.key}",
          )
          Box(
            Modifier.fillMaxWidth().height(rowHeight),
            contentAlignment = Alignment.Center,
          ) {
            Text(
              text = key.label,
              color = if (active == index) MaterialTheme.colorScheme.primary
              else MaterialTheme.colorScheme.onSurface,
              fontSize = fontSize,
              style = TextStyle(shadow = Shadow(Color.Black.copy(alpha = 0.55f), blurRadius = 3f)),
              maxLines = 1,
              softWrap = false,
              overflow = TextOverflow.Visible,
              fontWeight = if (active == index) FontWeight.Bold else FontWeight.Normal,
              modifier = Modifier
                .then(
                  if (influence > 0f) {
                    Modifier.graphicsLayer {
                      val scale = 1f + (MaxScale - 1f) * influence
                      scaleX = scale
                      scaleY = scale
                      translationX = -shiftPx * influence
                      transformOrigin = TransformOrigin(1f, 0.5f)
                      clip = false
                    }
                  } else {
                    Modifier
                  },
                )
                .zIndex(if (active == index) 1f else 0f)
                .semantics { contentDescription = "Jump to ${key.label}" },
            )
          }
        }
      }
    }
  }
}
