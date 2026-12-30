package com.leaktechnologies.eternal.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp

/**
 * A stable display colour for one lyric performer.
 *
 * The colour is presentation only. The performer id remains the identity used
 * by lyric attribution and by any user override. `activeColor` is the stronger
 * variant used for the current line or word; it is never the only active cue.
 */
internal data class PerformerColor(
  val id: String,
  val name: String,
  val initials: String,
  val color: Color,
  val activeColor: Color,
)

/**
 * Assigns distinct, theme-appropriate colours to lyric performers.
 *
 * A song can have fourteen or more credited performers. Colour is an aid, not
 * an identity: callers must also show a name or initials, and ensemble lines
 * should use a group/neutral treatment instead of painting every member at once.
 */
internal object PerformerPalette {
  private val dark = listOf(
    Color(0xFFFF6B6B),
    Color(0xFFFFA94D),
    Color(0xFFFFD43B),
    Color(0xFFA9E34B),
    Color(0xFF51CF66),
    Color(0xFF38D9A9),
    Color(0xFF22B8CF),
    Color(0xFF4DABF7),
    Color(0xFF748FFC),
    Color(0xFF9775FA),
    Color(0xFFDA77F2),
    Color(0xFFF783AC),
    Color(0xFFFF8787),
    Color(0xFFE599F7),
    Color(0xFF66D9E8),
    Color(0xFFC0EB75),
    Color(0xFFFFC078),
    Color(0xFF8CE99A),
    Color(0xFFB197FC),
    Color(0xFFFAA2C1),
  )

  private val light = listOf(
    Color(0xFFC92A2A),
    Color(0xFFB34700),
    Color(0xFF8A5A00),
    Color(0xFF3F6B00),
    Color(0xFF1E6B2E),
    Color(0xFF087F5B),
    Color(0xFF096B7A),
    Color(0xFF1864AB),
    Color(0xFF364FC7),
    Color(0xFF5F3DC4),
    Color(0xFF862E9C),
    Color(0xFFA61E4D),
    Color(0xFF9C1C4A),
    Color(0xFF9C36B5),
    Color(0xFF0B5E6B),
    Color(0xFF4C7A00),
    Color(0xFFA63A00),
    Color(0xFF246B2F),
    Color(0xFF3B5BDB),
    Color(0xFFAE3EC9),
  )

  fun assign(
    ids: List<String>,
    names: Map<String, String> = emptyMap(),
    darkTheme: Boolean,
  ): Map<String, PerformerColor> {
    val palette = if (darkTheme) dark else light
    val used = mutableSetOf<Int>()
    val assigned = LinkedHashMap<String, PerformerColor>()
    for (rawId in ids) {
      val id = rawId.trim()
      if (id.isEmpty() || assigned.containsKey(id)) continue
      var slot = stableHash(id) % palette.size
      var probes = 0
      while (slot in used && probes < palette.size) {
        slot = (slot + 1) % palette.size
        probes += 1
      }
      // More performers than distinct accessible colours is a labels-first
      // case, not a reason to invent another indistinguishable hue.
      if (slot in used) slot = used.size % palette.size
      used += slot
      val name = names[id]?.trim().takeUnless { it.isNullOrEmpty() } ?: id
      val color = palette[slot]
      // On dark surfaces lift the hue toward white; on light surfaces deepen it
      // instead so the active variant keeps its text contrast.
      val activeColor = if (darkTheme) {
        lerp(color, Color.White, 0.30f)
      } else {
        lerp(color, Color.Black, 0.22f)
      }
      assigned[id] = PerformerColor(
        id = id,
        name = name,
        initials = initials(name),
        color = color,
        activeColor = activeColor,
      )
    }
    return assigned
  }

  fun initials(name: String): String {
    val words = name.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }
    if (words.size >= 2) {
      return (words.first().first().toString() + words.last().first().toString()).uppercase()
    }
    return name.trim().take(2).uppercase()
  }

  private fun stableHash(value: String): Int {
    var hash = 0x811C9DC5.toInt()
    for (character in value) {
      hash = hash xor character.code
      hash *= 16_777_619
    }
    return hash and Int.MAX_VALUE
  }
}
