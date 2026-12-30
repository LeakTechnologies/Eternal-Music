package com.leaktechnologies.eternal.data

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/**
 * Update Vorbis-comment fields inside an app-owned downloaded FLAC copy without
 * touching the compressed audio frames. User originals and host media files are
 * never passed here.
 */
internal object FlacTagPatcher {
  private const val BLOCK_VORBIS_COMMENT = 4

  private data class Block(val type: Int, val data: ByteArray)

  fun updatesForTrack(track: CatalogTrack): Map<String, String> {
    val updates = LinkedHashMap<String, String>()
    if (track.artist.isNotBlank()) {
      updates["ARTIST"] = track.artist
      updates["ENSEMBLE"] = track.artist
    }
    if (track.albumArtist.isNotBlank()) {
      updates["ALBUM ARTIST"] = track.albumArtist
      updates["ALBUMARTIST"] = track.albumArtist
    }
    return updates
  }

  /**
   * Rewrite the metadata prefix of a FLAC stream, preserving every non-comment
   * block and all trailing audio bytes. Returns null when the input is not a
   * valid FLAC metadata stream or no value changed.
   */
  fun patchBytes(
    source: ByteArray,
    updates: Map<String, String>,
    addMissing: Boolean = true,
  ): ByteArray? {
    if (source.size < 8 || source[0] != 'f'.code.toByte() || source[1] != 'L'.code.toByte() ||
      source[2] != 'a'.code.toByte() || source[3] != 'C'.code.toByte()
    ) return null
    val blocks = mutableListOf<Block>()
    var position = 4
    var last = false
    while (!last) {
      if (position + 4 > source.size) return null
      val header = source[position].toInt() and 0xff
      last = header and 0x80 != 0
      val type = header and 0x7f
      val length = ((source[position + 1].toInt() and 0xff) shl 16) or
        ((source[position + 2].toInt() and 0xff) shl 8) or
        (source[position + 3].toInt() and 0xff)
      val start = position + 4
      val end = start + length
      if (end > source.size) return null
      blocks += Block(type, source.copyOfRange(start, end))
      position = end
    }
    val audio = source.copyOfRange(position, source.size)
    var changed = false
    var foundComment = false
    val patchedBlocks = blocks.map { block ->
      if (block.type != BLOCK_VORBIS_COMMENT || foundComment) return@map block
      foundComment = true
      val updated = patchVorbisBlock(block.data, updates, addMissing) ?: return@map block
      if (!updated.contentEquals(block.data)) changed = true
      Block(block.type, updated)
    }.toMutableList()
    if (!foundComment) {
      if (!addMissing) return null
      val comment = buildVorbisBlock(ByteArray(0), updates) ?: return null
      val insertAt = if (patchedBlocks.isNotEmpty()) 1 else 0
      patchedBlocks.add(insertAt, Block(BLOCK_VORBIS_COMMENT, comment))
      changed = true
    }
    if (!changed) return null
    val output = ByteArrayOutputStream()
    output.write(byteArrayOf('f'.code.toByte(), 'L'.code.toByte(), 'a'.code.toByte(), 'C'.code.toByte()))
    patchedBlocks.forEachIndexed { index, block ->
      val finalBlock = index == patchedBlocks.lastIndex
      output.write((block.type and 0x7f) or if (finalBlock) 0x80 else 0)
      output.write((block.data.size ushr 16) and 0xff)
      output.write((block.data.size ushr 8) and 0xff)
      output.write(block.data.size and 0xff)
      output.write(block.data)
    }
    output.write(audio)
    return output.toByteArray()
  }

  private fun patchVorbisBlock(
    data: ByteArray,
    updates: Map<String, String>,
    addMissing: Boolean,
  ): ByteArray? {
    if (data.size < 8) return null
    val buffer = ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN)
    val vendorLength = buffer.int
    if (vendorLength < 0 || vendorLength > buffer.remaining()) return null
    val vendor = ByteArray(vendorLength).also(buffer::get)
    val count = buffer.int
    if (count < 0) return null
    val comments = ArrayList<Pair<String, String?>>()

    fun readComment(): String? {
      if (buffer.remaining() < 4) return null
      val length = buffer.int
      if (length < 0 || length > buffer.remaining()) return null
      return String(ByteArray(length).also(buffer::get), StandardCharsets.UTF_8)
    }

