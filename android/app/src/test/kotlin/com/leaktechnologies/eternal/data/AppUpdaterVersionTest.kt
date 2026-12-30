package com.leaktechnologies.eternal.data

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AppUpdaterVersionTest {
  @Test
  fun higherRemoteVersionCodeOffersAnUpdate() {
    assertTrue(isNewerBuild(remoteVersionCode = 301, installedVersionCode = 300))
  }

  @Test
  fun equalOrOlderRemoteVersionCodeDoesNotOfferAnUpdate() {
    assertFalse(isNewerBuild(remoteVersionCode = 300, installedVersionCode = 300))
    assertFalse(isNewerBuild(remoteVersionCode = 299, installedVersionCode = 300))
    assertFalse(isNewerBuild(remoteVersionCode = 0, installedVersionCode = 300))
  }
}
