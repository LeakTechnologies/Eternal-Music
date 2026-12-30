package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AlphabetIndexTest {
  @Test
  fun latinAccentsUseTheBaseLetter() {
    assertEquals("L:E", songSectionKey("Éclair"))
    assertEquals("L:E", songSectionKey("e\u0301clair"))
    assertEquals("L:A", songSectionKey("Äther"))
  }

  @Test
  fun scriptsKeepTheirOwnSections() {
    assertEquals("G:Α", songSectionKey("αλφα"))
    assertEquals("C:Б", songSectionKey("бога"))
    assertEquals("KANA", songSectionKey("あ"))
    assertEquals("KANA", songSectionKey("カ"))
    assertEquals("HAN", songSectionKey("漢"))
    assertEquals("HANGUL", songSectionKey("한"))
  }

  @Test
  fun numbersSymbolsAndEmojiJoinTheHashBucket() {
    assertEquals("#", songSectionKey("1999"))
    assertEquals("#", songSectionKey("😀 Song"))
    assertEquals("#", songSectionKey(""))
  }

  @Test
  fun genericSectionsUseTheSuppliedDisplayLabel() {
    val sections = buildAlphabetSections(
      listOf("Beta", "Alpha", "\u03b1\u03bb\u03c6\u03b1", "1999"),
    ) { it }

    assertEquals(listOf("L:A", "L:B", "G:\u0391", "#"), sections.map { it.key })
    assertEquals(listOf("A", "B", "\u0391", "#"), sections.map { it.label })
    assertEquals("Alpha", sections.first().items.single())
  }

  @Test
  fun shortRailsKeepEveryLetter() {
    val keys = listOf("A", "B", "C").map { AlphabetRailKey("L:$it", it) }
    assertEquals(keys, buildRailKeys(keys))
  }

  @Test
  fun denseRailsFoldLatinLettersIntoRanges() {
    val keys = ('A'..'Z').map { AlphabetRailKey("L:$it", "$it") } +
      listOf(
        AlphabetRailKey("CYRILLIC", "\u0410\u2013\u042f"),
        AlphabetRailKey("KANA", "\u3042"),
        AlphabetRailKey("HAN", "\u6f22"),
        AlphabetRailKey("HANGUL", "\ud55c"),
        AlphabetRailKey("#", "#"),
      )

    val rail = buildRailKeys(keys)

    assertTrue("rail must stay legible, was ${rail.size}", rail.size <= 22)
    assertEquals("L:A", rail.first().key)
    assertEquals("A\u2013B", rail.first().label)
    assertEquals("L:Y", rail[rail.size - 6].key)
    assertEquals("Y\u2013Z", rail[rail.size - 6].label)
    assertEquals(
      listOf("CYRILLIC", "KANA", "HAN", "HANGUL", "#"),
      rail.takeLast(5).map { it.key },
    )
  }

  @Test
  fun denseRailsCollapseGreekAndCyrillicLetters() {
    val greek = listOf("G:\u0391", "G:\u0392", "G:\u0393").map { AlphabetRailKey(it, it.substring(2)) }
    val cyrillic = listOf("C:\u0410", "C:\u0411").map { AlphabetRailKey(it, it.substring(2)) }
    val keys = ('A'..'Z').map { AlphabetRailKey("L:$it", "$it") } + greek + cyrillic

    val rail = buildRailKeys(keys)

    assertEquals("G:\u0391", rail.first { it.key.startsWith("G:") }.key)
    assertEquals("\u0391\u2013\u0393", rail.first { it.key.startsWith("G:") }.label)
    assertEquals("C:\u0410", rail.first { it.key.startsWith("C:") }.key)
    assertEquals("\u0410\u2013\u0411", rail.first { it.key.startsWith("C:") }.label)
    assertTrue(rail.size <= 22)
  }

  @Test
  fun sectionsAreOrderedByScriptThenWithinTheScript() {
    val tracks = listOf(
      CatalogTrack("1", "Éclair"),
      CatalogTrack("2", "Beta"),
      CatalogTrack("3", "αλφα"),
      CatalogTrack("4", "бога"),
      CatalogTrack("5", "あ"),
      CatalogTrack("6", "漢"),
      CatalogTrack("7", "한"),
      CatalogTrack("8", "1999"),
    )

    val sections = buildSongSections(tracks)

    assertEquals(
      listOf("L:B", "L:E", "G:Α", "C:Б", "KANA", "HAN", "HANGUL", "#"),
      sections.map { it.key },
    )
    assertEquals(listOf("B", "E", "Α", "Б", "あ", "漢", "한", "#"), sections.map { it.label })
  }
}
