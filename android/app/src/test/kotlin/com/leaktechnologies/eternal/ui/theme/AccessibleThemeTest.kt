package com.leaktechnologies.eternal.ui.theme

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AccessibleThemeTest {
  private val pairs = listOf(
    "ink" to "canvas",
    "ink" to "sidebar",
    "ink" to "chrome",
    "ink" to "chrome_top",
    "ink" to "navigation",
    "ink" to "stripe",
    "ink" to "sidebar_selection",
    "ink" to "player_bar_top",
    "ink" to "player_bar_bottom",
    "secondary_ink" to "canvas",
    "secondary_ink" to "sidebar",
    "secondary_ink" to "chrome_top",
    "secondary_ink" to "sidebar_selection",
    "secondary_ink" to "player_bar_top",
    "secondary_ink" to "player_bar_bottom",
    "muted_ink" to "canvas",
    "muted_ink" to "sidebar",
    "muted_ink" to "chrome_top",
    "muted_ink" to "navigation",
    "muted_ink" to "stripe",
    "muted_ink" to "sidebar_selection",
    "muted_ink" to "player_bar_top",
    "muted_ink" to "player_bar_bottom",
    "caption_ink" to "canvas",
    "caption_ink" to "sidebar",
    "caption_ink" to "chrome_top",
    "caption_ink" to "sidebar_selection",
    "caption_ink" to "player_bar_top",
    "caption_ink" to "player_bar_bottom",
    "accent" to "canvas",
    "accent" to "sidebar",
    "accent" to "chrome_top",
    "accent" to "navigation",
    "accent" to "player_bar_top",
    "accent_ink" to "accent",
    "selection_ink" to "selection",
    "status_ink" to "status",
    "lcd_wordmark" to "lcd_top",
    "lcd_wordmark" to "lcd_bottom",
    "caution_ink" to "caution_background",
    "caution_ink" to "caution_hover",
    "caution_ink" to "caution_pressed",
    "success_ink" to "canvas",
    "success_ink" to "sidebar",
    "success_ink" to "chrome_top",
    "success_ink" to "status",
    "danger_ink" to "canvas",
    "danger_ink" to "sidebar",
    "danger_ink" to "chrome_top",
    "danger_ink" to "status",
    "tooltip_ink" to "tooltip_background",
  )

  @Test fun catalogueHasAllJunaThemes() {
    assertEquals(65, ThemeCatalog.all.size)
  }

  @Test fun everyThemeMeetsWcagAaOnEveryDesktopAndMobileTextPair() {
    for (theme in ThemeCatalog.all) {
      for ((foreground, background) in pairs) {
        val ratio = AccessibleTheme.contrastRatio(theme.color(foreground), theme.color(background))
        assertTrue(
          "${theme.id}: $foreground on $background is $ratio:1",
          ratio >= AccessibleTheme.AA_NORMAL,
        )
      }
    }
  }

  @Test fun surfaceIdentityIsPreservedAndRawRolesStayAvailable() {
    val surfaces = listOf(
      "canvas", "sidebar", "chrome", "chrome_top", "navigation",
      "stripe", "sidebar_selection", "player_bar_top", "player_bar_bottom",
    )
    for (theme in ThemeCatalog.all) {
      for (role in surfaces) {
        assertEquals("${theme.id}: $role surface changed", theme.rawColor(role), theme.color(role))
      }
    }
  }

  @Test fun everySelectableThemeSchemeKeepsTextPairsReadable() {
    for (theme in ThemeChoice.entries) {
      val scheme = accessibleSchemeFor(theme)
      val surfaces = listOf(
        scheme.background,
        scheme.surface,
        scheme.surfaceVariant,
        scheme.surfaceBright,
        scheme.surfaceDim,
        scheme.surfaceContainerLowest,
        scheme.surfaceContainerLow,
        scheme.surfaceContainer,
        scheme.surfaceContainerHigh,
        scheme.surfaceContainerHighest,
      )
      for (surface in surfaces) {
        for ((name, ink) in listOf(
          "onSurface" to scheme.onSurface,
          "onBackground" to scheme.onBackground,
          "onSurfaceVariant" to scheme.onSurfaceVariant,
          "primary" to scheme.primary,
          "secondary" to scheme.secondary,
          "tertiary" to scheme.tertiary,
          "error" to scheme.error,
        )) {
          val ratio = AccessibleTheme.contrastRatio(ink, surface)
          assertTrue(
            "${theme.id}: $name on surface is $ratio:1",
            ratio >= AccessibleTheme.AA_NORMAL,
          )
        }
      }
      for ((pair, foreground, background) in listOf(
        Triple("onPrimary", scheme.onPrimary, scheme.primary),
        Triple("onPrimaryContainer", scheme.onPrimaryContainer, scheme.primaryContainer),
        Triple("onSecondary", scheme.onSecondary, scheme.secondary),
        Triple("onSecondaryContainer", scheme.onSecondaryContainer, scheme.secondaryContainer),
        Triple("onTertiary", scheme.onTertiary, scheme.tertiary),
        Triple("onTertiaryContainer", scheme.onTertiaryContainer, scheme.tertiaryContainer),
        Triple("onError", scheme.onError, scheme.error),
        Triple("onErrorContainer", scheme.onErrorContainer, scheme.errorContainer),
        Triple("inverseOnSurface", scheme.inverseOnSurface, scheme.inverseSurface),
      )) {
        val ratio = AccessibleTheme.contrastRatio(foreground, background)
        assertTrue(
          "${theme.id}: $pair is $ratio:1",
          ratio >= AccessibleTheme.AA_NORMAL,
        )
      }
    }
  }

  @Test fun handcraftedMaterialSchemesKeepReadablePairs() {
    val light = AccessibleTheme.normalizeScheme(
      lightColorScheme(
        primary = Color(0xFF879496),
        onPrimary = Color.White,
        background = Color(0xFFFDF6E3),
        onBackground = Color(0xFFA0AAA7),
        surface = Color(0xFFFFFFFF),
        onSurface = Color(0xFFB0B8B5),
        surfaceVariant = Color(0xFFEEE8D5),
        onSurfaceVariant = Color(0xFFC0C6C2),
        secondary = Color(0xFFD0B080),
        onSecondary = Color.White,
        error = Color(0xFFFF8888),
        onError = Color.White,
      ),
    )
    val dark = AccessibleTheme.normalizeScheme(
      darkColorScheme(
        primary = Color(0xFF203040),
        onPrimary = Color.Black,
        background = Color(0xFF101416),
        onBackground = Color(0xFF30363A),
        surface = Color(0xFF171B1E),
        onSurface = Color(0xFF252A2E),
        surfaceVariant = Color(0xFF242A2E),
        onSurfaceVariant = Color(0xFF2E3438),
        secondary = Color(0xFF28303A),
        onSecondary = Color.Black,
        error = Color(0xFF301010),
        onError = Color.Black,
      ),
    )
    for (scheme in listOf(light, dark)) {
      val surfaces = listOf(
        scheme.background, scheme.surface, scheme.surfaceVariant,
        scheme.surfaceBright, scheme.surfaceDim,
        scheme.surfaceContainerLowest, scheme.surfaceContainerLow,
        scheme.surfaceContainer, scheme.surfaceContainerHigh,
        scheme.surfaceContainerHighest,
      )
      for (background in surfaces) {
        assertTrue(AccessibleTheme.contrastRatio(scheme.onSurface, background) >= AccessibleTheme.AA_NORMAL)
        assertTrue(AccessibleTheme.contrastRatio(scheme.onBackground, background) >= AccessibleTheme.AA_NORMAL)
        assertTrue(AccessibleTheme.contrastRatio(scheme.onSurfaceVariant, background) >= AccessibleTheme.AA_NORMAL)
        assertTrue(AccessibleTheme.contrastRatio(scheme.primary, background) >= AccessibleTheme.AA_NORMAL)
      }
      assertTrue(AccessibleTheme.contrastRatio(scheme.onPrimary, scheme.primary) >= AccessibleTheme.AA_NORMAL)
      assertTrue(AccessibleTheme.contrastRatio(scheme.onSecondary, scheme.secondary) >= AccessibleTheme.AA_NORMAL)
      assertTrue(AccessibleTheme.contrastRatio(scheme.onError, scheme.error) >= AccessibleTheme.AA_NORMAL)
    }
  }
}
