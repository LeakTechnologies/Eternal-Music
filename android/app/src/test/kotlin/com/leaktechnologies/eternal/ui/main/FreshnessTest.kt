package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.PlayEvent
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FreshnessTest {
  private fun utc(text: String): Long = Instant.parse(text).toEpochMilli()

  @Test
  fun newAdditionExpiresAfterFourteenDays() {
    val now = utc("2026-12-25T12:00:00Z")
    assertTrue(isNewAddition("2026-12-25T02:00:00Z", now))
    assertTrue(isNewAddition("2026-12-11T12:00:00Z", now))
    assertFalse(isNewAddition("2026-12-11T11:59:59Z", now))
    assertFalse(isNewAddition(null, now))
    assertEquals(14L, highlightDaysLeft("2026-12-25T02:00:00Z", now))
    assertEquals(1L, highlightDaysLeft("2026-12-11T13:00:00Z", now))
    assertEquals(null, highlightDaysLeft("2026-12-11T11:00:00Z", now))
  }

  @Test
  fun newReleaseHandlesDayMonthAndYearPrecisionDynamically() {
    val now = utc("2026-12-25T12:00:00Z")
    assertTrue(isNewRelease("2026-12-25", now))
    assertTrue(isNewRelease("2026-09-25", now))
    assertFalse(isNewRelease("2026-09-24", now))
    assertTrue(isNewRelease("2026-12", now))
    assertTrue(isNewRelease("2026-09", now))
    assertFalse(isNewRelease("2026-08", now))
    assertFalse(isNewRelease("2027-01", now))
    assertTrue(isNewRelease("2026", now))
    assertFalse(isNewRelease("2025", now))
    assertFalse(isNewRelease("2027", now))
    assertTrue(isNewReleaseFor(null, 2026, now))
    assertTrue(isNewReleaseFor("bad-date", 2026, now))
    assertFalse(isNewReleaseFor(null, null, now))
    val january = utc("2027-01-15T12:00:00Z")
    assertTrue(isNewRelease("2026-10", january))
    assertFalse(isNewRelease("2026-09", january))
    assertTrue(isNewRelease("2026", january))
    assertFalse(isNewRelease("2026", utc("2027-04-01T12:00:00Z")))
  }

  @Test
  fun albumFreshnessBadgesCoverNewReleaseAndNewAddition() {
    val now = utc("2026-12-25T12:00:00Z")
    fun album(id: String, release: String?, added: String?) = listOf(
      CatalogTrack(
        id = id,
        title = "Track $id",
        artist = "LISA",
        album = "Album $id",
        albumArtist = "LISA",
        releaseDate = release,
        dateAdded = added,
      ),
    )
    assertEquals(
      listOf("NEW RELEASE", "RECENTLY ADDED"),
      albumFreshnessBadges(album("both", "2026-12-20", "2026-12-24T12:00:00Z"), now),
    )
    assertEquals(
      listOf("NEW RELEASE"),
      albumFreshnessBadges(album("release", "2026-12-20", "2026-10-01T12:00:00Z"), now),
    )
    assertEquals(
      listOf("RECENTLY ADDED"),
      albumFreshnessBadges(album("addition", "2020-01-01", "2026-12-24T12:00:00Z"), now),
    )
    assertTrue(albumFreshnessBadges(album("old", "2020-01-01", "2026-10-01T12:00:00Z"), now).isEmpty())
    assertEquals(
      listOf("RECENTLY ADDED"),
      freshnessBadges(
        CatalogTrack(
          id = "song",
          title = "Song",
          artist = "Artist",
          album = "Old Album",
          releaseDate = "2019-01-01",
          dateAdded = "2026-12-24T12:00:00Z",
        ),
        now,
      ),
    )
  }

  @Test
  fun highlightRequiresShortTimerAndRecentReleaseWhilePopularExcludesIt() {
    val now = utc("2026-12-25T12:00:00Z")
    fun track(id: String, added: String, release: String?, plays: Int) = CatalogTrack(
      id = id,
      title = "Track $id",
      artist = "LISA",
      album = if (id == "new") "PRESS PLAY" else "Old Favourite",
      albumArtist = "LISA",
      releaseDate = release,
      dateAdded = added,
      playCount = plays,
    )
    val fresh = track("new", "2026-12-24T12:00:00Z", "2026-12-20", 0)
    val popular = track("old", "2026-10-01T12:00:00Z", "2020-01-01", 25)
    val highlight = newReleaseHighlightAlbum(listOf(fresh, popular), now)
    assertNotNull(highlight)
    assertEquals("PRESS PLAY", highlight!!.first().album)
    val popularRows = popularAlbums(listOf(fresh, popular), listOf(highlight), 5)
    assertEquals(1, popularRows.size)
    assertEquals("Old Favourite", popularRows.single().first().album)
  }

  @Test
  fun newReleaseHighlightsIgnoreAdditionAgeAndOrderByReleaseDate() {
    val now = utc("2027-01-02T12:00:00Z")
    fun album(id: String, release: String, added: String) = CatalogTrack(
      id = id,
      title = "Track $id",
      artist = "LISA",
      album = "Album $id",
      albumArtist = "LISA",
      releaseDate = release,
      dateAdded = added,
    )
    val tracks = listOf(
      album("new", "2026-12-20", "2026-12-30T12:00:00Z"),
      album("older", "2026-10-15", "2026-12-31T12:00:00Z"),
      album("old-added", "2026-10-10", "2026-01-01T12:00:00Z"),
    )
    val highlights = newReleaseHighlightAlbums(tracks, now)
    assertEquals(
      listOf("Album new", "Album older", "Album old-added"),
      highlights.map { it.first().album },
    )
  }

  @Test
  fun newReleaseHighlightsShowUpToSixNewestAlbumsAndExcludeThemFromPopular() {
    val now = utc("2026-12-25T12:00:00Z")
    val tracks = (1..8).map { index ->
      CatalogTrack(
        id = "new-$index",
        title = "Track $index",
        artist = "LISA",
        album = "Release $index",
        albumArtist = "LISA",
        releaseDate = "2026-12-20",
        dateAdded = "2026-12-${(11 + index).toString().padStart(2, '0')}T12:00:00Z",
        playCount = 5,
      )
    }
    val highlights = newReleaseHighlightAlbums(tracks, now)
    assertEquals(6, highlights.size)
    assertEquals(
      (8 downTo 3).map { "Release $it" },
      highlights.map { it.first().album },
    )
    val popular = popularAlbums(tracks, highlights)
    assertEquals(listOf("Release 1", "Release 2"), popular.map { it.first().album })
  }

  @Test
  fun rankingDurationDefaultsToMonthAndPopularAlbumsFollowSelectedWindow() {
    assertEquals(ArtistPlayWindow.Month, ArtistPlayWindow.fromKey(null))
    assertEquals(ArtistPlayWindow.Month, ArtistPlayWindow.fromKey("unknown"))
    assertEquals(ArtistPlayWindow.Week, ArtistPlayWindow.fromKey("week"))

    val now = utc("2026-12-27T12:00:00Z")
    val day = 24L * 60L * 60L * 1000L
    fun track(id: String, album: String, plays: Int, artist: String = "Artist") = CatalogTrack(
      id = id,
      title = "Track $id",
      artist = artist,
      album = album,
      albumArtist = artist,
      playCount = plays,
    )
    val lifetimeLeader = track("a", "Lifetime Leader", 200)
    val recentLeader = track("b", "Recent Leader", 10)
    val monthOnly = track("c", "Month Only", 50)
    val tracks = listOf(lifetimeLeader, recentLeader, monthOnly)
    val history = listOf(
      PlayEvent("host", "b", now - 2 * day),
      PlayEvent("host", "b", now - 3 * day),
      PlayEvent("host", "c", now - 20 * day),
      PlayEvent("other", "a", now - 1 * day),
      PlayEvent("host", "a", now - 60 * day),
    )

    fun ranked(window: ArtistPlayWindow) =
      popularAlbums(tracks, playHistory = history, host = "host", window = window, now = now)
        .map { it.first().album }

    assertEquals(listOf("Recent Leader", "Month Only", "Lifetime Leader"), ranked(ArtistPlayWindow.Month))
    assertEquals(listOf("Recent Leader", "Lifetime Leader", "Month Only"), ranked(ArtistPlayWindow.Week))
    assertEquals(listOf("Lifetime Leader", "Month Only", "Recent Leader"), ranked(ArtistPlayWindow.AllTime))
  }

  @Test
  fun hostRecentPlaysCombineWithLocalHistoryWithoutDoubleCounting() {
    val now = utc("2026-12-27T12:00:00Z")
    val alpha = CatalogTrack("a", "A", artist = "Artist", album = "Alpha", albumArtist = "Artist", playCount = 200)
    val beta = CatalogTrack("b", "B", artist = "Artist", album = "Beta", albumArtist = "Artist", playCount = 10)
    val hostCounts = mapOf("a" to 2, "b" to 4, "unknown-track" to 99)
    val history = listOf(PlayEvent("host", "a", now - 1_000L))
    val counts = recentTrackPlaysById(
      tracks = listOf(alpha, beta),
      playHistory = history,
      host = "host",
      window = ArtistPlayWindow.Month,
      now = now,
      hostTrackPlays = hostCounts,
    )
    assertEquals(mapOf("a" to 2, "b" to 4), counts)
    val rows = popularAlbums(
      tracks = listOf(alpha, beta),
      playHistory = history,
      host = "host",
      window = ArtistPlayWindow.Month,
      now = now,
      recentTrackPlays = hostCounts,
    )
    assertEquals(listOf("Beta", "Alpha"), rows.map { it.first().album })
  }
}
