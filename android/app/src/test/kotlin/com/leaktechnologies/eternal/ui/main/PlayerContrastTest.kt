package com.leaktechnologies.eternal.ui.main

import androidx.compose.ui.graphics.Color
import com.leaktechnologies.eternal.tv.subduedLavaTone
import com.leaktechnologies.eternal.ui.theme.ThemeCatalog
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerContrastTest {
  private val artworkTones = listOf(
    Color.White,
    Color(0xFFFFF4C2),
    Color(0xFFFFD43B),
    Color(0xFFFF6B6B),
    Color(0xFFDA77F2),
    Color(0xFF22B8CF),
    Color(0xFF1F3A93),
    Color(0xFF101416),
    Color.Black,
  )

  @Test fun playerSurfaceAndInkKeepHighContrastOnLightAndDarkThemes() {
    for (fallback in listOf(Color(0xFF101416), Color(0xFFF2F4F5))) {
      for (swatch in artworkTones) {
        val surface = playerSurface(swatch, fallback)
        assertTrue(
          "primary ink on ${Integer.toHexString(swatch.value.toLong().toInt())}",
          contrastRatio(playerInk(surface), surface) >= 7f,
        )
        assertTrue(
          "secondary ink on ${Integer.toHexString(swatch.value.toLong().toInt())}",
          contrastRatio(playerSecondaryInk(surface), surface) >= 4.5f,
        )
        val accent = readableAccent(swatch, surface, minimum = 5f)
        assertTrue("accent on player surface", contrastRatio(accent, surface) >= 5f)
      }
    }
  }

  @Test fun lavaScrimKeepsPlayerInkAtAaOverBrightArtworkTones() {
    for (fallback in listOf(Color(0xFF101416), Color(0xFFF2F4F5))) {
      val surface = playerSurface(Color.White, fallback)
      val ink = playerInk(surface)
      val alpha = playerLavaScrimAlpha(artworkTones, surface, ink)
      assertTrue("scrim alpha $alpha", alpha in 0f..1f)
      for (tone in artworkTones) {
        val field = subduedLavaTone(tone.blend(surface, 0f), surface)
        val composited = field.blend(surface, alpha)
        assertTrue(
          "lava tone after scrim $alpha is ${contrastRatio(ink, composited)}",
          contrastRatio(ink, composited) >= 4.5f,
        )
      }
    }
  }

  @Test fun everyThemeAccentHasReadableControlInk() {
    for (theme in ThemeCatalog.all) {
      val accent = theme.color("accent")
      assertTrue(
        "${theme.id} control ink",
        contrastRatio(controlInk(accent), accent) >= 4.5f,
      )
    }
  }
}
