package com.leaktechnologies.eternal.data

import android.content.Context
import android.util.AtomicFile
import java.io.File
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json

/**
 * Playlists set to stay downloaded on this phone, per paired host. Kept in
 * backed-up app storage so a reinstall can restore the subscription list.
 */
class DownloadSubscriptions(context: Context) {
  private val file = File(File(context.filesDir, "offline-downloads"), "subscriptions.json")
  private val json = Json { ignoreUnknownKeys = true }
  private val serializer =
    MapSerializer(String.serializer(), ListSerializer(String.serializer()))

  @Synchronized fun load(host: String): Set<String> {
    val all = runCatching {
      if (!file.exists()) return emptySet()
      json.decodeFromString(serializer, file.readText(Charsets.UTF_8))
    }.getOrDefault(emptyMap())
    return all[host].orEmpty().toSet()
  }

  @Synchronized fun save(host: String, ids: Set<String>) {
    val all = runCatching {
      if (file.exists()) json.decodeFromString(serializer, file.readText(Charsets.UTF_8))
      else emptyMap()
    }.getOrDefault(emptyMap()).toMutableMap()
    all[host] = ids.sorted()
    file.parentFile?.mkdirs()
    val atomic = AtomicFile(file)
    val output = atomic.startWrite()
    try {
      output.write(json.encodeToString(serializer, all).toByteArray(Charsets.UTF_8))
      atomic.finishWrite(output)
    } catch (error: Exception) {
      atomic.failWrite(output)
      throw error
    }
  }
}
