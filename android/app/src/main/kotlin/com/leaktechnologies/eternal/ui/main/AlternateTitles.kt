package com.leaktechnologies.eternal.ui.main

import androidx.compose.runtime.compositionLocalOf
import com.leaktechnologies.eternal.data.AlternateTitleMode
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.TitleAlias
import java.text.Normalizer
import java.util.Locale

internal val LocalAlternateTitleMode = compositionLocalOf { AlternateTitleMode.Off }

/**
 * Arabic search folding: remove harakat/tatweel and collapse common alef/yeh
 * variants. Display text is never rewritten; this is only for matching.
 */
internal fun arabicSearchFold(value: String): String {
  val normalized = Normalizer.normalize(value.trim(), Normalizer.Form.NFKD)
    .replace(Regex("\\p{M}+"), "")
    .replace("\u0640", "")
    .lowercase(Locale.ROOT)
  return buildString(normalized.length) {
    for (character in normalized) {
      append(
        when (character) {
          '\u0622', '\u0623', '\u0625', '\u0671' -> '\u0627'
          '\u0649' -> '\u064a'
          '\u0629' -> '\u0647'
          else -> character
        },
      )
    }
  }
}

internal fun alternateTitleFor(
  track: CatalogTrack,
  preferredLanguage: String = Locale.getDefault().language,
): TitleAlias? {
  val aliases = track.alternateTitles.filter { it.title.isNotBlank() }
  if (aliases.isEmpty()) return null
  val preferred = preferredLanguage.trim().lowercase(Locale.ROOT)
  val sameLanguage = aliases.filter {
    it.language.equals(preferred, ignoreCase = true) ||
      it.language.lowercase(Locale.ROOT).startsWith("$preferred-")
  }
  val pool = sameLanguage.ifEmpty { aliases }
  return pool.firstOrNull { it.kind.equals("translation", ignoreCase = true) }
    ?: pool.firstOrNull { it.kind.equals("romanization", ignoreCase = true) }
    ?: pool.first()
}

internal fun trackDisplayTitle(track: CatalogTrack, mode: AlternateTitleMode): String =
  if (mode == AlternateTitleMode.Primary) {
    alternateTitleFor(track)?.title ?: track.title
  } else {
    track.title
  }

/** Secondary alternate-title line for detail/player surfaces, if enabled. */
internal fun trackAlternateTitle(track: CatalogTrack, mode: AlternateTitleMode): String? =
  when (mode) {
    AlternateTitleMode.Off -> null
    AlternateTitleMode.Details -> alternateTitleFor(track)?.title
      ?.takeIf { !it.equals(track.title, ignoreCase = true) }
    AlternateTitleMode.Primary -> track.title
      .takeIf { it.isNotBlank() && !it.equals(trackDisplayTitle(track, mode), ignoreCase = true) }
  }

internal fun trackSearchValues(track: CatalogTrack): List<String> =
  listOf(track.title, track.artist, track.album, track.albumArtist) +
    artistNames(track) + displayArtistNames(track) +
    track.artistCredits.credits.flatMap { listOf(it.name, it.creditedName) } +
    track.albumArtistCredits.credits.flatMap { listOf(it.name, it.creditedName) } +
    track.alternateTitles.map { it.title }
