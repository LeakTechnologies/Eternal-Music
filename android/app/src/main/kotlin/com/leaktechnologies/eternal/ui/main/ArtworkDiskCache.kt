package com.leaktechnologies.eternal.ui.main

import java.io.File

internal const val ARTWORK_DISK_LIMIT_BYTES = 64L * 1024 * 1024
internal const val ARTWORK_DISK_FILE_LIMIT_BYTES = 8L * 1024 * 1024

/**
 * Keep app-owned artwork derivatives bounded on disk. Older cache versions
 * accumulated thousands of originals and multi-megabyte derivatives on TV,
 * consuming hundreds of megabytes and starving in-app updates of free space.
 */
internal fun trimArtworkDiskDirectory(
  dir: File,
  maxBytes: Long,
  maxFileBytes: Long = ARTWORK_DISK_FILE_LIMIT_BYTES,
) {
  val files = dir.listFiles { file -> file.isFile && file.name.endsWith(".img") } ?: return
  var total = 0L
  val kept = ArrayList<File>(files.size)
  for (file in files) {
    val length = file.length()
    if (length > maxFileBytes) {
      file.delete()
      continue
    }
    total += length
    kept += file
  }
  if (total <= maxBytes) return
  kept.sortBy { it.lastModified() }
  for (file in kept) {
    if (total <= maxBytes) break
    val length = file.length()
    if (file.delete()) total = (total - length).coerceAtLeast(0L)
  }
}

internal fun writeArtworkDiskFile(
  dir: File,
  name: String,
  bytes: ByteArray,
  maxBytes: Long = ARTWORK_DISK_LIMIT_BYTES,
  maxFileBytes: Long = ARTWORK_DISK_FILE_LIMIT_BYTES,
): File? {
  if (bytes.size > maxFileBytes) return null
  if (!dir.exists() && !dir.mkdirs()) return null
  val target = File(dir, name)
  target.writeBytes(bytes)
  target.setLastModified(System.currentTimeMillis())
  trimArtworkDiskDirectory(dir, maxBytes, maxFileBytes)
  return target
}
