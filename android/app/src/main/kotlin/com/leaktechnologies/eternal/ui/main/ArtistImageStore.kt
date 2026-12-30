package com.leaktechnologies.eternal.ui.main

import android.content.Context
import android.net.Uri
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.ImageBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.security.MessageDigest
import java.util.Locale

/**
 * A user-chosen artist portrait. Album art is a useful fallback when no
 * provider portrait exists, but it is not the artist's identity; this store
 * lets the owner supply the real band image and have every portrait surface
 * and the artist-page lava use it before the provider or album fallback.
 */
internal object ArtistImageStore {
  private const val MaxBytes = 24 * 1024 * 1024
  private const val PendingPrefs = "eternal-artist-image-pending"
  private const val SyncedPrefs = "eternal-artist-image-synced"
  val revision = mutableStateOf(0L)

  private fun directory(context: Context): File =
    File(context.noBackupFilesDir, "eternal-artist-images").apply { mkdirs() }

  private fun pendingKey(artist: String): String = artist.trim().lowercase(Locale.ROOT)

  fun isPendingUpload(context: Context, artist: String): Boolean =
    context.getSharedPreferences(PendingPrefs, Context.MODE_PRIVATE)
      .getStringSet("artists", emptySet())
      .orEmpty()
      .contains(pendingKey(artist))

  fun clearPendingUpload(context: Context, artist: String) {
    val prefs = context.getSharedPreferences(PendingPrefs, Context.MODE_PRIVATE)
    val names = prefs.getStringSet("artists", emptySet()).orEmpty().toMutableSet()
    if (names.remove(pendingKey(artist))) {
      prefs.edit().putStringSet("artists", names).apply()
    }
  }

  private fun digestHex(bytes: ByteArray): String =
    MessageDigest.getInstance("SHA-256").digest(bytes)
      .joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }

  private fun syncedHash(context: Context, artist: String): String? =
    context.getSharedPreferences(SyncedPrefs, Context.MODE_PRIVATE)
      .getString(pendingKey(artist), null)

  /** A local override not yet accepted by the desktop, including legacy local-only images. */
  fun needsUpload(context: Context, artist: String): Boolean {
    val source = file(context, artist)
    if (!source.isFile) return false
    if (isPendingUpload(context, artist)) return true
    val bytes = runCatching { source.readBytes() }.getOrNull() ?: return false
    return syncedHash(context, artist) != digestHex(bytes)
  }

  fun markUploaded(context: Context, artist: String) {
    val source = file(context, artist)
    if (!source.isFile) return
    val bytes = runCatching { source.readBytes() }.getOrNull() ?: return
    context.getSharedPreferences(SyncedPrefs, Context.MODE_PRIVATE)
      .edit()
      .putString(pendingKey(artist), digestHex(bytes))
      .apply()
    clearPendingUpload(context, artist)
  }

  private fun markPendingUpload(context: Context, artist: String) {
    val prefs = context.getSharedPreferences(PendingPrefs, Context.MODE_PRIVATE)
    val names = prefs.getStringSet("artists", emptySet()).orEmpty().toMutableSet()
    if (names.add(pendingKey(artist))) {
      prefs.edit().putStringSet("artists", names).apply()
    }
  }

  private fun file(context: Context, artist: String): File {
    val digest = MessageDigest.getInstance("SHA-256")
      .digest(artist.trim().lowercase(Locale.ROOT).toByteArray(Charsets.UTF_8))
    val name = digest.joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }
    return File(directory(context), "$name.img")
  }

  fun has(context: Context, artist: String): Boolean = file(context, artist).isFile

  fun clear(context: Context, artist: String) {
    file(context, artist).delete()
    clearPendingUpload(context, artist)
    context.getSharedPreferences(SyncedPrefs, Context.MODE_PRIVATE)
      .edit().remove(pendingKey(artist)).apply()
    revision.value++
  }

  /** The validated source bytes, for a host upload or a share sheet. */
  fun bytes(context: Context, artist: String): ByteArray? =
    file(context, artist).takeIf { it.isFile }?.readBytes()

  suspend fun save(context: Context, artist: String, uri: Uri): Boolean =
    withContext(Dispatchers.IO) {
      runCatching {
        val bytes = context.contentResolver.openInputStream(uri)?.use { stream ->
          val buffer = ByteArray(64 * 1024)
          val output = java.io.ByteArrayOutputStream()
          var total = 0
          while (true) {
            val read = stream.read(buffer)
            if (read < 0) break
            total += read
            if (total > MaxBytes) error("Artist image is too large.")
            output.write(buffer, 0, read)
          }
          output.toByteArray()
        } ?: return@runCatching false

        // Validate before replacing the existing override.
        if (decodeArtwork(bytes, 512) == null) return@runCatching false
        file(context, artist).writeBytes(bytes)
        markPendingUpload(context, artist)
        withContext(Dispatchers.Main) { revision.value++ }
        true
      }.getOrDefault(false)
    }

  fun load(context: Context, artist: String, maxPx: Int): ImageBitmap? {
    val source = file(context, artist)
    if (!source.isFile) return null
    return runCatching { decodeArtwork(source.readBytes(), maxPx) }.getOrNull()
  }
}
