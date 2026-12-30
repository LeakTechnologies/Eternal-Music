package com.leaktechnologies.eternal.data

import java.io.File
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/** One local play event. Only the identity and time are retained. */
@Serializable
data class PlayEvent(
  val host: String,
  val trackId: String,
  val playedAt: Long,
)

/**
 * A bounded local play history for Home artist rankings.
 *
 * Recent windows need event timestamps, which the synced catalog does not carry.
 * The history stays on the phone and is not uploaded. All-time ranking still
 * uses the host's lifetime play count.
 */
class PlayHistoryStore(private val file: File) {
  companion object {
    const val LIMIT = 20_000
    const val RETENTION_MS = 400L * 24L * 60L * 60L * 1000L
  }

  private val json = Json { ignoreUnknownKeys = true }

  @Synchronized
  fun load(now: Long = System.currentTimeMillis()): List<PlayEvent> = runCatching {
    if (!file.isFile) emptyList()
    else json.decodeFromString<List<PlayEvent>>(file.readText())
      .filter { it.playedAt >= now - RETENTION_MS }
      .sortedByDescending { it.playedAt }
      .take(LIMIT)
  }.getOrDefault(emptyList())

  @Synchronized
  fun record(
    host: String,
    trackId: String,
    playedAt: Long = System.currentTimeMillis(),
  ): List<PlayEvent> {
    val entries = (listOf(PlayEvent(host, trackId, playedAt)) + load(playedAt))
      .sortedByDescending { it.playedAt }
      .take(LIMIT)
    write(entries)
    return entries
  }

  /** Seed the new history from the older recent-play file after an upgrade. */
  @Synchronized
  fun replace(entries: List<PlayEvent>): List<PlayEvent> {
    val bounded = entries
      .filter { it.playedAt >= System.currentTimeMillis() - RETENTION_MS }
      .sortedByDescending { it.playedAt }
      .take(LIMIT)
    write(bounded)
    return bounded
  }

  private fun write(entries: List<PlayEvent>) {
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
