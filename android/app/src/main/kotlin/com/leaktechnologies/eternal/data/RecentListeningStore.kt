package com.leaktechnologies.eternal.data

import java.io.File
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

@Serializable
private data class RecentListeningCache(
  val windows: Map<String, Map<String, Int>> = emptyMap(),
)

/** Last host recent-track play counts, kept per host and ranking window. */
class RecentListeningStore(private val file: File) {
  private val json = Json { ignoreUnknownKeys = true }

  @Synchronized
  fun load(key: String): Map<String, Int>? = read().windows[key]?.takeIf { it.isNotEmpty() }

  @Synchronized
  fun save(key: String, counts: Map<String, Int>) {
    val current = read().windows.toMutableMap()
    current[key] = counts.filterValues { it > 0 }
    val bounded = current.entries
      .sortedByDescending { it.key }
      .take(12)
      .associate { it.key to it.value }
    write(RecentListeningCache(bounded))
  }

  private fun read(): RecentListeningCache = runCatching {
    if (!file.isFile) RecentListeningCache()
    else json.decodeFromString<RecentListeningCache>(file.readText())
  }.getOrDefault(RecentListeningCache())

  private fun write(value: RecentListeningCache) {
    runCatching {
      file.parentFile?.mkdirs()
      val encoded = json.encodeToString(value)
      val temporary = File(file.parentFile, "${file.name}.tmp")
      temporary.writeText(encoded)
      if (!temporary.renameTo(file)) {
        file.writeText(encoded)
        temporary.delete()
      }
    }
  }
}
