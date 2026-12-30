package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import java.text.BreakIterator
import java.util.Locale

/** One alphabetical section in a sorted Songs list. */
internal data class SongSection(
  val key: String,
  val label: String,
  val rank: Int,
  val tracks: List<CatalogTrack>,
)

internal data class AlphabetRailKey(val key: String, val label: String)

/**
 * The rail has to stay hit-friendly and legible inside the list viewport. A
 * mixed library can otherwise produce 30+ one-letter rows, which forces the
 * labels down to an unreadable size. Dense rails therefore keep every script
 * entry but fold consecutive Latin letters into ranges; the range key points
 * at its first section, so tapping still jumps to the right place.
 */
private const val MaxRailKeys = 22

internal fun buildRailKeys(keys: List<AlphabetRailKey>): List<AlphabetRailKey> {
  if (keys.size <= MaxRailKeys) return keys

  val scriptCollapsed = mutableListOf<AlphabetRailKey>()
  var index = 0
  while (index < keys.size) {
    val prefix = when {
      keys[index].key.startsWith("G:") -> "G:"
      keys[index].key.startsWith("C:") -> "C:"
      else -> null
    }
    if (prefix == null) {
      scriptCollapsed += keys[index]
      index++
      continue
    }
    var end = index + 1
    while (end < keys.size && keys[end].key.startsWith(prefix)) end++
    val group = keys.subList(index, end)
    scriptCollapsed += if (group.size == 1) {
      group.single()
    } else {
      AlphabetRailKey(group.first().key, "${group.first().label}\u2013${group.last().label}")
    }
    index = end
  }
  if (scriptCollapsed.size <= MaxRailKeys) return scriptCollapsed

  val latin = scriptCollapsed.filter { it.key.startsWith("L:") }
  val otherCount = scriptCollapsed.size - latin.size
  if (latin.size <= 1 || otherCount >= MaxRailKeys) return scriptCollapsed

  val latinBudget = (MaxRailKeys - otherCount).coerceAtLeast(1)
  val chunkSize = (latin.size + latinBudget - 1) / latinBudget
  val latinGroups = latin.chunked(chunkSize).map { group ->
    if (group.size == 1) {
      group.single()
    } else {
      AlphabetRailKey(group.first().key, "${group.first().label}\u2013${group.last().label}")
    }
  }

  val result = mutableListOf<AlphabetRailKey>()
  var seenLatin = 0
  var groupIndex = 0
  for (key in scriptCollapsed) {
    if (!key.key.startsWith("L:")) {
      result += key
      continue
    }
    if (seenLatin % chunkSize == 0) {
      result += latinGroups[groupIndex]
      groupIndex++
    }
    seenLatin++
  }
  return result
}

/** One alphabetical section in any sorted library list or grid. */
internal data class AlphabetSection<T>(
  val key: String,
  val label: String,
  val rank: Int,
  val items: List<T>,
)

private val latinKey = Regex("^[a-z]$")

/**
 * The first user-perceived character, not the first UTF-16 code unit. This
 * keeps surrogate pairs, combining marks and emoji intact.
 */
private fun firstGrapheme(value: String): String {
  val iterator = BreakIterator.getCharacterInstance()
  iterator.setText(value)
  val end = iterator.next()
  return if (end > 0) value.substring(0, end) else value
}

/**
 * A stable section key for any sorted library label. Latin, Greek and Cyrillic
 * keep their own alphabets; kana, Han and Hangul are grouped into script
 * sections so a mixed library cannot produce an unusable rail. Anything that
 * is not a recognised letter is collected under #.
 */
internal fun songSectionKey(title: String): String {
  val trimmed = title.trim()
  if (trimmed.isEmpty()) return "#"
  val first = firstGrapheme(trimmed)
  val codePoint = first.codePointAt(0)
  return when (Character.UnicodeScript.of(codePoint)) {
    Character.UnicodeScript.LATIN -> {
      val base = catalogSortKey(first).take(1)
      if (latinKey.matches(base)) "L:${base.uppercase(Locale.ROOT)}" else "#"
    }
    Character.UnicodeScript.GREEK -> {
      if (Character.isLetter(codePoint)) {
        val letter = String(Character.toChars(Character.toUpperCase(codePoint)))
        "G:$letter"
      } else "#"
    }
    Character.UnicodeScript.CYRILLIC -> {
      if (Character.isLetter(codePoint)) {
        val letter = String(Character.toChars(Character.toUpperCase(codePoint)))
        "C:$letter"
      } else "#"
    }
    Character.UnicodeScript.HIRAGANA,
    Character.UnicodeScript.KATAKANA -> "KANA"
    Character.UnicodeScript.HAN -> "HAN"
    Character.UnicodeScript.HANGUL -> "HANGUL"
    else -> "#"
  }
}

private fun sectionLabel(key: String): String = when {
  key.startsWith("L:") -> key.substring(2)
  key.startsWith("G:") -> key.substring(2)
  key.startsWith("C:") -> key.substring(2)
  key == "KANA" -> "\u3042"
  key == "HAN" -> "\u6f22"
  key == "HANGUL" -> "\ud55c"
  key == "GREEK" -> "\u0391\u2013\u03a9"
  key == "CYRILLIC" -> "\u0410\u2013\u042f"
  key == "#" -> "#"
  else -> "\u2026"
}

private fun sectionRank(key: String): Int = when {
  key.startsWith("L:") -> 10_000 + key.substring(2).first().code
  key.startsWith("G:") -> 20_000 + key.substring(2).first().code
  key.startsWith("C:") -> 30_000 + key.substring(2).first().code
  key == "GREEK" -> 20_000
  key == "CYRILLIC" -> 30_000
  key == "KANA" -> 40_000
  key == "HAN" -> 41_000
  key == "HANGUL" -> 42_000
  key == "#" -> 90_000
  else -> 80_000
}

/**
 * Build sections for any already-sorted library collection. Grouping follows
 * the supplied display label (song title, artist name or album title); the
 * incoming item order is retained inside each section.
 */
internal fun <T> buildAlphabetSections(
  items: List<T>,
  label: (T) -> String,
): List<AlphabetSection<T>> {
  if (items.isEmpty()) return emptyList()
  var grouped = LinkedHashMap<String, MutableList<T>>()
  items.forEach { item ->
    grouped.getOrPut(songSectionKey(label(item))) { mutableListOf() }.add(item)
  }
  if (grouped.size > 34) {
    val merged = LinkedHashMap<String, MutableList<T>>()
    for ((key, group) in grouped) {
      val collapsed = when {
        key.startsWith("L:") -> key
        key.startsWith("G:") -> "GREEK"
        key.startsWith("C:") -> "CYRILLIC"
        else -> key
      }
      merged.getOrPut(collapsed) { mutableListOf() }.addAll(group)
    }
    grouped = merged
  }
  return grouped.map { (key, group) ->
    AlphabetSection(
      key = key,
      label = sectionLabel(key),
      rank = sectionRank(key),
      items = group,
    )
  }.sortedWith(compareBy<AlphabetSection<T>> { it.rank }.thenBy { it.key })
}

/**
 * Build sections from the visible Songs result. Section order is script-aware;
 * within a section the existing title ordering is retained.
 */
internal fun buildSongSections(tracks: List<CatalogTrack>): List<SongSection> =
  buildAlphabetSections(tracks) { it.title }.map { section ->
    SongSection(
      key = section.key,
      label = section.label,
      rank = section.rank,
      tracks = section.items.sortedWith(
        compareBy<CatalogTrack> { catalogSortKey(it.title) }.thenBy { it.id },
      ),
    )
  }
