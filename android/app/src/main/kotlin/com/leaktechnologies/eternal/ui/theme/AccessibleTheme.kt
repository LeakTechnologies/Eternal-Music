package com.leaktechnologies.eternal.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import kotlin.math.pow

/**
 * Shared semantic-colour accessibility pass for the Android and Android TV
 * clients. Imported terminal palettes keep their surfaces; text and control
 * roles are mixed toward black or white only as far as needed to clear WCAG AA
 * on every surface where Compose paints them.
 */
internal object AccessibleTheme {
  const val AA_NORMAL = 4.5f
  private const val AA_HEADROOM = 4.6f
  private const val UI_COMPONENT = 3.0f

  private val textSurfaces = listOf(
    "canvas",
    "sidebar",
    "chrome",
    "chrome_top",
    "navigation",
    "stripe",
    "sidebar_selection",
    "player_bar_top",
    "player_bar_bottom",
  )

  private val accentSurfaces = listOf(
    "canvas",
    "sidebar",
    "chrome",
    "chrome_top",
    "navigation",
    "sidebar_selection",
    "player_bar_top",
    "player_bar_bottom",
  )

  private val statusSurfaces = listOf("canvas", "sidebar", "chrome_top", "status")

  fun normalize(roles: Map<String, Color>): Map<String, Color> {
    val result = roles.toMutableMap()
    fun color(role: String): Color = result[role] ?: Color.Black
    fun put(role: String, value: Color) {
      if (role in result) result[role] = value
    }

    val textBackgrounds = textSurfaces.map(::color)
    for (role in listOf("ink", "secondary_ink", "muted_ink", "caption_ink")) {
      put(role, fitForeground(color(role), textBackgrounds, AA_HEADROOM))
    }

    // Accent is also used as text/icon ink on window surfaces, so fit it
    // before deriving the ink that sits on the accent fill.
    val accentBackgrounds = accentSurfaces.map(::color)
    val accent = fitForeground(color("accent"), accentBackgrounds, AA_HEADROOM)
    put("accent", accent)
    put("accent_ink", fitForeground(color("accent_ink"), listOf(accent), AA_HEADROOM))
    put(
      "lcd_wordmark",
      fitForeground(color("lcd_wordmark"), listOf(color("lcd_top"), color("lcd_bottom")), AA_HEADROOM),
    )

    val pairs = listOf(
      "selection_ink" to listOf("selection"),
      "status_ink" to listOf("status"),
      "caution_ink" to listOf("caution_background", "caution_hover", "caution_pressed"),
      "success_ink" to statusSurfaces,
      "danger_ink" to statusSurfaces,
      "tooltip_ink" to listOf("tooltip_background"),
    )
    for ((role, backgrounds) in pairs) {
      put(role, fitForeground(color(role), backgrounds.map(::color), AA_HEADROOM))
    }
    return result
  }

  /** Keeps the handcrafted Material schemes while enforcing the same contrast contract. */
  fun normalizeScheme(scheme: ColorScheme): ColorScheme {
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
    val onSurface = fitForeground(scheme.onSurface, surfaces, AA_HEADROOM)
    val onBackground = fitForeground(scheme.onBackground, surfaces, AA_HEADROOM)
    val onSurfaceVariant = fitForeground(scheme.onSurfaceVariant, surfaces, AA_HEADROOM)
    val primary = fitForeground(scheme.primary, surfaces, AA_HEADROOM)
    val secondary = fitForeground(scheme.secondary, surfaces, AA_HEADROOM)
    val tertiary = fitForeground(scheme.tertiary, surfaces, AA_HEADROOM)
    val error = fitForeground(scheme.error, surfaces, AA_HEADROOM)
    val outline = fitForeground(scheme.outline, listOf(scheme.background, scheme.surface), UI_COMPONENT)
    return scheme.copy(
      primary = primary,
      onPrimary = fitForeground(scheme.onPrimary, listOf(primary), AA_HEADROOM),
      primaryContainer = scheme.primaryContainer,
      onPrimaryContainer = fitForeground(scheme.onPrimaryContainer, listOf(scheme.primaryContainer), AA_HEADROOM),
      secondary = secondary,
      onSecondary = fitForeground(scheme.onSecondary, listOf(secondary), AA_HEADROOM),
      onSecondaryContainer = fitForeground(scheme.onSecondaryContainer, listOf(scheme.secondaryContainer), AA_HEADROOM),
      tertiary = tertiary,
      onTertiary = fitForeground(scheme.onTertiary, listOf(tertiary), AA_HEADROOM),
      onTertiaryContainer = fitForeground(scheme.onTertiaryContainer, listOf(scheme.tertiaryContainer), AA_HEADROOM),
      error = error,
      onError = fitForeground(scheme.onError, listOf(error), AA_HEADROOM),
      onErrorContainer = fitForeground(scheme.onErrorContainer, listOf(scheme.errorContainer), AA_HEADROOM),
      background = scheme.background,
      onBackground = onBackground,
      surface = scheme.surface,
      onSurface = onSurface,
      surfaceVariant = scheme.surfaceVariant,
      onSurfaceVariant = onSurfaceVariant,
      inverseOnSurface = fitForeground(scheme.inverseOnSurface, listOf(scheme.inverseSurface), AA_HEADROOM),
      outline = outline,
    )
  }

  fun relativeLuminance(color: Color): Float {
    val red = linearChannel(color.red)
    val green = linearChannel(color.green)
    val blue = linearChannel(color.blue)
    return 0.2126f * red + 0.7152f * green + 0.0722f * blue
  }

  fun contrastRatio(left: Color, right: Color): Float {
    val a = relativeLuminance(left)
    val b = relativeLuminance(right)
    return (maxOf(a, b) + 0.05f) / (minOf(a, b) + 0.05f)
  }

  private fun linearChannel(value: Float): Float {
    val channel = value.coerceIn(0f, 1f)
    return if (channel <= 0.03928f) channel / 12.92f
    else ((channel + 0.055f) / 1.055f).pow(2.4f)
  }

  private fun fitForeground(
    foreground: Color,
    backgrounds: List<Color>,
    minRatio: Float,
  ): Color {
    if (backgrounds.isEmpty() || passesContrast(foreground, backgrounds, minRatio)) return foreground
    val dark = fitToward(foreground, Color.Black, backgrounds, minRatio)
    val light = fitToward(foreground, Color.White, backgrounds, minRatio)
    return when {
      dark != null && light != null -> if (dark.first <= light.first) dark.second else light.second
      dark != null -> dark.second
      light != null -> light.second
      else -> foreground
    }
  }

  private fun fitToward(
    foreground: Color,
    target: Color,
    backgrounds: List<Color>,
    minRatio: Float,
  ): Pair<Float, Color>? {
    val end = mix(foreground, target, 1f)
    if (!passesContrast(end, backgrounds, minRatio)) return null
    var low = 0f
    var high = 1f
    repeat(24) {
      val mid = (low + high) / 2f
      val candidate = mix(foreground, target, mid)
      if (passesContrast(candidate, backgrounds, minRatio)) high = mid else low = mid
    }
    return high to mix(foreground, target, high)
  }

  private fun passesContrast(foreground: Color, backgrounds: List<Color>, minRatio: Float): Boolean =
    backgrounds.all { contrastRatio(foreground, it) >= minRatio }

  private fun mix(from: Color, to: Color, amount: Float): Color =
    Color(
      red = from.red + (to.red - from.red) * amount,
      green = from.green + (to.green - from.green) * amount,
      blue = from.blue + (to.blue - from.blue) * amount,
      alpha = 1f,
    )
}
