package com.leaktechnologies.eternal.data

import java.io.File
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/** One offline or unacknowledged rating edit waiting for its paired host. */
@Serializable
data class PendingRating(
  val trackId: String,
  val rating: Int? = null,
  val updatedAt: Long,
  val scope: String,
  val deviceId: String = "",
)

/** A resolved rating value and the timestamp that produced it. */
data class ResolvedRating(val rating: Int?, val updatedAt: Long?)

/**
 * Pairing identity for local outboxes. A host id is preferred because the
 * address can change between LAN, Tailscale and re-pairing; the library name
 * separates hosts that serve more than one library.
 */
fun syncScope(hostId: String, host: String, library: String): String {
  val identity = hostId.trim().ifBlank { host.trim().lowercase() }
  return "$identity|${library.trim()}"
}

/**
 * Merge a downloaded local row with the host catalog using newest-wins
 * timestamps. Untimestamped legacy rows keep the previous host-first fallback.
 */
fun resolveTrackRating(
  localRating: Int?,
  localUpdatedAt: Long?,
  remoteRating: Int?,
  remoteUpdatedAt: Long?,
): ResolvedRating = when {
  localUpdatedAt == null && remoteUpdatedAt == null ->
    ResolvedRating(remoteRating ?: localRating, null)
  remoteUpdatedAt == null -> ResolvedRating(localRating, localUpdatedAt)
  localUpdatedAt == null -> ResolvedRating(remoteRating, remoteUpdatedAt)
  localUpdatedAt > remoteUpdatedAt -> ResolvedRating(localRating, localUpdatedAt)
  else -> ResolvedRating(remoteRating, remoteUpdatedAt)
}

/** Overlay an unsent local edit only while it is newer than the displayed value. */
fun applyPendingRating(base: ResolvedRating, pending: PendingRating?): ResolvedRating {
  if (pending == null) return base
  if (base.updatedAt != null && pending.updatedAt <= base.updatedAt) return base
  return ResolvedRating(pending.rating, pending.updatedAt)
}

/**
 * A bounded outbox keeping only the newest local edit per track and scope.
 * Entries stay until the paired host acknowledges that timestamp, so an
 * offline rating survives process death and reconnect.
 */
class PendingRatingStore(private val file: File) {
  companion object {
    const val LIMIT = 2_000
  }

  private val json = Json { ignoreUnknownKeys = true }

  @Synchronized
  fun load(): List<PendingRating> = runCatching {
    if (!file.isFile) emptyList()
    else json.decodeFromString<List<PendingRating>>(file.readText())
      .sortedBy { it.updatedAt }
      .takeLast(LIMIT)
  }.getOrDefault(emptyList())

  @Synchronized
  fun record(
    trackId: String,
    rating: Int?,
    updatedAt: Long,
    scope: String,
    deviceId: String = "",
  ): List<PendingRating> {
    val current = load()
    val existing = current.firstOrNull { it.trackId == trackId && it.scope == scope }
    if (existing != null && existing.updatedAt > updatedAt) return current
    val entry = PendingRating(trackId, rating, updatedAt, scope, deviceId)
    val entries = (current.filterNot { it.trackId == trackId && it.scope == scope } + entry)
      .sortedBy { it.updatedAt }
      .takeLast(LIMIT)
    write(entries)
    return entries
  }

  /** Remove an acknowledged edit only if no newer local edit replaced it. */
  @Synchronized
  fun remove(trackId: String, scope: String, updatedAt: Long): List<PendingRating> {
    val current = load()
    val entries = current.filterNot {
      it.trackId == trackId && it.scope == scope && it.updatedAt <= updatedAt
    }
    if (entries.size != current.size) write(entries)
    return entries
  }

  @Synchronized
  fun loadForScope(scope: String): List<PendingRating> =
    load().filter { it.scope == scope }.sortedBy { it.updatedAt }

  private fun write(entries: List<PendingRating>) {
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
