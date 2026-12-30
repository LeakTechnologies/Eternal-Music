package com.leaktechnologies.eternal.ui.main

import android.graphics.Bitmap
import androidx.compose.runtime.AbstractApplier
import androidx.compose.runtime.BroadcastFrameClock
import androidx.compose.runtime.Composition
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Recomposer
import androidx.compose.ui.platform.LocalContext
import androidx.test.platform.app.InstrumentationRegistry
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.asAndroidBitmap
import kotlinx.coroutines.*
import org.junit.Assert.assertEquals
import java.util.concurrent.atomic.AtomicReference
import com.leaktechnologies.eternal.data.SyncClient
import java.io.ByteArrayOutputStream
import java.net.ServerSocket
import java.util.concurrent.Executors
import org.junit.Test

class ArtworkTransitionTest {

  @Test fun songChangesReplaceLoadedArtClearMissingArtAndRestoreCachedArt() = runBlocking {
    val server = ServerSocket(0)
    val workers = Executors.newCachedThreadPool()
    val requested = java.util.concurrent.ConcurrentLinkedQueue<String>()
    val red = picture(android.graphics.Color.RED)
    val blue = picture(android.graphics.Color.BLUE)
    workers.submit {
      while (!server.isClosed) {
        val socket = try { server.accept() } catch (_: Exception) { break }
        workers.submit {
          socket.use {
            val reader = it.getInputStream().bufferedReader()
            val request = reader.readLine().orEmpty()
            requested.add(request)
            while (!reader.readLine().isNullOrEmpty()) { }
            val bytes = when {
              request.contains("/red?") -> red
              request.contains("/blue?") -> blue
              else -> null
            }
            val status = if (bytes == null) "404 Not Found" else "200 OK"
            val body = bytes ?: byteArrayOf()
            it.getOutputStream().apply {
              write("HTTP/1.1 $status\r\nContent-Type: image/png\r\nContent-Length: ${body.size}\r\nConnection: close\r\n\r\n".toByteArray())
              write(body); flush()
            }
          }
        }
      }
    }
    try {
      // Exercise real Compose state and Android image decoding without requiring
      // an unlocked Activity; visual/gesture acceptance remains separate.
      val frames = BroadcastFrameClock()
      withContext(Dispatchers.Main + frames) {
        val selected = mutableStateOf("red")
        val observed = AtomicReference("unset")
        val client = SyncClient()
        val recomposer = Recomposer(coroutineContext)
        val composition = Composition(ArtworkApplier(), recomposer)
        val running = launch { recomposer.runRecomposeAndApplyChanges() }
        val ticking = launch {
          while (isActive) { androidx.compose.runtime.snapshots.Snapshot.sendApplyNotifications(); frames.sendFrame(System.nanoTime()); delay(16) }
        }
        try {
          composition.setContent {
            CompositionLocalProvider(
              LocalContext provides InstrumentationRegistry.getInstrumentation().targetContext,
            ) {
              val art = rememberArtwork(client, "http://127.0.0.1:${server.localPort}", "fixture", selected.value, 64)
              val name = when (art?.asAndroidBitmap()?.getPixel(0, 0)) {
                android.graphics.Color.RED -> "red"
                android.graphics.Color.BLUE -> "blue"
                else -> "empty"
              }
              SideEffect { observed.set(name) }
            }
          }
          suspend fun expect(text: String) {
            withTimeoutOrNull(5_000) { while (observed.get() != text) delay(20) }
            assertEquals("Track ${selected.value}; requests=$requested", text, observed.get())
          }
          expect("red")
          selected.value = "blue"; expect("blue")
          selected.value = "missing"; expect("empty")
          selected.value = "red"; expect("red")
        } finally {
          composition.dispose(); recomposer.close()
          ticking.cancelAndJoin(); running.cancelAndJoin()
        }
      }
    } finally {
      server.close(); workers.shutdownNow()
    }
  }

  private fun picture(color: Int): ByteArray = ByteArrayOutputStream().use { output ->
    Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888).apply {
      eraseColor(color); compress(Bitmap.CompressFormat.PNG, 100, output); recycle()
    }
    output.toByteArray()
  }
}

private class ArtworkApplier : AbstractApplier<Unit>(Unit) {
  override fun insertTopDown(index: Int, instance: Unit) { }
  override fun insertBottomUp(index: Int, instance: Unit) { }
  override fun remove(index: Int, count: Int) { }
  override fun move(from: Int, to: Int, count: Int) { }
  override fun onClear() { }
}
