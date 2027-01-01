package com.leaktechnologies.eternal.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/**
 * Eternal's light and dark palettes share the logo's teal control roles.
 *
 * The complete surface-container set is supplied deliberately. Material's
 * baseline scheme fills any omitted role with the default lavender family,
 * which makes dialogs, chips and raised surfaces drift away from the selected
 * appearance.
 */
private val EternalColors =
  lightColorScheme(
    primary = Color(0xFF007C72),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFB8F2E9),
    onPrimaryContainer = Color(0xFF003731),
    inversePrimary = Color(0xFF54DBCB),
    secondary = EternalSecondaryInk,
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFD5ECE7),
    onSecondaryContainer = Color(0xFF102823),
    tertiary = Color(0xFF4D635D),
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFCFE8E2),
    onTertiaryContainer = Color(0xFF09201B),
    background = EternalBackground,
    onBackground = EternalInk,
    surface = EternalCanvas,
    onSurface = EternalInk,
    surfaceVariant = SurfaceVariant,
    onSurfaceVariant = EternalSecondaryInk,
    surfaceTint = Color(0xFF007C72),
    inverseSurface = Color(0xFF2E3132),
    inverseOnSurface = Color(0xFFF0F1F1),
    error = ErrorInk,
    onError = Color.White,
    errorContainer = Color(0xFFFFDAD6),
    onErrorContainer = Color(0xFF410002),
    outline = EternalDivider,
    outlineVariant = Color(0xFFD3D9D7),
    scrim = Color.Black,
    surfaceBright = Color(0xFFFFFFFF),
    surfaceDim = Color(0xFFDDE2E0),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFF7FAF9),
    surfaceContainer = Color(0xFFF1F5F3),
    surfaceContainerHigh = Color(0xFFEBF0EE),
    surfaceContainerHighest = Color(0xFFE5EAE8),
  )

private val EternalDarkColors =
  darkColorScheme(
    primary = Color(0xFF54DBCB),
    onPrimary = Color(0xFF003731),
    primaryContainer = Color(0xFF0B4A43),
    onPrimaryContainer = Color(0xFFC8FFF6),
    inversePrimary = Color(0xFF007C72),
    secondary = Color(0xFFB7C0C6),
    onSecondary = Color(0xFF1D252A),
    secondaryContainer = Color(0xFF0B4A43),
    onSecondaryContainer = Color(0xFFC8FFF6),
    tertiary = Color(0xFF54DBCB),
    onTertiary = Color(0xFF003731),
    tertiaryContainer = Color(0xFF0B4A43),
    onTertiaryContainer = Color(0xFFC8FFF6),
    background = Color(0xFF101416),
    onBackground = Color(0xFFE3E6E8),
    surface = Color(0xFF171B1E),
    onSurface = Color(0xFFE3E6E8),
    surfaceVariant = Color(0xFF242A2E),
    onSurfaceVariant = Color(0xFFB7C0C6),
    surfaceTint = Color(0xFF54DBCB),
    inverseSurface = Color(0xFFE3E6E8),
    inverseOnSurface = Color(0xFF2E3132),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF93000A),
    onErrorContainer = Color(0xFFFFDAD6),
    outline = Color(0xFF3C444A),
    outlineVariant = Color(0xFF2A3236),
    scrim = Color.Black,
    surfaceBright = Color(0xFF363C3F),
    surfaceDim = Color(0xFF101416),
    surfaceContainerLowest = Color(0xFF0B0F11),
    surfaceContainerLow = Color(0xFF151B1E),
    surfaceContainer = Color(0xFF1B2225),
    surfaceContainerHigh = Color(0xFF242C30),
    surfaceContainerHighest = Color(0xFF2E373B),
  )

private val CatppuccinMochaColors =
  darkColorScheme(
    primary = Color(0xFFCBA6F7),
    onPrimary = Color(0xFF1E1E2E),
    primaryContainer = Color(0xFF45475A),
    onPrimaryContainer = Color(0xFFCDD6F4),
    inversePrimary = Color(0xFF8839EF),
    secondary = Color(0xFFBAC2DE),
    onSecondary = Color(0xFF1E1E2E),
    secondaryContainer = Color(0xFF313244),
    onSecondaryContainer = Color(0xFFCDD6F4),
    tertiary = Color(0xFF94E2D5),
    onTertiary = Color(0xFF1E1E2E),
    tertiaryContainer = Color(0xFF313244),
    onTertiaryContainer = Color(0xFF94E2D5),
    background = Color(0xFF1E1E2E),
    onBackground = Color(0xFFCDD6F4),
    surface = Color(0xFF1E1E2E),
    onSurface = Color(0xFFCDD6F4),
    surfaceVariant = Color(0xFF313244),
    onSurfaceVariant = Color(0xFFA6ADC8),
    surfaceTint = Color(0xFFCBA6F7),
    inverseSurface = Color(0xFFCDD6F4),
    inverseOnSurface = Color(0xFF1E1E2E),
    error = Color(0xFFF38BA8),
    onError = Color(0xFF1E1E2E),
    errorContainer = Color(0xFF4A2C3A),
    onErrorContainer = Color(0xFFF5C2E7),
    outline = Color(0xFF6C7086),
    outlineVariant = Color(0xFF45475A),
    scrim = Color.Black,
    surfaceBright = Color(0xFF45475A),
    surfaceDim = Color(0xFF11111B),
    surfaceContainerLowest = Color(0xFF11111B),
    surfaceContainerLow = Color(0xFF181825),
    surfaceContainer = Color(0xFF1E1E2E),
    surfaceContainerHigh = Color(0xFF313244),
    surfaceContainerHighest = Color(0xFF45475A),
  )

