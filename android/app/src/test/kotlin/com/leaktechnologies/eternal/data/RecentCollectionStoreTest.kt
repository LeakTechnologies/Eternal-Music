package com.leaktechnologies.eternal.data

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

class RecentCollectionStoreTest {
  @Test fun recordingMovesTheCollectionToFrontAndDeduplicatesByKindAndId() {
    val directory = File(System.getProperty("java.io.tmpdir"), "eternal-recent-${System.nanoTime()}")
    directory.mkdirs()
    try {
      val store = RecentCollectionStore(File(directory, "recent-collections.json"))
      store.record(
        RecentCollection(
          host = "host",
          kind = "album",
          id = "album-1",
          title = "Album one",
          playedAt = 100L,
        ),
      )
      store.record(
        RecentCollection(
          host = "host",
          kind = "playlist",
          id = "playlist-1",
          title = "Playlist one",
          playedAt = 200L,
        ),
      )
      val saved = store.record(
        RecentCollection(
          host = "host",
          kind = "album",
          id = "album-1",
          title = "Album one",
          playedAt = 300L,
        ),
      )
      assertEquals(listOf("album-1", "playlist-1"), saved.map { it.id })
      assertEquals(300L, saved.first().playedAt)
      assertEquals(2, store.load().size)
      assertEquals("album-1", store.load().first().id)
    } finally {
      directory.deleteRecursively()
    }
  }
}
