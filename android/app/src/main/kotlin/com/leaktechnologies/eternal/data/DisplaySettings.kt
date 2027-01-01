package com.leaktechnologies.eternal.data

import android.content.Context

/** Local display choices shared by the phone and TV screens. */
class DisplaySettings(context: Context) {
  private val prefs = context.applicationContext
    .getSharedPreferences("display", Context.MODE_PRIVATE)

  /** Whether album metadata and player titles show the release year. Default: shown. */
  var showAlbumYear: Boolean
    get() = prefs.getBoolean(KEY_SHOW_ALBUM_YEAR, true)
    set(value) {
      prefs.edit().putBoolean(KEY_SHOW_ALBUM_YEAR, value).apply()
    }

  /**
   * Display billing for featured artists. Stored credit roles and raw tags are
   * never changed; the default canonical form is `feat.`.
   */
  var featureCreditStyle: String
    get() = prefs.getString(KEY_FEATURE_CREDIT_STYLE, "feat.") ?: "feat."
    set(value) {
      prefs.edit().putString(KEY_FEATURE_CREDIT_STYLE, value).apply()
    }

  /**
   * Sort and section artists by their name without a leading English article.
   * Display text is never rewritten. Default: enabled.
   */
  var ignoreLeadingArtistArticles: Boolean
    get() = prefs.getBoolean(KEY_IGNORE_LEADING_ARTIST_ARTICLES, true)
    set(value) {
      prefs.edit().putBoolean(KEY_IGNORE_LEADING_ARTIST_ARTICLES, value).apply()
    }

  /**
   * Use performer colours and the performer legend for annotated lyrics.
   * Disabling this keeps plain lyrics and the active-line cue. Default: enabled.
   */
  var colourCodedLyrics: Boolean
    get() = prefs.getBoolean(KEY_COLOUR_CODED_LYRICS, true)
    set(value) {
      prefs.edit().putBoolean(KEY_COLOUR_CODED_LYRICS, value).apply()
    }

  /**
   * Replace the animated lava field on player surfaces with the generated
   * Winter Frost field. Default: off so existing listeners keep the lava.
   */
  var winterFrost: Boolean
    get() = prefs.getBoolean(KEY_WINTER_FROST, false)
    set(value) {
      prefs.edit().putBoolean(KEY_WINTER_FROST, value).apply()
    }

  /** Whether the TV rail shows the desktop address next to the connection state.
   * The state is always visible; the address can be hidden for a cleaner panel.
   * Default: shown, because a TV is often the only screen near the listener.
   */
  var showDesktopAddress: Boolean
    get() = prefs.getBoolean(KEY_SHOW_DESKTOP_ADDRESS, true)
    set(value) {
      prefs.edit().putBoolean(KEY_SHOW_DESKTOP_ADDRESS, value).apply()
    }

  /**
   * Alternate-title presentation on phone/TV: off, in detail/player surfaces
   * only, or as the primary title. Default: off to keep dense layouts stable.
   */
  var alternateTitleMode: AlternateTitleMode
    get() = AlternateTitleMode.from(prefs.getString(KEY_ALTERNATE_TITLE_MODE, null))
    set(value) {
      prefs.edit().putString(KEY_ALTERNATE_TITLE_MODE, value.id).apply()
    }

  private companion object {
    const val KEY_SHOW_ALBUM_YEAR = "show-album-year"
    const val KEY_FEATURE_CREDIT_STYLE = "feature-credit-style"
    const val KEY_IGNORE_LEADING_ARTIST_ARTICLES = "ignore-leading-artist-articles"
    const val KEY_COLOUR_CODED_LYRICS = "colour-coded-lyrics"
    const val KEY_WINTER_FROST = "winter-frost"
    const val KEY_SHOW_DESKTOP_ADDRESS = "show-desktop-address"
    const val KEY_ALTERNATE_TITLE_MODE = "alternate-title-mode"
  }
}

enum class AlternateTitleMode(val id: String, val label: String) {
  Off("off", "Off"),
  Details("details", "Details only"),
  Primary("primary", "Primary title");

  companion object {
    fun from(id: String?): AlternateTitleMode = entries.firstOrNull { it.id == id } ?: Off
  }
}