private fun palettedTheme(
  primary: Color,
  primaryContainer: Color,
  onPrimaryContainer: Color,
  secondary: Color,
  background: Color,
  surface: Color,
  onSurface: Color,
  surfaceVariant: Color,
  onSurfaceVariant: Color,
  outline: Color,
  error: Color,
  tertiary: Color,
  dark: Boolean,
): ColorScheme {
  val base = if (dark) darkColorScheme() else lightColorScheme()
  return base.copy(
    primary = primary,
    onPrimary = background,
    primaryContainer = primaryContainer,
    onPrimaryContainer = onPrimaryContainer,
    secondary = secondary,
    onSecondary = background,
    secondaryContainer = surfaceVariant,
    onSecondaryContainer = onSurface,
    tertiary = tertiary,
    onTertiary = background,
    tertiaryContainer = surfaceVariant,
    onTertiaryContainer = tertiary,
    background = background,
    onBackground = onSurface,
    surface = surface,
    onSurface = onSurface,
    surfaceVariant = surfaceVariant,
    onSurfaceVariant = onSurfaceVariant,
    surfaceTint = primary,
    inverseSurface = onSurface,
    inverseOnSurface = background,
    error = error,
    onError = background,
    errorContainer = surfaceVariant,
    onErrorContainer = onSurface,
    outline = outline,
    outlineVariant = surfaceVariant,
    scrim = Color.Black,
    surfaceBright = surfaceVariant,
    surfaceDim = background,
    surfaceContainerLowest = background,
    surfaceContainerLow = background,
    surfaceContainer = surface,
    surfaceContainerHigh = surfaceVariant,
    surfaceContainerHighest = surfaceVariant,
  )
}

private val NordColors = palettedTheme(
  primary = Color(0xFF88C0D0),
  primaryContainer = Color(0xFF434C5E),
  onPrimaryContainer = Color(0xFFECEFF4),
  secondary = Color(0xFFD8DEE9),
  background = Color(0xFF2E3440),
  surface = Color(0xFF2E3440),
  onSurface = Color(0xFFECEFF4),
  surfaceVariant = Color(0xFF3B4252),
  onSurfaceVariant = Color(0xFFD8DEE9),
  outline = Color(0xFF4C566A),
  error = Color(0xFFBF616A),
  tertiary = Color(0xFFA3BE8C),
  dark = true,
)

private val TokyoNightColors = palettedTheme(
  primary = Color(0xFF7AA2F7),
  primaryContainer = Color(0xFF292E42),
  onPrimaryContainer = Color(0xFFC0CAF5),
  secondary = Color(0xFFBB9AF7),
  background = Color(0xFF1A1B26),
  surface = Color(0xFF1A1B26),
  onSurface = Color(0xFFC0CAF5),
  surfaceVariant = Color(0xFF292E42),
  onSurfaceVariant = Color(0xFFA9B1D6),
  outline = Color(0xFF565F89),
  error = Color(0xFFF7768E),
  tertiary = Color(0xFF7DCFFF),
  dark = true,
)

private val DraculaColors = palettedTheme(
  primary = Color(0xFFBD93F9),
  primaryContainer = Color(0xFF44475A),
  onPrimaryContainer = Color(0xFFF8F8F2),
  secondary = Color(0xFFFF79C6),
  background = Color(0xFF282A36),
  surface = Color(0xFF282A36),
  onSurface = Color(0xFFF8F8F2),
  surfaceVariant = Color(0xFF44475A),
  onSurfaceVariant = Color(0xFFF8F8F2),
  outline = Color(0xFF6272A4),
  error = Color(0xFFFF5555),
  tertiary = Color(0xFF8BE9FD),
  dark = true,
)

