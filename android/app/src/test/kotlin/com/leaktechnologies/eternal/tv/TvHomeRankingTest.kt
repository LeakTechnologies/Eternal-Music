package com.leaktechnologies.eternal.tv

import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.ui.main.CatalogAlbum
import com.leaktechnologies.eternal.ui.main.CatalogArtist
import com.leaktechnologies.eternal.ui.main.albumKey
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TvHomeRankingTest {
  private fun track(id: String, title: String, artist: String = "Artist", plays: Int? = null) =
    CatalogTrack(
      id = id,
      title = title,
      artist = artist,
      album = "Album",
      albumArtist = artist,
      displayArtist = artist,
      playCount = plays,
    )

  @Test
  fun popularTracksUseWindowPlaysThenLifetimeAndSkipUnplayedTracks() {
    val tracks = listOf(
      track("a", "Alpha", plays = 10),
      track("b", "Beta", plays = 5),
      track("c", "Gamma", plays = 1),
      track("d", "Delta", plays = 99),
      track("e", "Empty", plays = 0),
    )
    val recent = mapOf("a" to 2, "b" to 2, "c" to 4)
    val ranked = rankTvTracksByPlays(tracks, recent, limit = null)
    assertEquals(listOf("c", "a", "b", "d"), ranked.map { it.id })
  }

  @Test
  fun popularTracksAreBoundedForHomeAndUnboundedForExpansion() {
    val tracks = (1..15).map { index ->
      track("track-$index", "Song $index", plays = index)
    }
    val recent = emptyMap<String, Int>()
    val shelf = rankTvTracksByPlays(tracks, recent)
    assertEquals(TV_HOME_SHELF_LIMIT, shelf.size)
    assertEquals("track-15", shelf.first().id)
    assertEquals("track-4", shelf.last().id)
    val expanded = rankTvTracksByPlays(tracks, recent, limit = null)
    assertEquals(15, expanded.size)
  }

  @Test
  fun artistsAndAlbumsFollowTheSameWindowRanking() {
    val first = track("1", "One", artist = "First", plays = 1)
    val second = track("2", "Two", artist = "Second", plays = 50)
    val artists = listOf(
      CatalogArtist("first", "First", listOf(first)),
      CatalogArtist("second", "Second", listOf(second)),
    )
    val albums = listOf(
      CatalogAlbum(albumKey(first), "First Album", "First", null, null, listOf(first)),
      CatalogAlbum(albumKey(second), "Second Album", "Second", null, null, listOf(second)),
    )
    val recent = mapOf("1" to 7)
    assertEquals("first", rankTvArtistsByPlays(artists, recent).first().key)
    assertEquals("First Album", rankTvAlbumsByPlays(albums, recent).first().title)
    assertTrue(rankTvArtistsByPlays(emptyList(), recent).isEmpty())
  }
}
