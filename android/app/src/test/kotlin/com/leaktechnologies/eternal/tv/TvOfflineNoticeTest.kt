package com.leaktechnologies.eternal.tv

import com.leaktechnologies.eternal.ui.main.HostConnection
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TvOfflineNoticeTest {
  @Test fun periodicProbeDoesNotAnnounceTheDesktopLost() {
    assertFalse(shouldAnnounceTvOffline(HostConnection.Checking, everOnline = true, alreadyAnnounced = false))
    assertFalse(shouldAnnounceTvOffline(HostConnection.Online, everOnline = true, alreadyAnnounced = false))
  }

  @Test fun confirmedOfflineAnnouncesOncePerOutage() {
    assertTrue(shouldAnnounceTvOffline(HostConnection.Offline, everOnline = true, alreadyAnnounced = false))
    assertFalse(shouldAnnounceTvOffline(HostConnection.Offline, everOnline = true, alreadyAnnounced = true))
  }

  @Test fun startupOfflineStateIsHandledByTheOfflineScreen() {
    assertFalse(shouldAnnounceTvOffline(HostConnection.Offline, everOnline = false, alreadyAnnounced = false))
  }
}
