package com.leaktechnologies.eternal.ui.main

import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.io.FileOutputStream
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ArtistImageStoreTest {
  @Test fun chosenImagePersistsAndCanBeCleared() {
    val context = InstrumentationRegistry.getInstrumentation().targetContext
    val artist = "Artist image fixture ${System.nanoTime()}"
    val source = File(context.cacheDir, "artist-image-fixture.png")
    try {
      val bitmap = Bitmap.createBitmap(12, 12, Bitmap.Config.ARGB_8888)
      bitmap.eraseColor(Color.MAGENTA)
      FileOutputStream(source).use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
      bitmap.recycle()

      assertTrue(runBlocking { ArtistImageStore.save(context, artist, Uri.fromFile(source)) })
      assertTrue(ArtistImageStore.has(context, artist))
      assertNotNull(ArtistImageStore.load(context, artist, 512))
    } finally {
      ArtistImageStore.clear(context, artist)
      source.delete()
    }
    assertFalse(ArtistImageStore.has(context, artist))
  }
}
