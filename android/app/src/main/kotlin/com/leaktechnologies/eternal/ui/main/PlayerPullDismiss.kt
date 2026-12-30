package com.leaktechnologies.eternal.ui.main

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** Presentation only: collapsing never changes the MediaSession or its queue. */
internal class PlayerPullDismiss(
  private val scope: CoroutineScope,
  private val threshold: Float,
  private val minimumFlingDistance: Float,
  private val flingSpeed: Float,
  private val onDismiss: () -> Unit,
) {
  var offset by mutableFloatStateOf(0f)
    private set
  var height = 1f
  /** A visible player sheet owns the gesture; the player must not pull behind it. */
  var enabled by mutableStateOf(true)
  private var settling = false
  private var dismissed = false

  fun dragBy(delta: Float): Float {
    if (!enabled || settling || dismissed) return 0f
    val before = offset
    offset = (offset + delta).coerceIn(0f, height)
    return offset - before
  }

  private suspend fun settle(velocity: Float, cancelled: Boolean = false) {
    if (settling || dismissed || offset <= 0f) return
    settling = true
    val closeDistance = maxOf(threshold, height * 0.22f)
    val close = !cancelled && ((offset >= closeDistance && velocity > -flingSpeed) ||
      (offset >= minimumFlingDistance && velocity >= flingSpeed))
    try {
      animate(offset, if (close) height else 0f, animationSpec = tween(180)) { value, _ -> offset = value }
      if (close) { dismissed = true; onDismiss() }
    } finally { settling = false }
  }

  /** A broad, direct drag surface remains available even when details scroll. */
  fun dragSurface(enabled: Boolean = true): Modifier = if (!enabled) Modifier else Modifier.pointerInput(this) {
    val tracker = VelocityTracker()
    detectVerticalDragGestures(
      onDragStart = { tracker.resetTracking() },
      onDragCancel = { scope.launch { settle(0f, cancelled = true) } },
      onDragEnd = { scope.launch { settle(tracker.calculateVelocity().y) } },
      onVerticalDrag = { change, amount ->
        tracker.addPosition(change.uptimeMillis, change.position)
        change.consume()
        dragBy(amount)
      },
    )
  }

  /** Content scrolls normally; only downward movement left over at its top pulls the player. */
  val connection = object : NestedScrollConnection {
    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset =
      if (enabled && source == NestedScrollSource.UserInput && offset > 0f && available.y < 0f)
        Offset(0f, dragBy(available.y)) else Offset.Zero

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset =
      if (enabled && source == NestedScrollSource.UserInput && available.y > 0f)
        Offset(0f, dragBy(available.y)) else Offset.Zero

    override suspend fun onPreFling(available: Velocity): Velocity {
      if (!enabled || offset <= 0f) return Velocity.Zero
      settle(available.y)
      return Velocity(0f, available.y)
    }
  }
}

@Composable
internal fun rememberPlayerPullDismiss(onDismiss: () -> Unit): PlayerPullDismiss {
  val scope = rememberCoroutineScope()
  val latestDismiss = rememberUpdatedState(onDismiss)
  val density = LocalDensity.current
  return remember(density) {
    with(density) { PlayerPullDismiss(scope, 160.dp.toPx(), 72.dp.toPx(), 1800.dp.toPx()) { latestDismiss.value() } }
  }
}

@Composable
internal fun PlayerPullHandle(
  pull: PlayerPullDismiss,
  modifier: Modifier = Modifier,
  enabled: Boolean = true,
) {
  Box(modifier.fillMaxWidth().height(28.dp).then(pull.dragSurface(enabled))
    .testTag("player-pull-handle").semantics { contentDescription = "Drag down to minimize player" },
    contentAlignment = Alignment.Center) {
    Box(Modifier.width(40.dp).height(4.dp)
      .background(MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f), RoundedCornerShape(2.dp)))
  }
}
