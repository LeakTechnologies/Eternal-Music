package com.leaktechnologies.eternal.playback

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CallFocusDecisionTest {
  @Test fun grantedFocusAllowsHandoff() {
    for (otherMedia in listOf(false, true)) {
      assertEquals(CallFocusDecision.GRANTED, callFocusDecision(1, otherMedia))
    }
  }

  @Test fun deniedFocusWithAnotherPlayerDoesNotMix() {
    assertEquals(CallFocusDecision.CONFLICT, callFocusDecision(0, true))
  }

  @Test fun deniedFocusWithoutOtherMediaPreservesIntentionalCallPlayback() {
    assertEquals(CallFocusDecision.CALL_ONLY, callFocusDecision(0, false))
  }

  @Test fun delayedFocusNeverStartsPlaybackWithoutGain() {
    for (otherMedia in listOf(false, true)) {
      assertEquals(CallFocusDecision.DELAYED, callFocusDecision(2, otherMedia))
    }
  }

  @Test fun unknownFocusResultFailsClosed() {
    for (otherMedia in listOf(false, true)) {
      assertEquals(CallFocusDecision.CONFLICT, callFocusDecision(-1, otherMedia))
    }
  }
  @Test fun existingPlayerCannotBeIgnoredPastHandoffGrace() {
    assertFalse(callMediaConflict(2, 1499, 1500))
    assertTrue(callMediaConflict(2, 1500, 1500))
    assertTrue(callMediaConflict(2, 60000, 1500))
  }

  @Test fun singleMediaSourceRemainsAllowedAfterGrace() {
    assertFalse(callMediaConflict(1, 60000, 1500))
    assertFalse(callMediaConflict(0, 60000, 1500))
  }
}
