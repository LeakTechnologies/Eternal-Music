package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerOpenRequestTest {
  @Test fun oldRequestDoesNotReplayOnATrackChange() {
    assertFalse(shouldOpenPlayerFromRequest(request = 3, handledRequest = 3, hasTrack = true))
  }

  @Test fun aNewNotificationRequestOpensOnce() {
    assertTrue(shouldOpenPlayerFromRequest(request = 4, handledRequest = 3, hasTrack = true))
  }

  @Test fun aRequestWaitsForATrack() {
    assertFalse(shouldOpenPlayerFromRequest(request = 4, handledRequest = 3, hasTrack = false))
    assertTrue(shouldOpenPlayerFromRequest(request = 4, handledRequest = 3, hasTrack = true))
  }
}
