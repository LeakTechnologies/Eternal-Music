package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.AlternateTitleMode
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.TitleAlias
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AlternateTitlesTest {
  private val track = CatalogTrack(
    id = "track-1",
    title = "шлюха",
    artist = "DLB",
    album = "Album",
    alternateTitles = listOf(
      TitleAlias(title = "Whore", language = "en", kind = "translation"),
      TitleAlias(title = "Shlyukha", language = "en", kind = "romanization"),
      TitleAlias(title = "Buszquez", language = "und", kind = "alias"),
    ),
  )

  @Test fun alternateTitlesAreOptionalAndNeverReplaceTheCanonicalTitleByDefault() {
    assertEquals("шлюха", trackDisplayTitle(track, AlternateTitleMode.Off))
    assertNull(trackAlternateTitle(track, AlternateTitleMode.Off))
    assertEquals("шлюха", trackDisplayTitle(track, AlternateTitleMode.Details))
    assertEquals("Whore", trackAlternateTitle(track, AlternateTitleMode.Details))
    assertEquals("Whore", trackDisplayTitle(track, AlternateTitleMode.Primary))
    assertEquals("шлюха", trackAlternateTitle(track, AlternateTitleMode.Primary))
  }

  @Test fun alternateTitleChoicePrefersTranslationAndMatchingLanguage() {
    assertEquals("Whore", alternateTitleFor(track, "en")?.title)
    val arabic = track.copy(
      alternateTitles = listOf(
        TitleAlias(title = "العنوان", language = "ar", kind = "alias"),
        TitleAlias(title = "Title", language = "en", kind = "translation"),
      ),
    )
    assertEquals("العنوان", alternateTitleFor(arabic, "ar")?.title)
    assertEquals("Title", alternateTitleFor(arabic, "en")?.title)
    assertEquals("Title", alternateTitleFor(arabic, "fr")?.title)
  }

  @Test fun arabicSearchFoldMatchesDiacriticsTatweelAndAlefVariants() {
    assertEquals("احمد", arabicSearchFold("أَحْمَد"))
    assertEquals("شلحه", arabicSearchFold("شُـلْحَة"))
    assertTrue(catalogSearchMatches("أَحْمَد", "احمد"))
    assertTrue(catalogSearchMatches("مُصْطَفَى", "مصطفي"))
    assertTrue(catalogSearchMatches("ＡＢＣ", "abc"))
  }

  @Test fun searchIncludesAlternateTitlesAndArabicText() {
    val arabic = track.copy(
      title = "Latin Title",
      alternateTitles = listOf(TitleAlias(title = "شُـلْحَة", language = "ar", kind = "translation")),
    )
    assertTrue(trackSearchValues(arabic).any { catalogSearchMatches(it, "شلحه") })
  }
}
