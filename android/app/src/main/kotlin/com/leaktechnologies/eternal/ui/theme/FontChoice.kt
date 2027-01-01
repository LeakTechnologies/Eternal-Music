package com.leaktechnologies.eternal.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import com.leaktechnologies.eternal.R

/**
 * The same embedded families the desktop offers. System fallback fonts are proprietary and are
 * not bundled on desktop either; Android's equivalent choice is the device's
 * System font.
 */
enum class FontChoice(val id: String, val label: String, val family: FontFamily) {
  Roboto(
    "roboto",
    "Roboto",
    FontFamily(
      Font(R.font.roboto_regular, FontWeight.Normal),
      Font(R.font.roboto_medium, FontWeight.Medium),
      Font(R.font.roboto_bold, FontWeight.Bold),
    ),
  ),
  InstrumentSans(
    "instrument-sans",
    "Instrument Sans",
    FontFamily(
      Font(R.font.instrument_sans_regular, FontWeight.Normal),
      Font(R.font.instrument_sans_medium, FontWeight.Medium),
      Font(R.font.instrument_sans_bold, FontWeight.Bold),
    ),
  ),
  PlusJakartaSans(
    "plus-jakarta-sans",
    "Plus Jakarta Sans",
    FontFamily(
      Font(R.font.plus_jakarta_sans_regular, FontWeight.Normal),
      Font(R.font.plus_jakarta_sans_medium, FontWeight.Medium),
      Font(R.font.plus_jakarta_sans_bold, FontWeight.Bold),
    ),
  ),
  Manrope(
    "manrope",
    "Manrope",
    FontFamily(
      Font(R.font.manrope_regular, FontWeight.Normal),
      Font(R.font.manrope_medium, FontWeight.Medium),
      Font(R.font.manrope_bold, FontWeight.Bold),
    ),
  ),
  Creato(
    "creto",
    "Creato Display",
    FontFamily(
      Font(R.font.creato_display_regular, FontWeight.Normal),
      Font(R.font.creato_display_medium, FontWeight.Medium),
      Font(R.font.creato_display_bold, FontWeight.Bold),
    ),
  ),
  Poppins(
    "poppins",
    "Poppins",
    FontFamily(
      Font(R.font.poppins_regular, FontWeight.Normal),
      Font(R.font.poppins_medium, FontWeight.Medium),
      Font(R.font.poppins_bold, FontWeight.Bold),
    ),
  ),
  IbmPlexSans(
    "ibm-plex-sans",
    "IBM Plex Sans",
    FontFamily(
      Font(R.font.ibm_plex_sans_regular, FontWeight.Normal),
      Font(R.font.ibm_plex_sans_medium, FontWeight.Medium),
      Font(R.font.ibm_plex_sans_bold, FontWeight.Bold),
    ),
  ),
  Inter(
    "inter",
    "Inter",
    FontFamily(
      Font(R.font.inter_regular, FontWeight.Normal),
      Font(R.font.inter_medium, FontWeight.Medium),
      Font(R.font.inter_bold, FontWeight.Bold),
    ),
  ),
  SourceSans3(
    "source-sans-3",
    "Source Sans 3",
    FontFamily(
      Font(R.font.source_sans_3_regular, FontWeight.Normal),
      Font(R.font.source_sans_3_medium, FontWeight.Medium),
      Font(R.font.source_sans_3_bold, FontWeight.Bold),
    ),
  ),
  IbmPlexMono(
    "ibm-plex-mono",
    "IBM Plex Mono",
    FontFamily(
      Font(R.font.ibm_plex_mono_regular, FontWeight.Normal),
      Font(R.font.ibm_plex_mono_medium, FontWeight.Medium),
      Font(R.font.ibm_plex_mono_bold, FontWeight.Bold),
    ),
  ),
  JetBrainsMono(
    "jetbrains-mono",
    "JetBrains Mono",
    FontFamily(
      Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
      Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
      Font(R.font.jetbrains_mono_bold, FontWeight.Bold),
    ),
  ),
  GeistMono(
    "geist-mono",
    "Geist Mono",
    FontFamily(
      Font(R.font.geist_mono_regular, FontWeight.Normal),
      Font(R.font.geist_mono_medium, FontWeight.Medium),
      Font(R.font.geist_mono_bold, FontWeight.Bold),
    ),
  ),
  IbmPlexSerif(
    "ibm-plex-serif",
    "IBM Plex Serif",
    FontFamily(
      Font(R.font.ibm_plex_serif_regular, FontWeight.Normal),
      Font(R.font.ibm_plex_serif_medium, FontWeight.Medium),
      Font(R.font.ibm_plex_serif_bold, FontWeight.Bold),
    ),
  ),
  System("system", "System", FontFamily.Default),
  ;

  companion object {
    /** Fresh installs and absent saved choices use Instrument Sans. */
    val Default: FontChoice = InstrumentSans
    fun from(id: String?): FontChoice = entries.firstOrNull { it.id == id } ?: Default
  }
}

val EternalWordmarkFamily = FontFamily(Font(R.font.michroma_regular, FontWeight.Normal))

/** Apply the chosen family to every Material text role, so no mixed faces leak in. */
fun eternalTypography(family: FontFamily): Typography {
  val base = Typography()
  return Typography(
    displayLarge = base.displayLarge.copy(fontFamily = family),
    displayMedium = base.displayMedium.copy(fontFamily = family),
    displaySmall = base.displaySmall.copy(fontFamily = family),
    headlineLarge = base.headlineLarge.copy(fontFamily = family),
    headlineMedium = base.headlineMedium.copy(fontFamily = family),
    headlineSmall = base.headlineSmall.copy(fontFamily = family),
    titleLarge = base.titleLarge.copy(fontFamily = family),
    titleMedium = base.titleMedium.copy(fontFamily = family),
    titleSmall = base.titleSmall.copy(fontFamily = family),
    bodyLarge = base.bodyLarge.copy(fontFamily = family),
    bodyMedium = base.bodyMedium.copy(fontFamily = family),
    bodySmall = base.bodySmall.copy(fontFamily = family),
    labelLarge = base.labelLarge.copy(fontFamily = family),
    labelMedium = base.labelMedium.copy(fontFamily = family),
    labelSmall = base.labelSmall.copy(fontFamily = family),
  )
}
