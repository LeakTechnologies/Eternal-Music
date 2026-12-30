package com.leaktechnologies.eternal.ui.theme

/**
 * Stable appearance identifiers shared with the desktop build. The catalogue is
 * generated from the same Juna Terminal palettes the desktop and TV use.
 *
 * The default is Eternal Dark because the mobile surfaces have been dark since
 * the first stable slice. An absent stored value must keep that appearance.
 */
data class ThemeChoice(
  val id: String,
  val label: String,
  val isDark: Boolean,
) {
  companion object {
    val EternalLight = ThemeChoice("eternal-light", "Eternal Light", false)
    val EternalDark = ThemeChoice("eternal-dark", "Eternal Dark", true)

    val entries: List<ThemeChoice> = ThemeCatalog.all.map {
      ThemeChoice(it.id, it.label, it.isDark)
    }

    fun from(id: String?): ThemeChoice =
      entries.firstOrNull { it.id == id } ?: EternalDark
  }
}
