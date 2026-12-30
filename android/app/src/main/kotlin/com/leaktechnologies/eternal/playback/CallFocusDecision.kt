package com.leaktechnologies.eternal.playback

internal enum class CallFocusDecision { GRANTED, CALL_ONLY, CONFLICT, DELAYED }

/** Android focus results: FAILED=0, GRANTED=1, DELAYED=2. Unknown fails closed. */
internal fun callFocusDecision(result: Int, otherMediaActive: Boolean): CallFocusDecision =
  when (result) {
    1 -> CallFocusDecision.GRANTED
    2 -> CallFocusDecision.DELAYED
    0 -> if (otherMediaActive) CallFocusDecision.CONFLICT else CallFocusDecision.CALL_ONLY
    else -> CallFocusDecision.CONFLICT
  }

/** Grace is bounded even when a previously active player never yields. */
internal fun callMediaConflict(mediaCount: Int, nowMs: Long, graceUntilMs: Long): Boolean =
  mediaCount > 1 && nowMs >= graceUntilMs
