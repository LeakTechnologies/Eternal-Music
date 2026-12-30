package com.leaktechnologies.eternal.playback

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MediaSessionAccessTest {
  private val app = "com.leaktechnologies.eternal"
  private val cars = setOf("com.google.android.projection.gearhead", "com.android.car")

  private fun allowed(
    caller: String,
    trusted: Boolean = false,
    legacy: Boolean = false,
  ): Boolean =
    isAllowedMediaController(
      callerPackage = caller,
      appPackage = app,
      isTrusted = trusted,
      legacyBrowserAuthorized = legacy,
      carPackages = cars,
    )

  @Test
  fun arbitraryUntrustedPackageIsRejected() {
    assertFalse(allowed("com.example.untrusted"))
    assertFalse(allowed("com.leaktechnologies.eternal.other"))
  }

  @Test
  fun ownAppAndTestPackageAreAllowed() {
    assertTrue(allowed(app))
    assertTrue(allowed("$app.test"))
  }

  @Test
  fun trustedSystemControllerAndAllowedCarPackagesAreAllowed() {
    assertTrue(allowed("com.android.systemui", trusted = true))
    assertTrue(allowed("com.google.android.projection.gearhead"))
    assertTrue(allowed("com.android.car"))
  }

  @Test
  fun legacyBrowserRequiresRecordedCallerAuthorization() {
    assertFalse(allowed("android.media.session.MediaController"))
    assertTrue(allowed("android.media.session.MediaController", legacy = true))
  }
}
