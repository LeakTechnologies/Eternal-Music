package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class VoiceSearchTest {
  private val artists = listOf("Le Sserafim", "Le Tigre", "Led Zeppelin", "Le Youth", "aespa")

  @Test
  fun recognizerSpellingResolvesToTheLibraryArtist() {
    assertEquals(
      "Le Sserafim",
      resolveVoiceQuery(listOf("Le Seraphim"), artists),
    )
  }

  @Test
  fun spacedAespaResolvesToTheLibraryArtist() {
    assertEquals(
      "aespa",
      resolveVoiceQuery(listOf("A spa"), artists),
    )
    assertEquals(
      "aespa",
      resolveVoiceQuery(listOf("Espa"), artists),
    )
  }

  @Test
  fun theBestRecognizerHypothesisWins() {
    assertEquals(
      "Le Sserafim",
      resolveVoiceQuery(listOf("Le Seraphim", "Le Sserafim"), artists),
    )
  }

  @Test
  fun anUnrelatedPhraseIsNotRewritten() {
    assertNull(resolveVoiceQuery(listOf("a completely unrelated phrase"), artists))
  }

  @Test
  fun aShortPrefixDoesNotBecomeALongerTitle() {
    assertNull(bestVoiceMatch("Love", listOf("Love Story", "Love Is a Laserquest")))
  }

  @Test
  fun albumsAndSongsAreUsedOnlyWhenNoArtistMatches() {
    assertEquals(
      "Whiplash",
      resolveVoiceQuery(
        listOf("Whip lash"),
        artistNames = emptyList(),
        albumTitles = listOf("Whiplash"),
        trackTitles = listOf("Whiplash"),
      ),
    )
  }
}
