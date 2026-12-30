package com.leaktechnologies.eternal.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PerformerPaletteTest {
  private val fourteen = listOf(
    "karina", "giselle", "winter", "ningning",
    "sakura", "chaewon", "yunjin", "kazuha", "eunchae",
    "yunah", "minju", "moka", "wonhee", "iroha",
  )

  @Test fun fourteenPerformersGetDistinctColours() {
    val assigned = PerformerPalette.assign(fourteen, darkTheme = true)
    assertEquals(14, assigned.size)
    assertEquals(14, assigned.values.map { it.color.value }.toSet().size)
  }

  @Test fun assignmentIsStableForTheSameInput() {
    val first = PerformerPalette.assign(fourteen, darkTheme = true)
    val second = PerformerPalette.assign(fourteen, darkTheme = true)
    assertEquals(first.keys.toList(), second.keys.toList())
    assertEquals(
      first.mapValues { it.value.color.value },
      second.mapValues { it.value.color.value },
    )
  }

  @Test fun lightAndDarkThemesUseDifferentTones() {
    val dark = PerformerPalette.assign(listOf("karina"), darkTheme = true).getValue("karina")
    val light = PerformerPalette.assign(listOf("karina"), darkTheme = false).getValue("karina")
    assertNotEquals(dark.color.value, light.color.value)
  }

  @Test fun namesProduceUsefulInitials() {
    assertEquals("LS", PerformerPalette.initials("LE SSERAFIM"))
    assertEquals("NY", PerformerPalette.initials("Ning Yizhuo"))
    assertEquals("KA", PerformerPalette.initials("Karina"))
  }

  @Test fun paletteMeetsTextContrastOnBothThemeBackgrounds() {
    val twenty = (1..20).map { "performer-$it" }
    val dark = PerformerPalette.assign(twenty, darkTheme = true)
    val light = PerformerPalette.assign(twenty, darkTheme = false)
    val darkBackground = Color(0xFF101416)
    val lightBackground = Color(0xFFF7FAF9)
    dark.values.forEach { color ->
      assertTrue(
        "dark contrast ${color.name}",
        contrast(color.color, darkBackground) >= 4.5f,
      )
    }
    light.values.forEach { color ->
      assertTrue(
        "light contrast ${color.name}",
        contrast(color.color, lightBackground) >= 4.5f,
      )
    }
  }

  @Test fun activeVariantIsDistinctAndReadableOnBothThemes() {
    val twenty = (1..20).map { "performer-$it" }
    val dark = PerformerPalette.assign(twenty, darkTheme = true)
    val light = PerformerPalette.assign(twenty, darkTheme = false)
    val darkBackground = Color(0xFF101416)
    val lightBackground = Color(0xFFF7FAF9)
    dark.values.forEach { color ->
      assertNotEquals(color.color.value, color.activeColor.value)
      assertTrue(
        "dark active contrast ${color.name}",
        contrast(color.activeColor, darkBackground) >= 4.5f,
      )
    }
    light.values.forEach { color ->
      assertNotEquals(color.color.value, color.activeColor.value)
      assertTrue(
        "light active contrast ${color.name}",
        contrast(color.activeColor, lightBackground) >= 4.5f,
      )
    }
  }

  private fun contrast(foreground: Color, background: Color): Float {
    val lighter = maxOf(foreground.luminance(), background.luminance())
    val darker = minOf(foreground.luminance(), background.luminance())
    return (lighter + 0.05f) / (darker + 0.05f)
  }

  @Test fun identityIsThePerformerIdNotTheDisplayName() {
    val assigned = PerformerPalette.assign(
      listOf("v1", "v2"),
      names = mapOf("v1" to "Karina", "v2" to "Giselle"),
      darkTheme = true,
    )
    assertEquals("Karina", assigned.getValue("v1").name)
    assertEquals("Giselle", assigned.getValue("v2").name)
    assertTrue(assigned.getValue("v1").initials.isNotBlank())
  }
}
