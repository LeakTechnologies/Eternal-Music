package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import org.junit.Assert.assertEquals
import org.junit.Test

class PlaylistAddNoticeTest {
  private val playlist = CatalogPlaylist(
    id = "playlist",
    name = "K-Pop",
    trackIds = listOf("one", "two"),
  )

  private fun track(id: String) = CatalogTrack(id = id, title = "Track $id")

  @Test
  fun aSingleDuplicateIsNamedAsSkipped() {
    assertEquals(
      "Already in K-Pop; duplicate skipped.",
      playlistAddNotice(playlist, listOf(track("one"))),
    )
  }

  @Test
  fun allDuplicatesAreReportedTogether() {
    assertEquals(
      "All 2 songs are already in K-Pop.",
      playlistAddNotice(playlist, listOf(track("one"), track("two"))),
    )
  }

  @Test
  fun aMixedAddReportsBothCounts() {
    assertEquals(
      "Added 1 song to K-Pop; 1 duplicate skipped.",
      playlistAddNotice(playlist, listOf(track("one"), track("three"))),
    )
  }

  @Test
  fun allNewSongsKeepTheNormalMessage() {
    assertEquals(
      "Added 2 songs to K-Pop.",
      playlistAddNotice(playlist, listOf(track("three"), track("four"))),
    )
  }

  @Test
  fun repeatedIdsInOneRequestCountOnce() {
    assertEquals(
      "Added to K-Pop.",
      playlistAddNotice(playlist, listOf(track("three"), track("three"))),
    )
  }
}
