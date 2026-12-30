package com.leaktechnologies.eternal.playback

import org.junit.Assert.assertEquals
import org.junit.Test

class PlayNextQueueTest {
  @Test
  fun shuffleOrderPlacesNewItemImmediatelyAfterCurrent() {
    assertEquals(
      listOf(2, 0, 3, 1),
      shuffleOrderAfterPlayNext(order = listOf(2, 0, 1), currentIndex = 0, oldCount = 3),
    )
  }

  @Test
  fun malformedShuffleOrderIsRebuiltBeforeInsertion() {
    assertEquals(
      listOf(0, 3, 1, 2),
      shuffleOrderAfterPlayNext(order = listOf(0, 0, 1), currentIndex = 0, oldCount = 3),
    )
  }

  @Test
  fun outOfRangeOrderIsRebuiltBeforeInsertion() {
    assertEquals(
      listOf(0, 3, 1, 2),
      shuffleOrderAfterPlayNext(order = listOf(2, 2, 1), currentIndex = 0, oldCount = 3),
    )
  }

  @Test
  fun missingCurrentIndexAppendsNewItemToTheEnd() {
    assertEquals(
      listOf(2, 0, 1, 3),
      shuffleOrderAfterPlayNext(order = listOf(2, 0, 1), currentIndex = 5, oldCount = 3),
    )
  }

  @Test
  fun currentAtEndKeepsNewItemAfterCurrent() {
    assertEquals(
      listOf(1, 2, 0, 3),
      shuffleOrderAfterPlayNext(order = listOf(1, 2, 0), currentIndex = 0, oldCount = 3),
    )
  }
}
