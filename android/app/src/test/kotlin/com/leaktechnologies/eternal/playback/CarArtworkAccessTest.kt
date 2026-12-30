package com.leaktechnologies.eternal.playback

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CarArtworkAccessTest {
  @Test
  fun theDocumentedCarHostsMayReadArtwork() {
    assertTrue(CarArtworkAccess.allows(setOf("com.google.android.projection.gearhead")))
    assertTrue(CarArtworkAccess.allows(setOf("com.google.android.gms")))
    assertTrue(CarArtworkAccess.allows(setOf("com.android.car.media")))
  }

  @Test
  fun anUnrelatedPackageCannotReadArtwork() {
    assertFalse(CarArtworkAccess.allows(setOf("com.example.evil")))
    assertFalse(CarArtworkAccess.allows(emptySet()))
  }

  @Test
  fun anAllowedPackageBesideAnotherStillPasses() {
    assertTrue(
      CarArtworkAccess.allows(
        setOf("com.example.evil", "com.google.android.projection.gearhead")
      )
    )
  }

  @Test
  fun artworkWidthIsBounded() {
    assertEquals(320, CarArtworkRequest.clampWidth(null))
    assertEquals(64, CarArtworkRequest.clampWidth(1))
    assertEquals(160, CarArtworkRequest.clampWidth(160))
    assertEquals(512, CarArtworkRequest.clampWidth(9999))
  }

  @Test
  fun aPlayRowAddressesItsContainer() {
    val container = "album:abc"
    assertEquals(container, CarMediaIds.playTarget(CarMediaIds.playId(container)))
    assertEquals("album:abc", CarMediaIds.playTarget("album:abc"))
  }
}
