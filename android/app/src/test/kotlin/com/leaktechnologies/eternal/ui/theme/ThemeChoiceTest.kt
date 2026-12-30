package com.leaktechnologies.eternal.ui.theme

import org.junit.Assert.assertEquals
import org.junit.Test

class ThemeChoiceTest {
  @Test
  fun storedIdentifiersResolve() {
    assertEquals(ThemeChoice.EternalLight, ThemeChoice.from("eternal-light"))
    assertEquals(ThemeChoice.EternalDark, ThemeChoice.from("eternal-dark"))
    assertEquals(ThemeChoice.from("catppuccin-mocha").id, "catppuccin-mocha")
    assertEquals(ThemeChoice.from("rose-pine-dawn").id, "rose-pine-dawn")
    assertEquals(ThemeChoice.from("github-light-default").id, "github-light-default")
  }

  @Test
  fun theCatalogueContainsJunaThemes() {
    assertEquals(65, ThemeChoice.entries.size)
    assertEquals(60, ThemeChoice.entries.count { it.id != "eternal-light" && it.id != "eternal-dark" && it.id != "millennium" && it.id != "gruvbox" && it.id != "solarized-light" })
  }

  @Test
  fun absentOrUnknownIdentifiersKeepTheDarkDefault() {
    assertEquals(ThemeChoice.EternalDark, ThemeChoice.from(null))
    assertEquals(ThemeChoice.EternalDark, ThemeChoice.from(""))
    assertEquals("millennium", ThemeChoice.from("millennium").id)
  }
}
