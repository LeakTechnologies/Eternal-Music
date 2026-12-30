package com.leaktechnologies.eternal.tv

import org.junit.Assert.assertEquals
import org.junit.Test

class LavaFrameScheduleTest {
  private fun renderedFrames(
    refreshHz: Int,
    targetFps: Int,
    frameCount: Int,
    jitterNanos: Long = 0L,
  ): List<Int> {
    val schedule = LavaFrameSchedule()
    val step = 1_000_000_000L / refreshHz
    val rendered = mutableListOf<Int>()
    for (index in 0 until frameCount) {
      val jitter = if (index % 2 == 0) jitterNanos else -jitterNanos
      if (schedule.shouldRender(index * step + jitter, targetFps)) rendered += index
    }
    return rendered
  }

  @Test
  fun sixtyTargetRendersEveryFrameOnSixtyHertz() {
    val frames = renderedFrames(60, 60, 120)
    assertEquals(120, frames.size)
  }

  @Test
  fun sixtyTargetRendersEveryOtherFrameOnOneTwentyHertz() {
    val frames = renderedFrames(120, 60, 120)
    assertEquals((0 until 120 step 2).toList(), frames)
  }

  @Test
  fun thirtyTargetRendersEveryOtherFrameOnSixtyHertz() {
    val frames = renderedFrames(60, 30, 120)
    assertEquals((0 until 120 step 2).toList(), frames)
  }

  @Test
  fun thirtyTargetRendersEveryFourthFrameOnOneTwentyHertz() {
    val frames = renderedFrames(120, 30, 120)
    assertEquals((0 until 120 step 4).toList(), frames)
  }

  @Test
  fun smallVsyncJitterDoesNotDropEveryOtherFrame() {
    val frames = renderedFrames(60, 60, 120, jitterNanos = 500_000L)
    assertEquals(120, frames.size)
  }

  @Test
  fun changingTargetResetsTheCadence() {
    val schedule = LavaFrameSchedule()
    val step = 1_000_000_000L / 60
    var rendered = 0
    for (index in 0 until 10) {
      if (schedule.shouldRender(index * step, 60)) rendered++
    }
    assertEquals(10, rendered)
    assert(schedule.shouldRender(10 * step, 30))
    assert(!schedule.shouldRender(11 * step, 30))
    assert(schedule.shouldRender(12 * step, 30))
  }
}