    repeat(count) {
      val comment = readComment() ?: return null
      val separator = comment.indexOf('=')
      if (separator > 0) {
        comments += comment.substring(0, separator) to comment.substring(separator + 1)
      } else {
        comments += comment to null
      }
    }
    val trailing = ByteArray(buffer.remaining()).also(buffer::get)
    val normalized = updates.mapKeys { it.key.trim().uppercase() }
    var changed = false
    val remaining = normalized.toMutableMap()
    val rewritten = comments.map { (key, value) ->
      val replacement = if (value != null) remaining.remove(key.trim().uppercase()) else null
      if (replacement != null && value != replacement) {
        changed = true
        key to replacement
      } else {
        key to value
      }
    }.toMutableList()
    if (addMissing) {
      for ((key, replacement) in remaining) {
        rewritten += key to replacement
        changed = true
      }
    }
    if (!changed) return data
    val encoded = ByteArrayOutputStream()
    val vendorValue = ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(vendor.size).array()
    encoded.write(vendorValue)
    encoded.write(vendor)
    encoded.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(rewritten.size).array())
    for ((key, value) in rewritten) {
      val text = if (value == null) key else "$key=$value"
      val bytes = text.toByteArray(StandardCharsets.UTF_8)
      encoded.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(bytes.size).array())
      encoded.write(bytes)
    }
    encoded.write(trailing)
    return encoded.toByteArray()
  }

  private fun buildVorbisBlock(
    vendor: ByteArray,
    updates: Map<String, String>,
  ): ByteArray? {
    val encoded = ByteArrayOutputStream()
    encoded.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(vendor.size).array())
    encoded.write(vendor)
    encoded.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(updates.size).array())
    for ((key, value) in updates) {
      val bytes = "$key=$value".toByteArray(StandardCharsets.UTF_8)
      encoded.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(bytes.size).array())
      encoded.write(bytes)
    }
    return encoded.toByteArray()
  }

  /**
   * Patch one app-owned downloaded FLAC atomically. Returns true only when the
   * file changed. Non-FLAC files are left untouched.
   */
  @Synchronized fun updateFileTags(file: File, updates: Map<String, String>): Boolean {
    if (!file.isFile || !file.name.endsWith(".flac", ignoreCase = true)) return false
    val prefix = ByteArrayOutputStream()
    var audioOffset = -1L
    RandomAccessFile(file, "r").use { input ->
      if (input.length() < 8) return false
      val magic = ByteArray(4)
      input.readFully(magic)
      if (magic[0] != 'f'.code.toByte() || magic[1] != 'L'.code.toByte() ||
        magic[2] != 'a'.code.toByte() || magic[3] != 'C'.code.toByte()
      ) return false
      prefix.write(magic)
      var last = false
      while (!last) {
        val header = ByteArray(4)
        input.readFully(header)
        last = (header[0].toInt() and 0x80) != 0
        val length = ((header[1].toInt() and 0xff) shl 16) or
          ((header[2].toInt() and 0xff) shl 8) or
          (header[3].toInt() and 0xff)
        if (length < 0 || input.filePointer + length > input.length()) return false
        val data = ByteArray(length)
        input.readFully(data)
        prefix.write(header)
        prefix.write(data)
      }
      audioOffset = input.filePointer
    }
    val patched = patchBytes(prefix.toByteArray(), updates, addMissing = false) ?: return false
    val temporary = File(file.parentFile, "${file.name}.tags.tmp")
    try {
      RandomAccessFile(file, "r").use { source ->
        source.seek(audioOffset)
        FileOutputStream(temporary).use { output ->
          output.write(patched)
          val buffer = ByteArray(64 * 1024)
          while (true) {
            val count = source.read(buffer)
            if (count < 0) break
            output.write(buffer, 0, count)
          }
          output.fd.sync()
        }
      }
      try {
        Files.move(
          temporary.toPath(), file.toPath(),
          StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE,
        )
      } catch (_: Exception) {
        Files.move(temporary.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING)
      }
      return true
    } catch (_: Exception) {
      temporary.delete()
      return false
    } finally {
      temporary.delete()
    }
  }
}
