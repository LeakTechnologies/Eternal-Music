package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertEquals
import org.junit.Test

class DownloadStatusTest {
  @Test
  fun byteProgressDoesNotReplaceTheBatchTrackTotal() {
    val batch = DownloadStatus(
      label = "Downloading album 1/7: Drama",
      trackId = "track-1",
      completed = 0,
      total = 7,
      batchLabel = "album",
    )

    val progress = withDownloadPercent(batch, 42)

    assertEquals(42, progress.percent)
    assertEquals(7, progress.total)
    assertEquals(0, progress.completed)
  }
}