private val GruvboxColors = palettedTheme(
  primary = Color(0xFFFABD2F),
  primaryContainer = Color(0xFF3C3836),
  onPrimaryContainer = Color(0xFFEBDBB2),
  secondary = Color(0xFF8EC07C),
  background = Color(0xFF282828),
  surface = Color(0xFF282828),
  onSurface = Color(0xFFEBDBB2),
  surfaceVariant = Color(0xFF3C3836),
  onSurfaceVariant = Color(0xFFD5C4A1),
  outline = Color(0xFF665C54),
  error = Color(0xFFFB4934),
  tertiary = Color(0xFF83A598),
  dark = true,
)

private val SolarizedLightColors = palettedTheme(
  primary = Color(0xFF268BD2),
  primaryContainer = Color(0xFFEEE8D5),
  onPrimaryContainer = Color(0xFF073642),
  secondary = Color(0xFF2AA198),
  background = Color(0xFFFDF6E3),
  surface = Color(0xFFFDF6E3),
  onSurface = Color(0xFF073642),
  surfaceVariant = Color(0xFFEEE8D5),
  onSurfaceVariant = Color(0xFF586E75),
  outline = Color(0xFF93A1A1),
  error = Color(0xFFDC322F),
  tertiary = Color(0xFF6C71C4),
  dark = false,
)

private fun schemeFromPalette(theme: ThemeChoice): ColorScheme? {
  val palette = ThemeCatalog.forId(theme.id) ?: return null
  val base = if (palette.isDark) darkColorScheme() else lightColorScheme()
  return base.copy(
    primary = palette.color("accent"),
    onPrimary = palette.color("accent_ink"),
    primaryContainer = palette.color("sidebar_selection"),
    onPrimaryContainer = palette.color("ink"),
    secondary = palette.color("lcd_wordmark"),
    onSecondary = palette.color("canvas"),
    secondaryContainer = palette.color("chrome"),
    onSecondaryContainer = palette.color("ink"),
    tertiary = palette.color("success_ink"),
    onTertiary = palette.color("canvas"),
    tertiaryContainer = palette.color("chrome_top"),
    onTertiaryContainer = palette.color("ink"),
    background = palette.color("canvas"),
    onBackground = palette.color("ink"),
    surface = palette.color("sidebar"),
    onSurface = palette.color("ink"),
    surfaceVariant = palette.color("chrome"),
    onSurfaceVariant = palette.color("secondary_ink"),
    surfaceTint = palette.color("accent"),
    inverseSurface = palette.color("ink"),
    inverseOnSurface = palette.color("canvas"),
    error = palette.color("danger_ink"),
    onError = palette.color("accent_ink"),
    errorContainer = palette.color("caution_background"),
    onErrorContainer = palette.color("caution_ink"),
    outline = palette.color("divider"),
    outlineVariant = palette.color("divider"),
    scrim = Color.Black,
    surfaceBright = palette.color("chrome_top"),
    surfaceDim = palette.color("canvas"),
    surfaceContainerLowest = palette.color("canvas"),
    surfaceContainerLow = palette.color("navigation"),
    surfaceContainer = palette.color("sidebar"),
    surfaceContainerHigh = palette.color("chrome"),
    surfaceContainerHighest = palette.color("chrome_top"),
  )
}

private fun rawSchemeFor(theme: ThemeChoice): ColorScheme = when (theme.id) {
  "catppuccin-mocha" -> CatppuccinMochaColors
  "nord" -> NordColors
  "tokyo-night" -> TokyoNightColors
  "dracula" -> DraculaColors
  "gruvbox" -> GruvboxColors
  "solarized-light" -> SolarizedLightColors
  "eternal-light" -> EternalColors
  "eternal-dark" -> EternalDarkColors
  else -> schemeFromPalette(theme) ?: EternalDarkColors
}

private val accessibleSchemes: Map<String, ColorScheme> by lazy {
  ThemeChoice.entries.associate { theme ->
    theme.id to AccessibleTheme.normalizeScheme(rawSchemeFor(theme))
  }
}

private fun schemeFor(theme: ThemeChoice): ColorScheme =
  accessibleSchemes[theme.id] ?: AccessibleTheme.normalizeScheme(EternalDarkColors)

internal fun accessibleSchemeFor(theme: ThemeChoice): ColorScheme = schemeFor(theme)

/** Five representative swatches for the compact theme picker. */
internal fun themePreviewColors(theme: ThemeChoice): List<Color> {
  val scheme = schemeFor(theme)
  return listOf(scheme.background, scheme.surfaceVariant, scheme.primary, scheme.secondary, scheme.tertiary)
}

@Composable
fun EternalTheme(
  fontChoice: FontChoice = FontChoice.Default,
  theme: ThemeChoice = ThemeChoice.EternalDark,
  content: @Composable () -> Unit,
) {
  MaterialTheme(
    colorScheme = schemeFor(theme),
    typography = eternalTypography(fontChoice.family),
    content = content,
  )
}
