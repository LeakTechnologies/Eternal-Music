package com.leaktechnologies.eternal.playback

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.os.Binder
import android.os.ParcelFileDescriptor
import android.os.Process
import java.io.File
import java.io.FileNotFoundException

/**
 * Read-only artwork for the legacy Android Auto browse tree.
 *
 * The car's media browser fetches artwork itself, outside this process, so a
 * plain host URL or an app-private file is unreachable to it. A content URI is
 * the one form the car can resolve, and it must not carry the desktop bearer
 * token. This provider therefore exposes only a track identity and a bounded
 * width; it fetches through the authenticated client on the caller's behalf and
 * returns bytes.
 *
 * Access is limited to the known car hosts and our own uid. The URI is not a
 * capability: an unrelated package cannot read even a guessed track id. Width,
 * response size and the caller allowlist are all bounded here.
 */
class CarArtworkProvider : ContentProvider() {
  private lateinit var appContext: Context
  private val library by lazy { CarMediaLibrary(appContext) }

  override fun onCreate(): Boolean {
    appContext = context?.applicationContext ?: return false
    return true
  }

  override fun getType(uri: Uri): String = "image/*"

  override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
    if (mode != "r") throw FileNotFoundException("Car artwork is read-only")
    requireAllowedCaller()
    val request = CarArtworkRequest.parse(uri) ?: throw FileNotFoundException()
    val bytes =
      library.artworkBytesById(request.trackId, request.width)
        ?: throw FileNotFoundException()
    // The host is authenticated but not trusted to return an unbounded body.
    if (bytes.size > MAX_BYTES) throw FileNotFoundException()
    // The provider owns the file. Opening the descriptor before unlinking it
    // means the caller can read it without a lingering cache entry, and Linux
    // keeps the inode alive until the descriptor closes.
    val file = File.createTempFile("eternal-car-art-", ".img", appContext.cacheDir)
    file.writeBytes(bytes)
    val descriptor = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    file.delete()
    return descriptor
  }

  override fun query(
    uri: Uri,
    projection: Array<out String>?,
    selection: String?,
    selectionArgs: Array<out String>?,
    sortOrder: String?,
  ): Cursor? = null

  override fun insert(uri: Uri, values: ContentValues?): Uri? =
    throw UnsupportedOperationException("Car artwork is read-only")

  override fun update(
    uri: Uri,
    values: ContentValues?,
    selection: String?,
    selectionArgs: Array<out String>?,
  ): Int = throw UnsupportedOperationException("Car artwork is read-only")

  override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int =
    throw UnsupportedOperationException("Car artwork is read-only")

  private companion object {
    /** A 320 px cover is tens of kilobytes; this only rejects a bad host. */
    const val MAX_BYTES = 4 * 1024 * 1024
  }

  private fun requireAllowedCaller() {
    val uid = Binder.getCallingUid()
    if (uid == Process.myUid()) return
    val packages =
      appContext.packageManager.getPackagesForUid(uid)?.toSet().orEmpty()
    if (!CarArtworkAccess.allows(packages)) {
      throw SecurityException("Car artwork is not available to this caller")
    }
  }
}

/** The pure half of the provider contract, kept testable without Android. */
internal object CarArtworkAccess {
  private val allowedPackages =
    setOf(
      // Android Auto's phone-projected host and its media browser service.
      "com.google.android.projection.gearhead",
      "com.google.android.gms",
      // Automotive OS template host and media app.
      "com.google.android.apps.automotive.templates.host",
      "com.android.car.media",
      "com.android.car",
      // The phone's own media controls and system UI.
      "com.android.systemui",
    )

  fun allows(packages: Set<String>): Boolean = packages.any { it in allowedPackages }
}

/** `content://<applicationId>.carartwork/<trackId>?w=<width>`. */
internal data class CarArtworkRequest(val trackId: String, val width: Int) {
  companion object {
    const val AUTHORITY_SUFFIX = ".carartwork"
    const val MIN_WIDTH = 64
    const val MAX_WIDTH = 512

    fun authority(context: Context): String = context.packageName + AUTHORITY_SUFFIX

    fun uri(context: Context, trackId: String, width: Int): Uri =
      Uri.Builder()
        .scheme("content")
        .authority(authority(context))
        .appendPath(trackId)
        .appendQueryParameter("w", width.coerceIn(MIN_WIDTH, MAX_WIDTH).toString())
        .build()

    fun clampWidth(value: Int?): Int =
      (value ?: 320).coerceIn(MIN_WIDTH, MAX_WIDTH)

    fun parse(uri: Uri): CarArtworkRequest? {
      val trackId = uri.lastPathSegment?.takeIf { it.isNotBlank() } ?: return null
      val width = clampWidth(uri.getQueryParameter("w")?.toIntOrNull())
      return CarArtworkRequest(trackId, width)
    }
  }
}
