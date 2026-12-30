package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import org.junit.Assert.assertEquals
import org.junit.Test

class AlbumSortTest {
  private fun album(
    album: String,
    year: Int?,
    releaseDate: String? = null,
    dateAdded: String? = null,
  ) = listOf(
    CatalogTrack(
      id = album,
      title = "Track",
      artist = "Artist",
      album = album,
      albumArtist = "Artist",
      year = year,
      releaseDate = releaseDate,
      dateAdded = dateAdded,
    ),
  )

  private val albums = catalogAlbums(
    album("Beta", 2024, "2024-06-01", "2026-12-20T12:00:00Z") +
      album("Alpha", 2020, "2020-01-01", "2026-12-24T12:00:00Z") +
      album("Gamma", 2022, "2022-03-01", "2026-12-22T12:00:00Z"),
  )

  @Test
  fun albumNameOrdersBothAlphabeticalDirections() {
    assertEquals(
      listOf("Alpha", "Beta", "Gamma"),
      orderAlbumLibrary(albums, "", AlbumSortOption.Album, descending = false).map { it.title },
    )
    assertEquals(
      listOf("Gamma", "Beta", "Alpha"),
      orderAlbumLibrary(albums, "", AlbumSortOption.Album, descending = true).map { it.title },
    )
  }

  @Test
  fun releaseYearOrdersChronologicallyInBothDirections() {
    assertEquals(
      listOf("Alpha", "Gamma", "Beta"),
      orderAlbumLibrary(albums, "", AlbumSortOption.Year, descending = false).map { it.title },
    )
    assertEquals(
      listOf("Beta", "Gamma", "Alpha"),
      orderAlbumLibrary(albums, "", AlbumSortOption.Year, descending = true).map { it.title },
    )
  }

  @Test
  fun recentlyAddedOrdersChronologicallyInBothDirections() {
    assertEquals(
      listOf("Beta", "Gamma", "Alpha"),
      orderAlbumLibrary(albums, "", AlbumSortOption.RecentlyAdded, descending = false).map { it.title },
    )
    assertEquals(
      listOf("Alpha", "Gamma", "Beta"),
      orderAlbumLibrary(albums, "", AlbumSortOption.RecentlyAdded, descending = true).map { it.title },
    )
  }

  @Test
  fun searchStillFiltersChronologicalResults() {
    assertEquals(
      listOf("Gamma"),
      orderAlbumLibrary(albums, "Gamma", AlbumSortOption.RecentlyAdded, descending = true).map { it.title },
    )
  }
}
