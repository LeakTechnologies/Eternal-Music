package com.leaktechnologies.eternal.tv

import org.junit.Assert.assertEquals
import org.junit.Test

class TvPlaybackWindowTest {
  @Test fun selectedTrackStaysAtStartOfShuffledWindow() {
    val window = tvPlaybackWindow(selected = 0, queueSize = 1389)
    assertEquals(0, window.start)
    assertEquals(75, window.end)
    assertEquals(0, window.selectedIndex)
  }

  @Test fun middleSelectionKeepsTwentyFiveBeforeAndSeventyFiveAfter() {
    val window = tvPlaybackWindow(selected = 500, queueSize = 1389)
    assertEquals(475, window.start)
    assertEquals(575, window.end)
    assertEquals(25, window.selectedIndex)
  }

  @Test fun queueEndClampsWindowWithoutMovingSelectedIndex() {
    val window = tvPlaybackWindow(selected = 1388, queueSize = 1389)
    assertEquals(1363, window.start)
    assertEquals(1389, window.end)
    assertEquals(25, window.selectedIndex)
  }

  @Test fun shortQueuePublishesWholeQueueWithSelectedOffset() {
    val window = tvPlaybackWindow(selected = 2, queueSize = 3)
    assertEquals(0, window.start)
    assertEquals(3, window.end)
    assertEquals(2, window.selectedIndex)
  }
}
