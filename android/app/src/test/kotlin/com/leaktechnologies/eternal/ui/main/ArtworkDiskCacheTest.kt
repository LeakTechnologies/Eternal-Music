package com.leaktechnologies.eternal.ui.main

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ArtworkDiskCacheTest {
  private fun tempDir(): File =
    Files.createTempDirectory("eternal-artwork-test").toFile()

  @Test
  fun trimDeletesOldestArtworkWhenOverLimit() {
    val dir = tempDir()
    try {
      val old = File(dir, "old.img").apply {
        writeBytes(ByteArray(60))
        setLastModified(1_000L)
      }
      val recent = File(dir, "recent.img").apply {
        writeBytes(ByteArray(60))
        setLastModified(2_000L)
      }
      trimArtworkDiskDirectory(dir, maxBytes = 100L)
      assertFalse(old.exists())
      assertTrue(recent.exists())
      assertTrue(dir.listFiles().orEmpty().sumOf { it.length() } <= 100L)
    } finally {
      dir.deleteRecursively()
    }
  }

  @Test
  fun trimDiscardsOversizedLegacyDerivatives() {
    val dir = tempDir()
    try {
      val legacy = File(dir, "legacy.img").apply {
        writeBytes(ByteArray(200))
        setLastModified(3_000L)
      }
      trimArtworkDiskDirectory(dir, maxBytes = 500L, maxFileBytes = 100L)
      assertFalse(legacy.exists())
    } finally {
      dir.deleteRecursively()
    }
  }

  @Test
  fun writeSkipsOversizedImagesAndKeepsDirectoryBounded() {
    val dir = tempDir()
    try {
      assertNull(
        writeArtworkDiskFile(
          dir,
          "huge.img",
          ByteArray(101),
          maxBytes = 100L,
          maxFileBytes = 100L,
        )
      )
      val first = writeArtworkDiskFile(
        dir,
        "first.img",
        ByteArray(60),
        maxBytes = 100L,
        maxFileBytes = 100L,
      )
      assertTrue(first != null)
      first!!.setLastModified(1_000L)
      val second = writeArtworkDiskFile(
        dir,
        "second.img",
        ByteArray(60),
        maxBytes = 100L,
        maxFileBytes = 100L,
      )
      assertTrue(second != null)
      assertFalse(first.exists())
      assertTrue(second!!.exists())
      assertTrue(dir.listFiles().orEmpty().sumOf { it.length() } <= 100L)
    } finally {
      dir.deleteRecursively()
    }
  }
}
