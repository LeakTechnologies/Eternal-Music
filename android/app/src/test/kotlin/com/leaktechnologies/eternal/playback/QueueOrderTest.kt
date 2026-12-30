package com.leaktechnologies.eternal.playback

import androidx.media3.common.Player
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

class QueueOrderTest {
  @Test
  fun shuffleOffPublishesIdentityOrder() {
    assertArrayEquals(
      intArrayOf(0, 1, 2),
      currentQueueOrder(shuffleEnabled = false, count = 3, shuffleOrder = intArrayOf(2, 0, 1)),
    )
  }

  @Test
  fun validShuffleOrderIsPublishedAndCopied() {
    val source = intArrayOf(2, 0, 1)
    val published = currentQueueOrder(shuffleEnabled = true, count = 3, shuffleOrder = source)
    assertArrayEquals(intArrayOf(2, 0, 1), published)
    source[0] = 9
    assertArrayEquals(intArrayOf(2, 0, 1), published)
  }

  @Test
  fun malformedShuffleOrderFallsBackToIdentity() {
    assertArrayEquals(
      intArrayOf(0, 1, 2),
      currentQueueOrder(shuffleEnabled = true, count = 3, shuffleOrder = intArrayOf(0, 0, 1)),
    )
    assertArrayEquals(
      intArrayOf(0, 1, 2),
      currentQueueOrder(shuffleEnabled = true, count = 3, shuffleOrder = null),
    )
  }

  @Test
  fun upcomingOrderFollowsShufflePermutationFromCurrent() {
    assertEquals(
      listOf(0, 1),
      upcomingQueueOrder(
        order = intArrayOf(2, 0, 1),
        count = 3,
        currentIndex = 0,
        repeatMode = Player.REPEAT_MODE_OFF,
      ),
    )
  }

  @Test
  fun repeatAllWrapsUpcomingOrderAndRepeatOneOnlyShowsCurrent() {
    assertEquals(
      listOf(0, 1, 2),
      upcomingQueueOrder(
        order = intArrayOf(2, 0, 1),
        count = 3,
        currentIndex = 0,
        repeatMode = Player.REPEAT_MODE_ALL,
      ),
    )
    assertEquals(
      listOf(0),
      upcomingQueueOrder(
        order = intArrayOf(2, 0, 1),
        count = 3,
        currentIndex = 0,
        repeatMode = Player.REPEAT_MODE_ONE,
      ),
    )
  }

  @Test
  fun malformedOrderFallsBackToIdentityUpcomingList() {
    assertEquals(
      listOf(1, 2),
      upcomingQueueOrder(
        order = intArrayOf(0, 0, 2),
        count = 3,
        currentIndex = 1,
        repeatMode = Player.REPEAT_MODE_OFF,
      ),
    )
  }
}
