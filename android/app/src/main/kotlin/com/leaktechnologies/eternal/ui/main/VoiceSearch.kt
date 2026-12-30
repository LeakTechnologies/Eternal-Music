package com.leaktechnologies.eternal.ui.main

import kotlin.math.max
import kotlin.math.sqrt

/**
 * A conservative bridge between the speech recognizer's spelling and the
 * spellings actually present in the library. Voice recognizers regularly turn
 * stylised act names into ordinary words: `Le Sserafim` becomes `Le Seraphim`,
 * and `aespa` can come back as `A spa`. The raw transcript is still used when
 * nothing is close; this only corrects a confident library match.
 */
internal data class VoiceSearchMatch(val value: String, val score: Float)

private fun normalized(value: String): String =
  catalogSortKey(value.replace("&", " and "))

private fun compact(value: String): String =
  normalized(value).filter { it.isLetterOrDigit() }

private fun tokens(value: String): List<String> =
  normalized(value)
    .split(Regex("[^\\p{L}\\p{N}]+"))
    .filter { it.isNotEmpty() }

private fun levenshtein(left: String, right: String): Int {
  if (left == right) return 0
  if (left.isEmpty()) return right.length
  if (right.isEmpty()) return left.length
  var previous = IntArray(right.length + 1) { it }
  var current = IntArray(right.length + 1)
  for (i in left.indices) {
    current[0] = i + 1
    for (j in right.indices) {
      val replace = previous[j] + if (left[i] == right[j]) 0 else 1
      current[j + 1] = minOf(
        current[j] + 1,
        previous[j + 1] + 1,
        replace,
      )
    }
    val swap = previous
    previous = current
    current = swap
  }
  return previous[right.length]
}

private fun similarity(left: String, right: String): Float {
  if (left.isEmpty() || right.isEmpty()) return 0f
  if (left == right) return 1f
  return 1f - levenshtein(left, right).toFloat() / max(left.length, right.length)
}

private data class VoiceScore(val whole: Float, val total: Float)

/**
 * Scores a candidate as a whole, then as a bag of words. The token score is
 * discounted when the candidate has extra words, so a short query such as
 * `Love` does not get rewritten to `Love Story` merely because it is a prefix.
 */
private fun voiceScore(query: String, candidate: String): VoiceScore {
  val queryCompact = compact(query)
  val candidateCompact = compact(candidate)
  if (queryCompact.isEmpty() || candidateCompact.isEmpty()) return VoiceScore(0f, 0f)

  val whole = similarity(queryCompact, candidateCompact)
  val queryTokens = tokens(query)
  val candidateTokens = tokens(candidate)
  if (queryTokens.isEmpty() || candidateTokens.isEmpty()) return VoiceScore(whole, whole)

  val tokenCoverage = queryTokens
    .map { queryToken ->
      candidateTokens.maxOf { candidateToken -> similarity(queryToken, candidateToken) }
    }
    .average()
    .toFloat()
  val tokenRatio = (queryTokens.size.toFloat() / candidateTokens.size).coerceAtMost(1f)
  val tokenScore = tokenCoverage * sqrt(tokenRatio)
  return VoiceScore(whole, max(whole, tokenScore))
}

internal fun voiceSearchScore(query: String, candidate: String): Float =
  voiceScore(query, candidate).total

internal fun bestVoiceMatch(
  spoken: String,
  candidates: Collection<String>,
  threshold: Float = 0.72f,
): VoiceSearchMatch? {
  var best: VoiceSearchMatch? = null
  var bestWhole = 0f
  var second = 0f
  for (candidate in candidates) {
    if (candidate.isBlank()) continue
    val score = voiceScore(spoken, candidate)
    if (best == null || score.total > best.score) {
      second = best?.score ?: 0f
      bestWhole = score.whole
      best = VoiceSearchMatch(candidate, score.total)
    } else if (score.total > second) {
      second = score.total
    }
  }
  val match = best ?: return null
  val minimum = if (compact(spoken).length < 4) 0.8f else threshold
  // A whole-string near miss may be accepted below the normal threshold. This
  // catches `A space` -> `aespa` without letting a short prefix such as `Love`
  // become `Love Story` through token coverage alone.
  if (match.score < minimum && bestWhole < 0.65f) return null
  // Two near-equal names are an ambiguous correction; leave the transcript as
  // it was rather than silently choosing the wrong artist.
  if (match.score < 0.95f && match.score - second < 0.05f) return null
  return match
}

/**
 * Resolves the recognizer's hypotheses in priority order: artist names, album
 * titles, then song titles. The best hypothesis wins, so a second ASR result
 * that already contains `Le Sserafim` beats a first result of `Le Seraphim`.
 */
internal fun resolveVoiceQuery(
  transcripts: List<String>,
  artistNames: List<String>,
  albumTitles: List<String> = emptyList(),
  trackTitles: List<String> = emptyList(),
): String? {
  val spoken = transcripts.map { it.trim() }.filter { it.isNotEmpty() }
  if (spoken.isEmpty()) return null
  for (candidates in listOf(artistNames, albumTitles, trackTitles)) {
    if (candidates.isEmpty()) continue
    val match = spoken
      .mapNotNull { bestVoiceMatch(it, candidates) }
      .maxByOrNull { it.score }
    if (match != null) return match.value
  }
  return null
}
