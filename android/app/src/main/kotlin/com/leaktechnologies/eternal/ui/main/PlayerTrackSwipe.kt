package com.leaktechnologies.eternal.ui.main

import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

/** Owners scope horizontal navigation so seek controls and vertical scrolling keep their gestures. */
@Composable
internal fun rememberHorizontalNavigationSwipe(
  onPrevious: () -> Unit, onNext: () -> Unit, tag: String,
): Modifier {
  val previous = rememberUpdatedState(onPrevious)
  val next = rememberUpdatedState(onNext)
  val threshold = with(LocalDensity.current) { 64.dp.toPx() }
  val tagged = if (tag.isNotBlank()) Modifier.testTag(tag) else Modifier
  return tagged.pointerInput(threshold) {
    var distance = 0f
    detectHorizontalDragGestures(
      onDragStart = { distance = 0f },
      onDragCancel = { distance = 0f },
      onDragEnd = {
        if (distance <= -threshold) next.value()
        else if (distance >= threshold) previous.value()
        distance = 0f
      },
      onHorizontalDrag = { change, amount ->
        change.consume()
        distance += amount
      },
    )
  }
}
