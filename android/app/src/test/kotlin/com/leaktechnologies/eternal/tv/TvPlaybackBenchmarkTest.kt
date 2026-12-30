package com.leaktechnologies.eternal.tv

import com.leaktechnologies.eternal.data.LyricsDocument
import com.leaktechnologies.eternal.data.LyricsLine
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test

class TvPlaybackBenchmarkTest {
  private fun document(vararg lines: Pair<Long, String>, offsetMs: Long = 0L) =
    LyricsDocument(
      synced = true,
      offsetMs = offsetMs,
      lines = lines.map { (start, text) -> LyricsLine(startMs = start, text = text) },
    )

  @Test
  fun findsTheChorusLeadInWithTypographicApostropheAndCase() {
    val doc = document(
      1_000L to "Intro",
      12_500L to "Don\u2019t  bore us, take us to the CHORUS",
      16_000L to "Chorus line",
    )
    val line = findPlaybackBenchmarkLyricLine(doc)
    assertNotNull(line)
    assertEquals(12_500L, line?.startMs)
  }

  @Test
  fun seeksWithTheDocumentOffsetApplied() {
    val doc = document(12_500L to PlaybackBenchmarkLyric, offsetMs = -350L)
    val line = findPlaybackBenchmarkLyricLine(doc)
    assertNotNull(line)
    assertEquals(12_150L, playbackBenchmarkLyricStartMs(doc, line!!))
  }

  @Test
  fun negativeResultIsClampedToTheStartOfTheTrack() {
    val doc = document(200L to PlaybackBenchmarkLyric, offsetMs = -1_000L)
    val line = findPlaybackBenchmarkLyricLine(doc)
    assertNotNull(line)
    assertEquals(0L, playbackBenchmarkLyricStartMs(doc, line!!))
  }

  @Test
  fun exactLineIsPreferredOverAnEarlierContainingLine() {
    val doc = document(
      4_000L to "Don't bore us, take us to the chorus (reprise)",
      9_000L to "don't bore us, take us to the chorus",
    )
    assertEquals(9_000L, findPlaybackBenchmarkLyricLine(doc)?.startMs)
  }

  @Test
  fun chorusLeadInMatchesCommonTakeYouOrTakeItVariants() {
    for (variant in listOf(
      "Don't bore us, take you to the chorus",
      "Don't bore us, take it to the chorus",
    )) {
      val doc = document(21_000L to "Verse line", 28_500L to variant, 33_000L to "Chorus")
      assertEquals(28_500L, findPlaybackBenchmarkLyricLine(doc)?.startMs)
    }
  }
}
