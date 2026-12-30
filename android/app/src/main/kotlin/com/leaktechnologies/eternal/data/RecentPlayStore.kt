package com.leaktechnologies.eternal.data

import java.io.File
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/** One play, keyed to a library address. Local files use the empty host key. */
@Serializable
data class RecentPlay(
  val host: String,
  val track: CatalogTrack,
  val playedAt: Long,
)

/**
 * One played collection (album or playlist) for the Home Recently played row.
 * Tracks and collections are combined by played time in Home.
 */
@Serializable
data class RecentCollection(
  val host: String,
  val kind: String,
  val id: String,
  val title: String,
  val subtitle: String = "",
  val coverTrackId: String? = null,
  val trackIds: List<String> = emptyList(),
  val playedAt: Long,
)

class RecentCollectionStore(private val file: File) {
  companion object {
    const val LIMIT = 24
  }

  private val json = Json { ignoreUnknownKeys = true }

  @Synchronized
  fun load(): List<RecentCollection> = runCatching {
    if (!file.isFile) emptyList()
    else json.decodeFromString<List<RecentCollection>>(file.readText())
      .sortedByDescending { it.playedAt }
      .take(LIMIT)
  }.getOrDefault(emptyList())

  @Synchronized
  fun record(entry: RecentCollection): List<RecentCollection> {
    val entries = (listOf(entry) + load().filterNot {
      it.host == entry.host && it.kind == entry.kind && it.id == entry.id
    })
      .sortedByDescending { it.playedAt }
      .take(LIMIT)
    write(entries)
    return entries
  }

  private fun write(entries: List<RecentCollection>) {
    file.parentFile?.mkdirs()
    val encoded = json.encodeToString(entries)
    val temporary = File(file.parentFile, "${file.name}.tmp")
    temporary.writeText(encoded)
    if (!temporary.renameTo(file)) {
      file.writeText(encoded)
      temporary.delete()
    }
  }
}

/**
 * A small, private, on-device listening history.
 *
 * It records what was actually played long enough to count, not every tap. The
 * host/address key keeps two paired desktops from sharing a list, while local
 * imports stay available when no desktop is reachable. Nothing is uploaded.
 */
class RecentPlayStore(private val file: File) {
  companion object {
    const val LIMIT = 40
    const val LOCAL_HOST = ""
  }

  private val json = Json { ignoreUnknownKeys = true }

  @Synchronized
  fun load(): List<RecentPlay> = runCatching {
    if (!file.isFile) emptyList()
    else json.decodeFromString<List<RecentPlay>>(file.readText())
      .sortedByDescending { it.playedAt }
      .take(LIMIT)
  }.getOrDefault(emptyList())

  /** Return the new list so the caller can publish it without a second read. */
  @Synchronized
  fun record(host: String, track: CatalogTrack, playedAt: Long = System.currentTimeMillis()): List<RecentPlay> {
    val stored = track.copy(localUri = null, localArtworkUri = null)
    val entries = (listOf(RecentPlay(host, stored, playedAt)) + load().filterNot {
      it.host == host && it.track.id == track.id
    })
      .sortedByDescending { it.playedAt }
      .take(LIMIT)
    write(entries)
    return entries
  }

  private fun write(entries: List<RecentPlay>) {
    file.parentFile?.mkdirs()
    val encoded = json.encodeToString(entries)
    val temporary = File(file.parentFile, "${file.name}.tmp")
    temporary.writeText(encoded)
    // rename is atomic within the app-private directory on Android. If a
    // platform refuses the replacement, fall back to the direct write rather
    // than lose the new entry.
    if (!temporary.renameTo(file)) {
      file.writeText(encoded)
      temporary.delete()
    }
  }
}
