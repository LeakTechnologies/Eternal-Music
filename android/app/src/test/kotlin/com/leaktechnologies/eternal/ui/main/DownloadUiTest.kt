package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadUiTest {
  @Test
  fun collectionStatePrecedencePrefersSubscriptionThenDownloadedThenTransfer() {
    val tracks = listOf("a", "b")
    assertEquals(
      CollectionDownloadState.None,
      collectionDownloadState(emptyList(), setOf("a"), "a", autoDownload = true),
    )
    assertEquals(
      CollectionDownloadState.AutoDownload,
      collectionDownloadState(tracks, setOf("a", "b"), "a", autoDownload = true),
    )
    assertEquals(
      CollectionDownloadState.Downloaded,
      collectionDownloadState(tracks, setOf("a", "b"), "a"),
    )
    assertEquals(
      CollectionDownloadState.Downloading,
      collectionDownloadState(tracks, setOf("a"), "b"),
    )
    assertEquals(
      CollectionDownloadState.Partial,
      collectionDownloadState(tracks, setOf("a"), null),
    )
    assertEquals(
      CollectionDownloadState.None,
      collectionDownloadState(tracks, emptySet(), null),
    )
  }

  @Test
  fun autoDownloadDescriptionStatesWhetherAllTracksAreLocal() {
    val complete = collectionDownloadDescription(CollectionDownloadState.AutoDownload, allDownloaded = true)
    val incomplete = collectionDownloadDescription(CollectionDownloadState.AutoDownload, allDownloaded = false)
    assertTrue(complete.contains("all tracks are on this phone"))
    assertTrue(incomplete.contains("missing tracks download automatically"))
  }

  @Test
  fun hostReportOmitsPhoneOnlyImports() {
    assertEquals(
      listOf("track-1", "track-2"),
      reportableDownloadIds(setOf("track-2", "local:imported", "track-1")),
    )
  }

  @Test
  fun copiedListCoversOnDeviceAndPreviouslyDownloadedTracks() {
    val onDevice = CatalogTrack(id = "a", title = "Alpha", artist = "Artist A")
    val previous = CatalogTrack(id = "b", title = "Beta", artist = "Artist B")
    val text = downloadedListText(listOf(onDevice), listOf(previous))
    assertTrue(text.contains("On this phone"))
    assertTrue(text.contains("- Alpha - Artist A"))
    assertTrue(text.contains("Previously downloaded - not on this phone"))
    assertTrue(text.contains("- Beta - Artist B"))
    assertFalse(text.contains("local:"))
  }
}
