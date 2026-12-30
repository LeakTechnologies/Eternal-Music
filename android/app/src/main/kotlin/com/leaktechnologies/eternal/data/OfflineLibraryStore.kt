package com.leaktechnologies.eternal.data

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.OpenableColumns
import android.util.AtomicFile
import com.leaktechnologies.eternal.data.LyricsReply
import java.io.File
import java.security.MessageDigest
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/** Newer play count wins; an absent side yields the other, and both absent stays unknown. */
internal fun mergedPlayCount(remote: Int?, local: Int?): Int? = when {
  remote == null -> local
  local == null -> remote
  else -> maxOf(remote, local)
}

/** App-owned original-byte copies. Import never edits or removes the source. */
class OfflineLibraryStore(private val context: Context,
  private val root: File = File(context.noBackupFilesDir, "offline-library")) {
  private val json = Json { ignoreUnknownKeys = true }
  // The index lives in backed-up storage so a reinstall knows what was
  // downloaded; the audio bytes stay in no-backup storage.
  private val indexRoot = File(context.filesDir, "offline-downloads")
  private val indexFile = File(indexRoot, "index.json")
  private val index get() = AtomicFile(indexFile)

  init {
    runCatching {
      val legacy = File(root, "index.json")
      if (!indexFile.exists() && !File(indexRoot, "index.json.bak").exists() && legacy.isFile) {
        indexRoot.mkdirs()
        legacy.copyTo(indexFile, overwrite = true)
      }
    }
  }
  @Serializable private data class Entry(
    val filename: String,
    val sha256: String,
    val track: CatalogTrack,
    val artwork: String? = null,
    val lyrics: String? = null,
  )
  data class ImportResult(val added: Int, val skipped: Int, val failed: Int)

  private fun entries(): List<Entry> {
    if (!indexFile.exists() && !File(indexRoot, "index.json.bak").exists()) return emptyList()
    return index.openRead().bufferedReader(Charsets.UTF_8).use { json.decodeFromString<List<Entry>>(it.readText()) }
  }
  private fun file(entry: Entry): File? = File(root, entry.filename).takeIf {
    it.canonicalFile.parentFile == root.canonicalFile && it.isFile
  }
  @Synchronized fun tracks(): List<CatalogTrack> = entries().mapNotNull { entry ->
    file(entry)?.let { audio ->
      val artwork = entry.artwork?.let { File(root, it) }?.takeIf { it.canonicalFile.parentFile == root.canonicalFile && it.isFile }
      entry.track.copy(localUri = audio.toURI().toString(), localArtworkUri = artwork?.toURI()?.toString())
    }
  }

  /** Read STREAMINFO without decoding or changing FLAC audio. Unknown headers stay unknown. */
  private fun flacProperties(file: File): Triple<Int, Int, Int>? = runCatching {
    java.io.DataInputStream(file.inputStream()).use { input ->
      val header = ByteArray(8); input.readFully(header)
      if (String(header, 0, 4, Charsets.US_ASCII) != "fLaC" || (header[4].toInt() and 0x7f) != 0 ||
        header[5].toInt() != 0 || header[6].toInt() != 0 || header[7].toInt() != 34) return null
      val info = ByteArray(34); input.readFully(info)
      val packed = info[12].toInt() and 0xff
      val rate = ((info[10].toInt() and 0xff) shl 12) or ((info[11].toInt() and 0xff) shl 4) or (packed ushr 4)
      val channels = ((packed ushr 1) and 7) + 1
      val depth = (((packed and 1) shl 4) or ((info[13].toInt() and 0xff) ushr 4)) + 1
      if (rate <= 0) null else Triple(depth, rate, channels)
    }
  }.getOrNull()

  /** Reserve an app-private temporary file for a host download. */
  @Synchronized fun newDownloadTemp(track: CatalogTrack): File {
    root.mkdirs()
    val extension = track.format.lowercase().takeIf {
      it in setOf("flac", "mp3", "m4a", "aac", "wav", "aiff", "aif", "ogg", "opus")
    } ?: "audio"
    return File.createTempFile("download-", ".$extension", root)
  }

  /**
   * Publish a verified download only after its bytes and optional artwork are
   * complete. The index is replaced atomically; the remote identity remains the
   * track id while localUri is applied when the offline catalog is read.
   */
  @Synchronized fun publishDownload(
    track: CatalogTrack,
    temporary: File,
    sha256: String,
    artworkBytes: ByteArray?,
    lyricsReply: LyricsReply? = null,
  ): CatalogTrack? {
    if (!temporary.isFile || temporary.canonicalFile.parentFile != root.canonicalFile) return null
    root.mkdirs()
    val records = entries().associateBy { it.track.id }.toMutableMap()
    val extension = temporary.extension.ifBlank { "audio" }
    val audio = File(root, "download-${sha256.take(16)}.$extension")
    val artwork = artworkBytes?.let {
      File(root, "download-${sha256.take(16)}.art").also { file -> file.writeBytes(it) }
    }
    val lyrics = lyricsReply?.let {
      File(root, "download-${sha256.take(16)}.lyrics.json").also { file ->
        file.writeText(json.encodeToString(it), Charsets.UTF_8)
      }
    }
    val previous = records[track.id]
    if (!temporary.renameTo(audio)) {
      temporary.copyTo(audio, overwrite = true)
      temporary.delete()
    }
    previous?.let { old ->
      if (old.filename != audio.name) File(root, old.filename).delete()
      old.artwork?.takeIf { it != artwork?.name }?.let { File(root, it).delete() }
      old.lyrics?.takeIf { it != lyrics?.name }?.let { File(root, it).delete() }
    }
    records[track.id] = Entry(
      filename = audio.name,
      sha256 = sha256,
      track = track.copy(localUri = null, localArtworkUri = null),
      artwork = artwork?.name,
      lyrics = lyrics?.name,
    )
    val output = index.startWrite()
    try {
      output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8))
      index.finishWrite(output)
    } catch (error: Exception) {
      index.failWrite(output)
      throw error
    }
    return track.copy(localUri = audio.toURI().toString(), localArtworkUri = artwork?.toURI()?.toString())
  }

  /**
   * Persist a rating and its edit timestamp on an indexed local copy. Newer
   * edits win so reordered IO work cannot overwrite the last choice.
   */
  @Synchronized fun updateMetadata(track: CatalogTrack): Boolean {
    val records = entries().associateBy { it.track.id }.toMutableMap()
    val entry = records[track.id] ?: return false
    val current = entry.track
    val mergedPlayCount = mergedPlayCount(track.playCount, current.playCount)
    val merged = current.copy(
      title = track.title.ifBlank { current.title },
      artist = track.artist.ifBlank { current.artist },
      displayArtist = track.displayArtist.ifBlank { current.displayArtist },
      artistCredits = if (track.artistCredits.credits.isNotEmpty()) track.artistCredits else current.artistCredits,
      albumArtist = track.albumArtist.ifBlank { current.albumArtist },
      displayAlbumArtist = track.displayAlbumArtist.ifBlank { current.displayAlbumArtist },
      albumArtistCredits = if (track.albumArtistCredits.credits.isNotEmpty()) track.albumArtistCredits else current.albumArtistCredits,
      album = track.album.ifBlank { current.album },
      genre = track.genre ?: current.genre,
      year = track.year ?: current.year,
      trackNumber = track.trackNumber ?: current.trackNumber,
      discNumber = track.discNumber ?: current.discNumber,
      playCount = mergedPlayCount,
    )
    if (merged == current) return true
    val audioMetadataChanged =
      merged.artist != current.artist ||
        merged.albumArtist != current.albumArtist
    if (audioMetadataChanged) {
      file(entry)?.let { audio ->
        FlacTagPatcher.updateFileTags(audio, FlacTagPatcher.updatesForTrack(merged))
      }
    }
    records[track.id] = entry.copy(track = merged)
    val output = index.startWrite()
    try {
      output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8))
      index.finishWrite(output)
    } catch (error: Exception) {
      index.failWrite(output)
      throw error
    }
    return true
  }

  /**
   * Persist a host-confirmed or optimistic play count on a downloaded copy.
   * Counts only move forward, so an older local cache or delayed response can
   * never roll a downloaded track's play count back.
   */
  @Synchronized fun updatePlayCount(trackId: String, playCount: Int): Boolean =
    updatePlayCounts(mapOf(trackId to playCount)) == 1

  /** Persist many newer play counts in one atomic index write. */
  @Synchronized fun updatePlayCounts(updates: Map<String, Int>): Int {
    if (updates.isEmpty()) return 0
    val records = entries().associateBy { it.track.id }.toMutableMap()
    var changed = 0
    for ((trackId, playCount) in updates) {
      val entry = records[trackId] ?: continue
      val current = entry.track.playCount ?: 0
      if (playCount <= current) continue
      records[trackId] = entry.copy(track = entry.track.copy(playCount = playCount))
      changed += 1
    }
    if (changed == 0) return 0
    val output = index.startWrite()
    try {
      output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8))
      index.finishWrite(output)
    } catch (error: Exception) {
      index.failWrite(output)
      throw error
    }
    return changed
  }

  /**
   * Bring verified, app-owned downloaded copies' embedded tags in line with
   * their stored catalog metadata (for example after a host-side correction).
   */
  @Synchronized fun reconcileAudioTags(latest: List<CatalogTrack> = emptyList()): Int {
    val byId = latest.associateBy { it.id }
    var changed = 0
    for (entry in entries()) {
      val audio = file(entry) ?: continue
      val track = byId[entry.track.id] ?: entry.track
      if (FlacTagPatcher.updateFileTags(audio, FlacTagPatcher.updatesForTrack(track))) {
        changed++
      }
    }
    return changed
  }

  @Synchronized fun updateRating(trackId: String, rating: Int?, ratingUpdatedAt: Long): Boolean {
    val records = entries().associateBy { it.track.id }.toMutableMap()
    val entry = records[trackId] ?: return false
    val existing = entry.track.ratingUpdatedAt
    if (existing != null && ratingUpdatedAt <= existing) return false
    records[trackId] = entry.copy(
      track = entry.track.copy(rating = rating, ratingUpdatedAt = ratingUpdatedAt),
    )
    val output = index.startWrite()
    try {
      output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8))
      index.finishWrite(output)
    } catch (error: Exception) {
      index.failWrite(output)
      throw error
    }
    return true
  }

  @Synchronized fun remove(trackId: String): Boolean {
    val records = entries().associateBy { it.track.id }.toMutableMap()
    val entry = records.remove(trackId) ?: return false
    File(root, entry.filename).delete()
    entry.artwork?.let { File(root, it).delete() }
    entry.lyrics?.let { File(root, it).delete() }
    val output = index.startWrite()
    try {
      output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8))
      index.finishWrite(output)
    } catch (error: Exception) {
      index.failWrite(output)
      throw error
    }
    return true
  }

  /** Remove every indexed app-owned copy, including artwork, in one update. */
  @Synchronized fun removeAll(): Int {
    val records = entries()
    if (records.isEmpty()) return 0
    records.forEach { entry ->
      File(root, entry.filename).delete()
      entry.artwork?.let { File(root, it).delete() }
      entry.lyrics?.let { File(root, it).delete() }
    }
    val output = index.startWrite()
    try {
      output.write("[]".toByteArray(Charsets.UTF_8))
      index.finishWrite(output)
    } catch (error: Exception) {
      index.failWrite(output)
      throw error
    }
    return records.size
  }

  /** Cached artwork bytes for an offline copy, if one has been stored. */
  @Synchronized fun artwork(trackId: String): ByteArray? {
    val entry = entries().firstOrNull { it.track.id == trackId } ?: return null
    val name = entry.artwork ?: return null
    val file = File(root, name).takeIf {
      it.canonicalFile.parentFile == root.canonicalFile && it.isFile
    } ?: return null
    return runCatching { file.readBytes() }.getOrNull()
  }

  /** A file URI for cached download artwork, suitable for MediaSession metadata. */
  @Synchronized fun artworkUri(trackId: String): String? {
    val entry = entries().firstOrNull { it.track.id == trackId } ?: return null
    val name = entry.artwork ?: return null
    val file = File(root, name).takeIf {
      it.canonicalFile.parentFile == root.canonicalFile && it.isFile
    } ?: return null
    return file.toURI().toString()
  }

  /** Attach artwork fetched later to an existing download without replacing audio. */
  @Synchronized fun cacheArtwork(trackId: String, bytes: ByteArray): Boolean {
    val records = entries().associateBy { it.track.id }.toMutableMap()
    val entry = records[trackId] ?: return false
    val file = File(root, "download-${entry.sha256.take(16)}.art")
    return runCatching {
      file.writeBytes(bytes)
      val previous = entry.artwork
      records[trackId] = entry.copy(artwork = file.name)
      val output = index.startWrite()
      try {
        output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8))
        index.finishWrite(output)
      } catch (error: Exception) {
        index.failWrite(output)
        throw error
      }
      previous?.takeIf { it != file.name }?.let { File(root, it).delete() }
      true
    }.getOrDefault(false)
  }

  /** Cached lyrics for a downloaded copy, if the host supplied them. */
  @Synchronized fun lyrics(trackId: String): LyricsReply? {
    val entry = entries().firstOrNull { it.track.id == trackId } ?: return null
    val name = entry.lyrics ?: return null
    val file = File(root, name).takeIf {
      it.canonicalFile.parentFile == root.canonicalFile && it.isFile
    } ?: return null
    return runCatching { json.decodeFromString<LyricsReply>(file.readText(Charsets.UTF_8)) }.getOrNull()
  }

  /**
   * Attach lyrics fetched later to an existing download. Older downloads were
   * published before lyrics were cached; this fills that gap without replacing
   * the audio, artwork or index identity.
   */
  @Synchronized fun cacheLyrics(trackId: String, reply: LyricsReply): Boolean {
    val records = entries().associateBy { it.track.id }.toMutableMap()
    val entry = records[trackId] ?: return false
    val file = File(root, "download-${entry.sha256.take(16)}.lyrics.json")
    return runCatching {
      file.writeText(json.encodeToString(reply), Charsets.UTF_8)
      val previous = entry.lyrics
      records[trackId] = entry.copy(lyrics = file.name)
      val output = index.startWrite()
      try {
        output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8))
        index.finishWrite(output)
      } catch (error: Exception) {
        index.failWrite(output)
        throw error
      }
      previous?.takeIf { it != file.name }?.let { File(root, it).delete() }
      true
    }.getOrDefault(false)
  }

  @Synchronized fun isDownloaded(trackId: String): Boolean =
    !trackId.startsWith("local:") && entries().any { it.track.id == trackId && file(it) != null }

  /** Ids the index remembers, including entries whose audio did not survive a reinstall. */
  @Synchronized fun rememberedIds(): Set<String> = entries().map { it.track.id }.toSet()

  /** Ids whose audio is actually present on this device. */
  @Synchronized fun availableIds(): Set<String> = entries().filter { file(it) != null }.map { it.track.id }.toSet()

  @Synchronized fun importFiles(uris: List<Uri>): ImportResult {
    root.mkdirs()
    val records = entries().associateBy { it.track.id }.toMutableMap()
    val created = mutableListOf<File>()
    var added = 0; var skipped = 0; var failed = 0
    try {
      uris.distinct().forEach { uri ->
        val attemptCopies = mutableListOf<File>()
        try {
          require(uri.scheme == "content" || uri.scheme == "file") { "Choose an audio document." }
          val identity = MessageDigest.getInstance("SHA-256").digest(uri.toString().toByteArray(Charsets.UTF_8))
            .joinToString("") { "%02x".format(it) }
          val id = "local:$identity"
          if (records[id]?.let(::file) != null) { skipped++; return@forEach }
          var name = uri.lastPathSegment.orEmpty()
          if (uri.scheme == "content") context.contentResolver.query(uri,
            arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) name = it.getString(0).orEmpty()
          }
          val extension = name.substringAfterLast('.', "").lowercase()
            .takeIf { it in setOf("flac", "mp3", "m4a", "aac", "wav", "aiff", "aif", "ogg", "opus") } ?: "audio"
          // A fresh file is committed to the index only after its copy and metadata succeed.
          val destination = File.createTempFile("import-", ".$extension", root)
          attemptCopies.add(destination)
          created.add(destination)
          val digest = MessageDigest.getInstance("SHA-256")
          context.contentResolver.openInputStream(uri).use { input ->
            requireNotNull(input) { "The chosen file cannot be read." }
            destination.outputStream().use { output ->
              val bytes = ByteArray(64 * 1024)
              while (true) { val count = input.read(bytes); if (count < 0) break
                output.write(bytes, 0, count); digest.update(bytes, 0, count) }
            }
          }
          var picture: ByteArray? = null
          val metadata = MediaMetadataRetriever()
          val track = try {
            metadata.setDataSource(destination.absolutePath)
            fun text(key: Int) = metadata.extractMetadata(key)?.takeIf { it.isNotBlank() }
            val duration = text(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()
            require(duration != null && duration > 0) { "The file has no readable audio duration." }
            picture = metadata.embeddedPicture?.takeIf { it.size <= 32 * 1024 * 1024 }
            val flac = flacProperties(destination)
            CatalogTrack(id, text(MediaMetadataRetriever.METADATA_KEY_TITLE) ?: name.substringBeforeLast('.').ifBlank { "Untitled" },
              artist = text(MediaMetadataRetriever.METADATA_KEY_ARTIST).orEmpty(),
              album = text(MediaMetadataRetriever.METADATA_KEY_ALBUM).orEmpty(),
              albumArtist = text(MediaMetadataRetriever.METADATA_KEY_ALBUMARTIST).orEmpty(),
              durationMs = duration, sizeBytes = destination.length(), format = if (flac != null) "FLAC" else extension.uppercase(),
              bitDepth = flac?.first, sampleRateHz = flac?.second, channels = flac?.third,
              bitRateKbps = text(MediaMetadataRetriever.METADATA_KEY_BITRATE)?.toIntOrNull()?.div(1000))
          } finally { metadata.release() }
          val art = picture?.let { bytes -> File.createTempFile("art-", ".image", root).also {
            attemptCopies.add(it); created.add(it); it.writeBytes(bytes)
          } }
          records[id] = Entry(destination.name, digest.digest().joinToString("") { "%02x".format(it) }, track, art?.name)
          added++
        } catch (_: Exception) {
          attemptCopies.forEach { it.delete(); created.remove(it) }; failed++
        }
      }
      if (added > 0) {
        val output = index.startWrite()
        try { output.write(json.encodeToString(records.values.toList()).toByteArray(Charsets.UTF_8)); index.finishWrite(output) }
        catch (error: Exception) { index.failWrite(output); throw error }
      }
      return ImportResult(added, skipped, failed)
    } catch (error: Exception) {
      // Only unindexed app-created copies are removed; source URIs are never deleted.
      created.forEach { it.delete() }; throw error
    }
  }
}

/** Last remote metadata, host-scoped and private; credentials never enter this file. */
class CatalogCache(private val file: File) {
  private val json = Json { ignoreUnknownKeys = true }
  @Serializable private data class Saved(val host: String, val catalog: Catalog)
  @Synchronized fun load(host: String): Catalog? = runCatching {
    AtomicFile(file).openRead().bufferedReader(Charsets.UTF_8).use {
      json.decodeFromString<Saved>(it.readText()).takeIf { it.host == host }?.catalog
    }
  }.getOrNull()
  @Synchronized fun save(host: String, catalog: Catalog) {
    file.parentFile?.mkdirs()
    val atomic = AtomicFile(file); val output = atomic.startWrite()
    try {
      output.write(json.encodeToString(Saved(host, catalog.copy(tracks = catalog.tracks.filter { it.localUri == null }))).toByteArray(Charsets.UTF_8))
      atomic.finishWrite(output)
    } catch (error: Exception) { atomic.failWrite(output); throw error }
  }
  @Synchronized fun clear() = AtomicFile(file).delete()
}
