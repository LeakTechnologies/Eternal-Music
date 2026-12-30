package com.leaktechnologies.eternal.ui.main

import androidx.media3.common.Player
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class QueueMixTest {
  @Test
  fun extendsOnlyNearTheEndWithRepeatOffAndAnEnabledPreference() {
    assertTrue(shouldExtendMix(true, Player.REPEAT_MODE_OFF, 5, 2, false))
    assertTrue(shouldExtendMix(true, Player.REPEAT_MODE_OFF, 5, 4, false))
    assertFalse(shouldExtendMix(true, Player.REPEAT_MODE_OFF, 5, 1, false))
    assertFalse(shouldExtendMix(false, Player.REPEAT_MODE_OFF, 5, 4, false))
    assertFalse(shouldExtendMix(true, Player.REPEAT_MODE_ALL, 5, 4, false))
    assertFalse(shouldExtendMix(true, Player.REPEAT_MODE_ONE, 5, 4, false))
  }

  @Test
  fun pendingRequestAndUnreadyQueueDoNotAskAgain() {
    assertFalse(shouldExtendMix(true, Player.REPEAT_MODE_OFF, 5, 4, true))
    assertFalse(shouldExtendMix(true, Player.REPEAT_MODE_OFF, 5, 4, false, queueReady = false))
    assertFalse(shouldExtendMix(true, Player.REPEAT_MODE_OFF, 0, -1, false))
    assertFalse(shouldExtendMix(true, Player.REPEAT_MODE_OFF, 5, 5, false))
  }
}
