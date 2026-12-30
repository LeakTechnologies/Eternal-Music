package com.leaktechnologies.eternal.tv

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import org.junit.Assert.assertTrue
import org.junit.Test

class TvLavaColorTest {
  private val background = Color(0xFF101416)

  @Test
  fun whiteArtworkCannotProduceAWhiteField() {
    val tone = subduedLavaTone(Color.White, background)
    assertTrue("white became ${tone.luminance()}", tone.luminance() <= 0.35f)
  }

  @Test
  fun brightArtworkKeepsItsHue() {
    val amber = subduedLavaTone(Color(0xFFFFC400), background)
    assertTrue(amber.luminance() <= 0.35f)
    assertTrue("amber lost its warmth", amber.red > amber.blue)
  }

  @Test
  fun normalColoursAreBarelyTouched() {
    val blue = Color(0xFF2266CC)
    val tone = subduedLavaTone(blue, background)
    assertTrue(tone.blue > tone.red)
    assertTrue(tone.luminance() <= blue.luminance() + 0.01f)
  }
}
