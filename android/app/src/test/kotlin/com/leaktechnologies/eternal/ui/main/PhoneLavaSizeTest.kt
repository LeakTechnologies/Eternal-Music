package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PhoneLavaSizeTest {
  @Test
  fun portraitPhoneKeepsLongEdgeBudgetAndMatchesAspect() {
    val (width, height) = phoneLavaRenderSize(1440, 3120, 960)
    assertEquals(960, height)
    assertEquals(443, width)
    assertEquals(0.461f, width.toFloat() / height.toFloat(), 0.01f)
  }

  @Test
  fun landscapeAndMiniPlayerUseTheSameBudget() {
    val landscape = phoneLavaRenderSize(3120, 1440, 960)
    assertEquals(960 to 443, landscape)

    val mini = phoneLavaRenderSize(1440, 200, 960)
    assertEquals(960, mini.first)
    assertTrue(mini.second in 120..150)
  }

  @Test
  fun lowRamTierScalesDownPortraitToo() {
    val (width, height) = phoneLavaRenderSize(1440, 3120, 640)
    assertEquals(640, height)
    assertTrue(width in 290..300)
  }
}
