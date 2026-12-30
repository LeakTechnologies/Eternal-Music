package com.leaktechnologies.eternal.data

import java.io.File
import java.util.UUID
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/** One completed listen waiting for the desktop to become reachable again. */
@Serializable
data class PendingPlay(
  val id: String,
  val trackId: String,
  val playedAt: Long,
  val scope: String = "",
  val deviceId: String = "",
  val platform: String = "unknown",
  val localOffsetMinutes: Int? = null,
  val audibleMs: Long? = null,
  val durationMs: Long? = null,
  val sourceDetail: String? = null,
  val appVersion: String? = null,
  val playbackSessionId: String? = null,
)

/**
 * A bounded outbox for completed listens recorded while the host was offline.
 */
class PendingPlayStore(private val file: File) {
  companion object {
    // Keep a full year of offline listens so annual reporting does not lose
    // coverage when the desktop is unavailable for long periods.
    const val LIMIT = 20_000
    const val RETENTION_MS = 400L * 24L * 60L * 60L * 1000L
  }

  private val json = Json { ignoreUnknownKeys = true }

  @Synchronized
  fun load(now: Long = System.currentTimeMillis()): List<PendingPlay> = runCatching {
    if (!file.isFile) emptyList()
    else json.decodeFromString<List<PendingPlay>>(file.readText())
      .filter { it.playedAt >= now - RETENTION_MS }
      .sortedBy { it.playedAt }
      .takeLast(LIMIT)
  }.getOrDefault(emptyList())

  @Synchronized
  fun record(
    trackId: String,
    playedAt: Long = System.currentTimeMillis(),
    eventId: String = UUID.randomUUID().toString(),
    scope: String = "",
    deviceId: String = "",
    platform: String = "unknown",
    localOffsetMinutes: Int? = null,
    audibleMs: Long? = null,
    durationMs: Long? = null,
    sourceDetail: String? = null,
    appVersion: String? = null,
    playbackSessionId: String? = null,
  ): List<PendingPlay> {
    val entry = PendingPlay(
      eventId, trackId, playedAt, scope, deviceId, platform, localOffsetMinutes, audibleMs, durationMs, sourceDetail, appVersion, playbackSessionId
    )
    val entries = (load(playedAt).filterNot { it.id == eventId } + entry)
      .sortedBy { it.playedAt }
      .takeLast(LIMIT)
    write(entries)
    return entries
  }

  @Synchronized
  fun loadForScope(scope: String, now: Long = System.currentTimeMillis()): List<PendingPlay> =
    load(now).filter { it.scope == scope }

  @Synchronized
  fun remove(id: String): List<PendingPlay> {
    val entries = load().filterNot { it.id == id }
    write(entries)
    return entries
  }

  private fun write(entries: List<PendingPlay>) {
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
