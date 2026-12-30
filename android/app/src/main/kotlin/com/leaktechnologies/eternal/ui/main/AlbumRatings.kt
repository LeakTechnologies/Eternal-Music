package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack

/**
 * An album's explicit rating when the host has one, otherwise a profile of
 * the ratings assigned to its songs. A 0 rating is treated as unrated, matching
 * the star controls. This is backend sorting/filtering data only.
 */
internal data class AlbumRatingSummary(
  val explicit: Int?,
  val ratedCount: Int,
  val average: Double?,
  val high4Count: Int,
  val high5Count: Int,
) {
  val hasRating: Boolean
    get() = explicit != null || ratedCount > 0

  /** Sort/filter score on the shared 0..100 scale; explicit album rating wins. */
  val effectiveScore: Double?
    get() = explicit?.toDouble() ?: average

  /**
   * 3+/4+/5+ albums: an explicit album rating at or above the threshold, or
   * the average of rated songs at or above it. Unrated songs do not dilute it.
   */
  fun meetsStars(minStars: Int): Boolean {
    if (minStars <= 0) return true
    val threshold = minStars * 20.0
    val explicitRating = explicit
    return if (explicitRating != null) {
      explicitRating >= threshold
    } else {
      average?.let { it >= threshold - 0.000_001 } == true
    }
  }
}

/** Rating summary for an album group. Tracks without a positive rating are unrated. */
internal fun albumRatingSummary(album: CatalogAlbum): AlbumRatingSummary =
  albumRatingSummary(album.tracks)

internal fun albumRatingSummary(tracks: List<CatalogTrack>): AlbumRatingSummary {
  val explicit = tracks.firstNotNullOfOrNull { track ->
    track.albumRating?.takeIf { it > 0 }
  }
  val ratings = tracks.mapNotNull { track -> track.rating?.takeIf { it > 0 } }
  val average = if (ratings.isEmpty()) null else ratings.sum().toDouble() / ratings.size
  return AlbumRatingSummary(
    explicit = explicit,
    ratedCount = ratings.size,
    average = average,
    high4Count = ratings.count { it >= 80 },
    high5Count = ratings.count { it >= 100 },
  )
}
