package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogPlaylist
import org.junit.Assert.assertEquals
import org.junit.Test

class LibraryDetailNavigationTest {
  @Test fun albumArtistAndPlaylistDetailsRoundTripAcrossRefresh() {
    val destinations = listOf(
      LibraryDetailDestination.Album(AlbumKey("lisa", "lisa", "")),
      LibraryDetailDestination.Artist("LISA"),
      LibraryDetailDestination.Section("new-releases", "New releases"),
      LibraryDetailDestination.Section("popular-albums", "Popular albums"),
      LibraryDetailDestination.Playlist(
        CatalogPlaylist(
          id = "playlist-1",
          name = "Favourites",
          trackIds = listOf("2061", "2062"),
          smart = false,
          pinned = true,
        ),
      ),
    )
    val restored = destinations.mapNotNull { decodeDetailDestination(encodeDetailDestination(it)) }
    assertEquals(destinations, restored)
  }

  @Test fun malformedSavedDetailIsIgnoredInsteadOfReplacingThePage() {
    assertEquals(null, decodeDetailDestination("album|broken"))
    assertEquals(null, decodeDetailDestination("unknown|value"))
  }
}
