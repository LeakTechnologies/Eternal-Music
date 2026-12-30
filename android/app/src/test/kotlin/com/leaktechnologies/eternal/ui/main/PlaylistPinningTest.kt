package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogPlaylist
import org.junit.Assert.assertEquals
import org.junit.Test

class PlaylistPinningTest {
  @Test
  fun pinnedPlaylistsSortBeforeUnpinnedPlaylists() {
    val ordered = orderedPlaylists(
      listOf(
        CatalogPlaylist("3", "Zeta radio"),
        CatalogPlaylist("1", "Alpha mix"),
        CatalogPlaylist("2", "Fresh Releases", smart = true, pinned = true),
        CatalogPlaylist("4", "Beta favourites", pinned = true),
      ),
    )
    assertEquals(listOf("4", "2", "1", "3"), ordered.map { it.id })
  }
}
