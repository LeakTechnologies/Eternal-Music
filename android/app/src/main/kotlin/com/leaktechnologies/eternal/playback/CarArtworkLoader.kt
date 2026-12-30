package com.leaktechnologies.eternal.playback

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import androidx.car.app.model.CarIcon
import androidx.core.graphics.drawable.IconCompat
import com.leaktechnologies.eternal.data.CatalogTrack
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

/**
 * Loads small car-sized artwork from the same authenticated source as playback.
 *
 * Car App Library templates carry bitmaps, not the desktop bearer token. Keep
 * the number of images bounded and let the host's own template cache do the
 * long-term work.
 */
internal class CarArtworkLoader(private val library: CarMediaLibrary) {
  private val executor = Executors.newFixedThreadPool(3)
  private val main = Handler(Looper.getMainLooper())
  private val cached = object : LruCache<String, Bitmap>(48) {}
  private val pending = ConcurrentHashMap.newKeySet<String>()
  private val missing = ConcurrentHashMap.newKeySet<String>()

  fun icon(track: CatalogTrack, width: Int = 192, onReady: () -> Unit): CarIcon? {
    val key = "${track.id}|$width"
    cached.get(key)?.let { return iconOf(it) }
    if (key in missing) return null
    if (pending.add(key)) {
      executor.execute {
        val bitmap = library.artworkBytes(track, width)?.let { bytes ->
          runCatching { BitmapFactory.decodeByteArray(bytes, 0, bytes.size) }.getOrNull()
        }
        main.post {
          pending.remove(key)
          if (bitmap == null) {
            missing.add(key)
          } else {
            cached.put(key, bitmap)
          }
          onReady()
        }
      }
    }
    return null
  }

  fun close() {
    executor.shutdownNow()
    cached.evictAll()
    pending.clear()
    missing.clear()
  }

  private fun iconOf(bitmap: Bitmap): CarIcon =
    CarIcon.Builder(IconCompat.createWithBitmap(bitmap)).build()
}
