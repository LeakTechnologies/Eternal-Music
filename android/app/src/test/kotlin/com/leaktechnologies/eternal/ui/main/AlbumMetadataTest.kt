package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import org.junit.Assert.assertEquals
import org.junit.Test

class AlbumMetadataTest {
  @Test
  fun albumMetadataUsesCountDurationAndYear() {
    assertEquals(
      "1 song \u00b7 2:18 \u00b7 2026",
      albumDetailMetadata(1, 1, durationMs = 138_000, year = 2026),
    )
  }

  @Test
  fun phoneTracksUseTheSameMetadata() {
    val tracks = listOf(
      CatalogTrack("1", "Only track", durationMs = 138_000),
    )
    assertEquals("1 song \u00b7 2:18 \u00b7 2026", albumDetailMetadata(tracks, 2026))
  }

  @Test
  fun albumMetadataOmitsUnknownDurationAndYear() {
    assertEquals("10 songs", albumDetailMetadata(10, 1, durationMs = null, year = null))
  }

  @Test
  fun multiDiscMetadataKeepsTheDiscCount() {
    assertEquals(
      "10 songs \u00b7 2 discs \u00b7 48:12 \u00b7 2026",
      albumDetailMetadata(10, 2, durationMs = 2_892_000, year = 2026),
    )
  }

  @Test
  fun longAlbumsUseAnHoursField() {
    assertEquals(
      "1 song \u00b7 1:02:03",
      albumDetailMetadata(1, 1, durationMs = 3_723_000, year = null),
    )
  }
}
