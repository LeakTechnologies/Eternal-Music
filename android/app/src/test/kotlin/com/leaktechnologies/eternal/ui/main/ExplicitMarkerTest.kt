package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ExplicitMarkerTest {
  @Test fun sakiResolvesExplicitWithoutStoredFlag() {
    val track = CatalogTrack(
      id = "1872",
      title = "Saki",
      artist = "LE SSERAFIM",
      explicit = null,
    )
    assertTrue(isExplicit(track))
  }

  @Test fun cleanMarkerRemainsSafe() {
    val track = CatalogTrack(
      id = "clean",
      title = "Saki (Clean)",
      artist = "LE SSERAFIM",
      explicit = null,
    )
    assertFalse(isExplicit(track))
  }
}
