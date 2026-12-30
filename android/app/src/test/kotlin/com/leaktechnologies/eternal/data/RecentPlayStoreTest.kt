package com.leaktechnologies.eternal.data

import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class RecentPlayStoreTest {
  private fun track(id: String, title: String = id) = CatalogTrack(id = id, title = title)

  @Test
  fun newestPlayIsFirstAndReplayingMovesTheTrackToTheTop() {
    val dir = Files.createTempDirectory("eternal-recent").toFile()
    try {
      val store = RecentPlayStore(java.io.File(dir, "recent.json"))
      store.record(RecentPlayStore.LOCAL_HOST, track("a"), 1L)
      store.record(RecentPlayStore.LOCAL_HOST, track("b"), 2L)
      val moved = store.record(RecentPlayStore.LOCAL_HOST, track("a"), 3L)

      assertEquals(listOf("a", "b"), moved.map { it.track.id })
      assertEquals("a", store.load().first().track.id)
    } finally {
      dir.deleteRecursively()
    }
  }

  @Test
  fun twoLibrariesDoNotShareHistoryAndLocalHistorySurvivesBoth() {
    val dir = Files.createTempDirectory("eternal-recent").toFile()
    try {
      val store = RecentPlayStore(java.io.File(dir, "recent.json"))
      store.record("desk-a", track("remote-a"), 1L)
      store.record("desk-b", track("remote-b"), 2L)
      store.record(RecentPlayStore.LOCAL_HOST, track("local"), 3L)

      assertEquals(listOf("remote-a"), store.load().filter { it.host == "desk-a" }.map { it.track.id })
      assertEquals(listOf("remote-b"), store.load().filter { it.host == "desk-b" }.map { it.track.id })
      assertEquals(listOf("local"), store.load().filter { it.host == RecentPlayStore.LOCAL_HOST }.map { it.track.id })
    } finally {
      dir.deleteRecursively()
    }
  }

  @Test
  fun historyIsBoundedAndCorruptDataIsNotFatal() {
    val dir = Files.createTempDirectory("eternal-recent").toFile()
    try {
      val file = java.io.File(dir, "recent.json")
      val store = RecentPlayStore(file)
      repeat(RecentPlayStore.LIMIT + 5) { index ->
        store.record(RecentPlayStore.LOCAL_HOST, track("track-$index"), index.toLong())
      }
      assertEquals(RecentPlayStore.LIMIT, store.load().size)
      assertEquals("track-${RecentPlayStore.LIMIT + 4}", store.load().first().track.id)

      file.writeText("not a recent-play list")
      assertTrue(store.load().isEmpty())
      assertEquals("track-new", store.record(RecentPlayStore.LOCAL_HOST, track("track-new"), 99L).first().track.id)
    } finally {
      dir.deleteRecursively()
    }
  }

  @Test
  fun storedTrackDoesNotKeepATransientLocalPath() {
    val dir = Files.createTempDirectory("eternal-recent").toFile()
    try {
      val store = RecentPlayStore(java.io.File(dir, "recent.json"))
      val local = track("local").copy(localUri = "file:///private/audio.flac", localArtworkUri = "file:///private/art.jpg")
      store.record(RecentPlayStore.LOCAL_HOST, local, 1L)

      val restored = store.load().single().track
      assertEquals(null, restored.localUri)
      assertEquals(null, restored.localArtworkUri)
      assertEquals("local", restored.id)
    } finally {
      dir.deleteRecursively()
    }
  }
}
