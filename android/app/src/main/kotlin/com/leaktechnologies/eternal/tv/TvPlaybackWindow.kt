package com.leaktechnologies.eternal.tv

/** Bounded slice of the playback queue published around the selected track. */
internal data class TvPlaybackWindow(
  val start: Int,
  val end: Int,
  val selectedIndex: Int,
)

/**
 * TV publishes a bounded queue window so MediaSession metadata stays small.
 * The selected track must remain at the returned index so startup never seeks
 * to the first queue item.
 */
internal fun tvPlaybackWindow(
  selected: Int,
  queueSize: Int,
  before: Int = 25,
  after: Int = 75,
): TvPlaybackWindow {
  val safeSelected = selected.coerceIn(0, (queueSize - 1).coerceAtLeast(0))
  val start = (safeSelected - before).coerceAtLeast(0)
  val end = (safeSelected + after).coerceAtMost(queueSize)
  return TvPlaybackWindow(
    start = start,
    end = end,
    selectedIndex = safeSelected - start,
  )
}
