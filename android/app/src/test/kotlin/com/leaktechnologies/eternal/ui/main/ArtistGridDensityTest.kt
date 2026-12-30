package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertEquals
import org.junit.Test

class ArtistGridDensityTest {
  @Test fun phoneWidthsKeepTwoColumns() {
    assertEquals(2, artistGridColumnCount(320))
    assertEquals(2, artistGridColumnCount(360))
    assertEquals(2, artistGridColumnCount(412))
    assertEquals(2, artistGridColumnCount(480))
  }

  @Test fun widerLayoutsGrowByCompleteCards() {
    assertEquals(3, artistGridColumnCount(514))
    assertEquals(3, artistGridColumnCount(600))
    assertEquals(4, artistGridColumnCount(680))
    assertEquals(5, artistGridColumnCount(846))
  }
}
