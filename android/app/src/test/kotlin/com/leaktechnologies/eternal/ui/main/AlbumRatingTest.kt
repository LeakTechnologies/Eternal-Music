package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.CatalogTrack
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AlbumRatingTest {
  private var nextId = 1

  private fun track(
    album: String,
    rating: Int? = null,
    albumRating: Int? = null,
    genre: String? = null,
    year: Int? = null,
  ) = CatalogTrack(
    id = "t${nextId++}",
    title = "Track $nextId",
    artist = "Artist",
    album = album,
    albumArtist = "Artist",
    genre = genre,
    year = year,
    rating = rating,
    albumRating = albumRating,
  )

  private fun album(name: String, vararg tracks: CatalogTrack) =
    catalogAlbums(tracks.toList()).single { it.title == name }

  @Test
  fun explicitAlbumRatingWinsEvenWhenSongRatingsDiffer() {
    val summary = albumRatingSummary(
      album("Explicit", track("Explicit", 100), track("Explicit", 100, albumRating = 80)),
    )
    assertEquals(80, summary.explicit)
    assertEquals(80.0, summary.effectiveScore!!, 0.001)
    assertTrue(summary.meetsStars(3))
    assertTrue(summary.meetsStars(4))
    assertFalse(summary.meetsStars(5))
  }

  @Test
  fun derivedSummaryCountsHighRatedSongsAndIgnoresUnratedTracks() {
    val summary = albumRatingSummary(
      album(
        "Derived",
        track("Derived", 100),
        track("Derived", 80),
        track("Derived", 60),
        track("Derived", null),
        track("Derived", 0),
      ),
    )
    assertNull(summary.explicit)
    assertEquals(3, summary.ratedCount)
    assertEquals(80.0, summary.average!!, 0.001)
    assertEquals(2, summary.high4Count)
    assertEquals(1, summary.high5Count)
    assertTrue(summary.hasRating)
    assertTrue(summary.meetsStars(3))
    assertTrue(summary.meetsStars(4))
    assertFalse(summary.meetsStars(5))
  }

  @Test
  fun unratedAlbumHasNoRatingAndFailsEveryMinimum() {
    val summary = albumRatingSummary(album("Unrated", track("Unrated"), track("Unrated", 0)))
    assertFalse(summary.hasRating)
    assertNull(summary.effectiveScore)
    assertFalse(summary.meetsStars(3))
    assertFalse(summary.meetsStars(4))
    assertFalse(summary.meetsStars(5))
  }

  @Test
  fun confirmedUserRatingIsMoreInfluentialThanSongAverage() {
    val lowerUserRating = album(
      "Lower User Rating",
      track("Lower User Rating", 100, albumRating = 60),
    )
    val highAverage = album("High Average", track("High Average", 100), track("High Average", 100))
    assertFalse(lowerUserRating.let(::albumRatingSummary).meetsStars(4))
    assertEquals(
      listOf("Lower User Rating", "High Average"),
      orderAlbumLibrary(
        listOf(highAverage, lowerUserRating),
        "",
        AlbumSortOption.Rating,
        descending = true,
      ).map { it.title },
    )
  }

  @Test
  fun ratingFilterUsesAlbumSummaryInsteadOfAnySingleTrack() {
    val oneHighWithLowRest = album("One High", track("One High", 100), track("One High", 20), track("One High", 60))
    val consistentFour = album("Four", track("Four", 80), track("Four", 80), track("Four", 80))
    val explicitFour = album("Explicit Four", track("Explicit Four", albumRating = 80))
    val allFive = album("Five", track("Five", 100), track("Five", 100))

    assertTrue(albumMatchesFilters(oneHighWithLowRest, emptySet(), emptySet(), 3))
    assertFalse(albumMatchesFilters(oneHighWithLowRest, emptySet(), emptySet(), 4))
    assertTrue(albumMatchesFilters(consistentFour, emptySet(), emptySet(), 4))
    assertFalse(albumMatchesFilters(consistentFour, emptySet(), emptySet(), 5))
    assertTrue(albumMatchesFilters(explicitFour, emptySet(), emptySet(), 4))
    assertFalse(albumMatchesFilters(explicitFour, emptySet(), emptySet(), 5))
    assertTrue(albumMatchesFilters(allFive, emptySet(), emptySet(), 5))
  }

  @Test
  fun genreAndDecadeFiltersStillUseAlbumTracks() {
    val matched = album("Matched", track("Matched", 80, genre = "Pop", year = 2022))
    val wrongYear = album("Wrong Year", track("Wrong Year", 100, genre = "Pop", year = 1998))
    assertTrue(albumMatchesFilters(matched, setOf("pop"), setOf(2020), 4))
    assertFalse(albumMatchesFilters(wrongYear, setOf("pop"), setOf(2020), 5))
    assertFalse(albumMatchesFilters(matched, setOf("Rock"), setOf(2020), 4))
  }

  @Test
  fun ratingSortUsesScoreThenHighRatedCountAndLeavesUnratedLast() {
    val a = album("A", track("A", 100), track("A", 100))
    val b = album("B", track("B", 100), track("B", 80), track("B", 80))
    val c = album("C", track("C", 80), track("C", 80))
    val explicit = album("Explicit", track("Explicit", albumRating = 100))
    val unrated = album("Unrated", track("Unrated"))
    val albums = listOf(unrated, b, explicit, c, a)

    assertEquals(
      listOf("Explicit", "A", "B", "C", "Unrated"),
      orderAlbumLibrary(albums, "", AlbumSortOption.Rating, descending = true).map { it.title },
    )
    assertEquals(
      listOf("Explicit", "C", "B", "A", "Unrated"),
      orderAlbumLibrary(albums, "", AlbumSortOption.Rating, descending = false).map { it.title },
    )
  }

  @Test
  fun catalogAcceptsAlbumRatingFromHost() {
    val catalog = Json { ignoreUnknownKeys = true }.decodeFromString<Catalog>(
      """{"service":"eternal-sync","protocol":2,"version":"0.1.0","revision":7,"library":"L","tracks":[{"id":"t1","title":"One","rating":80,"album_rating":100,"rating_updated_at":1700000000123}],"artwork_revision":0}""",
    )
    val track = catalog.tracks.single()
    assertEquals(80, track.rating)
    assertEquals(100, track.albumRating)
    assertEquals(1_700_000_000_123L, track.ratingUpdatedAt)
  }

  @Test
  fun artistAlbumSortOptionsOmitRedundantArtistOrderButIncludeRating() {
    assertFalse(AlbumSortOption.Artist in ArtistAlbumSortOptions)
    assertTrue(AlbumSortOption.Album in ArtistAlbumSortOptions)
    assertTrue(AlbumSortOption.Year in ArtistAlbumSortOptions)
    assertTrue(AlbumSortOption.Rating in ArtistAlbumSortOptions)
  }
}
