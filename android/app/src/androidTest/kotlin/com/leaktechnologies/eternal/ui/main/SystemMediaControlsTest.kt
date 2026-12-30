package com.leaktechnologies.eternal.ui.main

import android.app.Notification
import android.net.Uri
import java.io.File
import java.util.UUID
import com.leaktechnologies.eternal.data.OfflineLibraryStore
import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import android.graphics.Bitmap
import android.graphics.drawable.BitmapDrawable
import java.io.ByteArrayOutputStream
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import android.app.NotificationManager
import android.content.ComponentName
import android.media.session.MediaController as PlatformController
import android.media.session.MediaSession as PlatformSession
import android.os.SystemClock
import android.os.Looper
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import org.junit.Rule
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.platform.app.InstrumentationRegistry
import com.leaktechnologies.eternal.playback.PlaybackService
import java.net.ServerSocket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertTrue
import org.junit.Test

class SystemMediaControlsTest {
  @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
  @Test fun notificationAndSystemTransportFollowEternalsCurrentTrack() {
    val instrumentation = InstrumentationRegistry.getInstrumentation()
    val context = instrumentation.targetContext
    require(context.packageName == "com.leaktechnologies.eternal")
    val server = ServerSocket(0)
    val workers = Executors.newCachedThreadPool()
    val pcm = ByteArray(44100 * 2 * 30)
    val wav = ByteBuffer.allocate(44 + pcm.size).order(ByteOrder.LITTLE_ENDIAN).apply {
      put("RIFF".toByteArray()); putInt(36 + pcm.size); put("WAVEfmt ".toByteArray())
      putInt(16); putShort(1); putShort(1); putInt(44100); putInt(88200)
      putShort(2); putShort(16); put("data".toByteArray()); putInt(pcm.size); put(pcm)
    }.array()
    fun picture(color: Int) = ByteArrayOutputStream().use { output ->
      Bitmap.createBitmap(4, 4, Bitmap.Config.ARGB_8888).apply {
        eraseColor(color); compress(Bitmap.CompressFormat.PNG, 100, output); recycle()
      }; output.toByteArray()
    }
    val red = picture(android.graphics.Color.RED)
    val blue = picture(android.graphics.Color.BLUE)
    workers.submit {
      while (!server.isClosed) {
        val socket = try { server.accept() } catch (_: Exception) { break }
        workers.submit { socket.use {
          val reader = it.getInputStream().bufferedReader(); val request = reader.readLine().orEmpty()
          while (!reader.readLine().isNullOrEmpty()) { }
          val artwork = request.contains("/api/v1/art/")
          val body = if (!artwork) wav else if (request.contains("system-fixture-0")) red else blue
          val mime = if (artwork) "image/png" else "audio/wav"
          runCatching { it.getOutputStream().apply {
            write("HTTP/1.1 200 OK\r\nContent-Type: $mime\r\nContent-Length: ${body.size}\r\nConnection: close\r\n\r\n".toByteArray())
            write(body); flush()
          } }
        } }
      }
    }
    val future = MediaController.Builder(context, SessionToken(context, ComponentName(context, PlaybackService::class.java)))
      .setApplicationLooper(Looper.getMainLooper()).buildAsync()
    val controller = future.get(10, TimeUnit.SECONDS)
    fun main(action: () -> Unit) = instrumentation.runOnMainSync(action)
    fun await(message: String, condition: () -> Boolean) {
      val deadline = SystemClock.elapsedRealtime() + 10000
      var passed = false
      while (SystemClock.elapsedRealtime() < deadline) {
        main { passed = condition() }; if (passed) return; SystemClock.sleep(50)
      }
      assertTrue(message, passed)
    }
    // NotificationManager.getActiveNotifications is calling-app scoped by Android.
    // https://developer.android.com/reference/android/app/NotificationManager#getActiveNotifications()
    // No NotificationListenerService, shell notification dump, or cross-app access.
    val notifications = context.getSystemService(NotificationManager::class.java)
    fun ownNotifications() = notifications.activeNotifications.filter { it.packageName == context.packageName }
    fun hasTitle(title: String) = ownNotifications().any {
      it.notification.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString() == title
    }
    fun hasCover(title: String, color: Int) = ownNotifications().any {
      val bitmap = (it.notification.getLargeIcon()?.loadDrawable(context) as? BitmapDrawable)?.bitmap
      it.notification.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString() == title &&
        bitmap?.getPixel(bitmap.width / 2, bitmap.height / 2) == color
    }
    val localRoot = File(context.cacheDir, "local-playback-${UUID.randomUUID()}").apply { mkdirs() }
    try {
      main {
        controller.setMediaItems(listOf("First fixture", "Second fixture").mapIndexed { i, title ->
          mediaItem(SyncClient(), "http://127.0.0.1:${server.localPort}",
            CatalogTrack("system-fixture-$i", title, "Eternal fixture"), StreamQuality.Original)
        })
        controller.prepare(); controller.play()
      }
      await("Real session plays silent WAV fixture") { controller.isPlaying }
      await("Eternal publishes current title and cover") { hasCover("First fixture", android.graphics.Color.RED) }
      val notification = ownNotifications().first {
        it.notification.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString() == "First fixture"
      }.notification
      @Suppress("DEPRECATION")
      val token = notification.extras.getParcelable<PlatformSession.Token>(Notification.EXTRA_MEDIA_SESSION)
      val platform = PlatformController(context, requireNotNull(token))
      platform.transportControls.skipToNext()
      await("System Next changes Eternal's track") { controller.currentMediaItem?.mediaId == "system-fixture-1" }
      await("Notification updates title and cover") { hasCover("Second fixture", android.graphics.Color.BLUE) }
      platform.transportControls.pause()
      await("System Pause pauses Eternal") { !controller.playWhenReady }
      platform.transportControls.play()
      await("System Play resumes Eternal") { controller.isPlaying }
      platform.transportControls.skipToPrevious()
      await("System Previous changes Eternal's track") { controller.currentMediaItem?.mediaId == "system-fixture-0" }
      main {
        // Keep a middle item to exercise removal of both history and upcoming entries.
        controller.addMediaItem(controller.getMediaItemAt(0))
        controller.seekTo(1, 5000)
      }
      await("Middle item is playing before clear") { controller.currentMediaItemIndex == 1 && controller.isPlaying }
      var positionBefore = 0L
      main { positionBefore = controller.currentPosition; clearUpNext(controller) }
      await("Clear retains only the playing item") {
        controller.mediaItemCount == 1 && controller.currentMediaItem?.mediaId == "system-fixture-1" && controller.isPlaying
      }
      main {
        // MediaController corrects its extrapolated clock on remote timeline updates.
        // Observed correction is 3 ms; allow 50 ms, still rejecting a seek/restart
        // of the fixture that was already five seconds into the current item.
        assertTrue("Clear must not rewind playback: before=$positionBefore, after=${controller.currentPosition}", controller.currentPosition + 50 >= positionBefore)
        assertTrue("Clear must remove previous and upcoming entries", !controller.hasNextMediaItem() && !controller.hasPreviousMediaItem())
        controller.pause(); clearUpNext(controller)
        assertTrue("Clear must not start paused audio", !controller.playWhenReady)
        controller.clearMediaItems(); clearUpNext(controller)
        assertTrue("Clear handles an empty queue", controller.mediaItemCount == 0)
      }
      // Stop the fixture server: local playback must succeed without any host.
      server.close()
      val source = File(localRoot, "Offline fixture.wav").apply { writeBytes(wav) }
      val offline = OfflineLibraryStore(context, File(localRoot, "library"))
      offline.importFiles(listOf(Uri.fromFile(source)))
      val localTrack = offline.tracks().single()
      val disconnected = ClientUiState.Connected("http://127.0.0.1:1", "", Catalog("fixture", 1, "1", 0, "Fixture", listOf(localTrack)), HostConnection.Offline)
      compose.setContent { EternalTheme {
        LibraryScreen(
          state = disconnected,
          mode = RootMode.Songs,
          controller = controller,
          displayName = "",
          modifier = Modifier.fillMaxSize(),
        )
      } }
      compose.onNodeWithText("Offline fixture").performClick()
      await("In-app song selection plays local audio while disconnected") {
        controller.isPlaying && controller.currentMediaItem?.mediaId == localTrack.id
      }
      compose.onNodeWithText("Playing from On this device").assertExists()
      await("Offline notification must not retain the previous remote cover") {
        hasTitle("Offline fixture") && !hasCover("Offline fixture", android.graphics.Color.BLUE)
      }
      assertTrue("Offline import retains the original", source.isFile)

    } finally {
      main { controller.stop(); controller.clearMediaItems(); controller.release() }
      server.close(); workers.shutdownNow()
      require(localRoot.canonicalFile.parentFile == context.cacheDir.canonicalFile)
      localRoot.deleteRecursively()
    }
  }
}
