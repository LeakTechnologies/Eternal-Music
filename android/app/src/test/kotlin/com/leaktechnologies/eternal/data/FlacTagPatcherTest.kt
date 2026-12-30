package com.leaktechnologies.eternal.data

import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FlacTagPatcherTest {
  private fun vorbisBlock(comments: List<String>): ByteArray {
    val out = ByteArrayOutputStream()
    val vendor = "EternalTest".toByteArray(StandardCharsets.UTF_8)
    out.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(vendor.size).array())
    out.write(vendor)
    out.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(comments.size).array())
    for (comment in comments) {
      val bytes = comment.toByteArray(StandardCharsets.UTF_8)
      out.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(bytes.size).array())
      out.write(bytes)
    }
    return out.toByteArray()
  }

  private fun block(type: Int, data: ByteArray, last: Boolean): ByteArray {
    val out = ByteArrayOutputStream()
    out.write((type and 0x7f) or if (last) 0x80 else 0)
    out.write((data.size ushr 16) and 0xff)
    out.write((data.size ushr 8) and 0xff)
    out.write(data.size and 0xff)
    out.write(data)
    return out.toByteArray()
  }

  private fun flac(comments: List<String>, audio: ByteArray): ByteArray {
    val out = ByteArrayOutputStream()
    out.write("fLaC".toByteArray(StandardCharsets.US_ASCII))
    out.write(block(0, ByteArray(34), last = false))
    out.write(block(4, vorbisBlock(comments), last = false))
    out.write(block(1, ByteArray(12), last = true))
    out.write(audio)
    return out.toByteArray()
  }

  @Test fun downloadedCopyGetsUpdatedArtistWithoutTouchingAudio() {
    val audio = ByteArray(4096) { index -> (index % 251).toByte() }
    val source = flac(
      listOf("ARTIST=Lisa", "ENSEMBLE=Lisa", "ALBUM ARTIST=Lisa", "ALBUMARTIST=Lisa", "TITLE=New Woman"),
      audio,
    )
    val updates = mapOf(
      "ARTIST" to "LISA;feat. ROSAL\u00cdA",
      "ENSEMBLE" to "LISA;feat. ROSAL\u00cdA",
      "ALBUM ARTIST" to "LISA",
      "ALBUMARTIST" to "LISA",
    )
    val patched = FlacTagPatcher.patchBytes(source, updates, addMissing = false)
    assertNotNull(patched)
    val text = String(patched!!, Charsets.UTF_8)
    assertTrue(text.contains("ARTIST=LISA;feat. ROSAL\u00cdA"))
    assertTrue(text.contains("ENSEMBLE=LISA;feat. ROSAL\u00cdA"))
    assertTrue(text.contains("TITLE=New Woman"))
    assertArrayEquals(audio, patched.copyOfRange(patched.size - audio.size, patched.size))
    assertNull(FlacTagPatcher.patchBytes(patched, updates, addMissing = false))
  }

  @Test fun reconciliationDoesNotRewriteUnchangedOrMalformedFiles() {
    val audio = byteArrayOf(1, 2, 3, 4)
    val source = flac(listOf("ARTIST=LISA", "ENSEMBLE=LISA", "ALBUMARTIST=LISA"), audio)
    val updates = mapOf("ARTIST" to "LISA", "ENSEMBLE" to "LISA", "ALBUMARTIST" to "LISA")
    assertNull(FlacTagPatcher.patchBytes(source, updates, addMissing = false))
    assertNull(FlacTagPatcher.patchBytes("not a flac".toByteArray(), updates, addMissing = false))
    val missing = flac(listOf("TITLE=Only title"), audio)
    assertNull(
      FlacTagPatcher.patchBytes(
        missing,
        mapOf("ARTIST" to "LISA;feat. ROSAL\u00cdA"),
        addMissing = false,
      ),
    )
  }

  @Test fun filePatchIsAtomicInPlaceAndIdempotent() {
    val audio = ByteArray(16 * 1024) { index -> (index % 239).toByte() }
    val source = flac(
      listOf("ARTIST=Lisa", "ENSEMBLE=Lisa", "ALBUM ARTIST=Lisa", "ALBUMARTIST=Lisa"),
      audio,
    )
    val file = java.io.File.createTempFile("eternal-flac-test", ".flac")
    try {
      file.writeBytes(source)
      val updates = mapOf(
        "ARTIST" to "LISA;feat. ROSAL\u00cdA",
        "ENSEMBLE" to "LISA;feat. ROSAL\u00cdA",
        "ALBUM ARTIST" to "LISA",
        "ALBUMARTIST" to "LISA",
      )
      assertTrue(FlacTagPatcher.updateFileTags(file, updates))
      val patched = file.readBytes()
      assertTrue(String(patched, Charsets.UTF_8).contains("ARTIST=LISA;feat. ROSAL\u00cdA"))
      assertArrayEquals(audio, patched.copyOfRange(patched.size - audio.size, patched.size))
      assertFalse(FlacTagPatcher.updateFileTags(file, updates))
    } finally {
      file.delete()
    }
  }

  @Test fun missingCommentBlockIsAddedOnlyWhenAllowed() {
    val audio = byteArrayOf(9, 8, 7)
    val source = ByteArrayOutputStream().apply {
      write("fLaC".toByteArray(StandardCharsets.US_ASCII))
      write(block(0, ByteArray(34), last = true))
      write(audio)
    }.toByteArray()
    val updates = mapOf("ARTIST" to "LISA")
    assertNull(FlacTagPatcher.patchBytes(source, updates, addMissing = false))
    val patched = FlacTagPatcher.patchBytes(source, updates, addMissing = true)
    assertNotNull(patched)
    assertTrue(String(patched!!, Charsets.UTF_8).contains("ARTIST=LISA"))
    assertArrayEquals(audio, patched.copyOfRange(patched.size - audio.size, patched.size))
    assertFalse(patched.contentEquals(source))
  }
}
