package com.leaktechnologies.eternal.tv

import com.leaktechnologies.eternal.data.LyricsDocument
import com.leaktechnologies.eternal.data.LyricsLine

internal const val PlaybackBenchmarkTrackTitle = "like JENNIE"
internal const val PlaybackBenchmarkLyric = "Don't bore us, take us to the chorus"
internal const val PlaybackBenchmarkWindowMillis = 15_000L
private val PlaybackChorusLeadInWords = listOf("bore us", "chorus")

/** Case, whitespace and apostrophe style should not hide a timed lyric line. */
internal fun normalizeBenchmarkLyric(text: String): String =
  text
    .replace('\u2018', '\'')
    .replace('\u2019', '\'')
    .replace(Regex("\\s+"), " ")
    .trim()
    .lowercase()

internal fun findPlaybackBenchmarkLyricLine(
  document: LyricsDocument,
  target: String = PlaybackBenchmarkLyric,
): LyricsLine? {
  val wanted = normalizeBenchmarkLyric(target)
  return document.lines.firstOrNull { normalizeBenchmarkLyric(it.text) == wanted }
    ?: document.lines.firstOrNull { normalizeBenchmarkLyric(it.text).contains(wanted) }
    ?: document.lines.firstOrNull { line ->
      val normalized = normalizeBenchmarkLyric(line.text)
      PlaybackChorusLeadInWords.all { normalized.contains(it) }
    }
}

/** Match the player's lyric seek rule: line time plus the document offset. */
internal fun playbackBenchmarkLyricStartMs(document: LyricsDocument, line: LyricsLine): Long =
  (line.startMs + document.offsetMs).coerceAtLeast(0)
