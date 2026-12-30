package com.leaktechnologies.eternal.tv

import org.junit.Assert.assertEquals
import org.junit.Test

class TvPlaylistArtworkSizeTest {
  @Test
  fun fourCoverCollageRequestsHalfTilePixels() {
    assertEquals(72, playlistArtworkPx(widthDp = 144f, density = 1f, trackCount = 4))
    assertEquals(112, playlistArtworkPx(widthDp = 224f, density = 1f, trackCount = 8))
  }

  @Test
  fun singleCoverStillUsesFullTilePixelsWithinBounds() {
    assertEquals(144, playlistArtworkPx(widthDp = 144f, density = 1f, trackCount = 1))
    assertEquals(640, playlistArtworkPx(widthDp = 800f, density = 1f, trackCount = 2))
    assertEquals(64, playlistArtworkPx(widthDp = 20f, density = 1f, trackCount = 4))
  }
}
