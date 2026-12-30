package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerAwakeTest {
  @Test
  fun landscapeFullPlayerWhilePlayingKeepsScreenAwake() {
    assertTrue(
      shouldKeepPlayerAwake(
        fullPlayerVisible = true,
        landscape = true,
        playing = true,
        activityResumed = true,
      ),
    )
  }

  @Test
  fun everyReleaseConditionClearsTheHold() {
    assertFalse(
      "portrait must release",
      shouldKeepPlayerAwake(
        fullPlayerVisible = true,
        landscape = false,
        playing = true,
        activityResumed = true,
      ),
    )
    assertFalse(
      "paused playback must release",
      shouldKeepPlayerAwake(
        fullPlayerVisible = true,
        landscape = true,
        playing = false,
        activityResumed = true,
      ),
    )
    assertFalse(
      "minimized or closing player must release",
      shouldKeepPlayerAwake(
        fullPlayerVisible = false,
        landscape = true,
        playing = true,
        activityResumed = true,
      ),
    )
    assertFalse(
      "backgrounded activity must release",
      shouldKeepPlayerAwake(
        fullPlayerVisible = true,
        landscape = true,
        playing = true,
        activityResumed = false,
      ),
    )
  }

  @Test
  fun onlyTheAllTrueCombinationHolds() {
    val flags = listOf(false, true)
    for (visible in flags) {
      for (landscape in flags) {
        for (playing in flags) {
          for (resumed in flags) {
            val expected = visible && landscape && playing && resumed
            assertTrue(
              "visible=$visible landscape=$landscape playing=$playing resumed=$resumed",
              expected == shouldKeepPlayerAwake(visible, landscape, playing, resumed),
            )
          }
        }
      }
    }
  }
}
