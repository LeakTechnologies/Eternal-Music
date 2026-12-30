package com.leaktechnologies.eternal.data

import android.content.Context
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/**
 * Small phone-side copy of the host's artist profile answers, so an artist page
 * does not go blank when the paired desktop is asleep. The host remains the
 * authority and the only holder of the external provider key.
 */
class ArtistProfileStore(context: Context) {
  private val prefs = context.getSharedPreferences("artist-profiles", Context.MODE_PRIVATE)
  private val json = Json { ignoreUnknownKeys = true }

  private fun key(host: String, artist: String): String =
    "${host.trim().lowercase()}|${artist.trim().lowercase()}"

  fun load(host: String, artist: String): ArtistProfileReply? {
    val text = prefs.getString(key(host, artist), null) ?: return null
    return runCatching { json.decodeFromString<ArtistProfileReply>(text) }.getOrNull()
  }

  fun save(host: String, artist: String, reply: ArtistProfileReply) {
    runCatching {
      prefs.edit().putString(key(host, artist), json.encodeToString(reply)).apply()
    }
  }
}
