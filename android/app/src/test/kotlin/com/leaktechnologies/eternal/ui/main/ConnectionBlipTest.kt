package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ConnectionBlipTest {
  @Test fun aRecentOnlineResumeDoesNotFlashChecking() {
    assertFalse(
      shouldAnnounceChecking(
        connection = HostConnection.Online,
        lastSuccessfulCheckAt = 10_000L,
        now = 20_000L,
      ),
    )
  }

  @Test fun aStaleOnlineSessionChecksAgain() {
    assertTrue(
      shouldAnnounceChecking(
        connection = HostConnection.Online,
        lastSuccessfulCheckAt = 10_000L,
        now = 40_000L,
      ),
    )
  }

  @Test fun offlineAndInitialSessionsCheckAgain() {
    assertTrue(shouldAnnounceChecking(HostConnection.Offline, 10_000L, 20_000L))
    assertTrue(shouldAnnounceChecking(null, 0L, 1L))
  }
}
