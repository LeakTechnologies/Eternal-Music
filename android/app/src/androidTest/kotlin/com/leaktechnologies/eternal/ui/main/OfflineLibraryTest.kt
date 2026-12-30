package com.leaktechnologies.eternal.ui.main

import android.app.Application
import android.content.Context
import android.net.Uri
import android.os.SystemClock
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.test.platform.app.InstrumentationRegistry
import com.leaktechnologies.eternal.data.*
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID
import kotlinx.serialization.json.Json
import org.junit.After
import org.junit.Before
import org.junit.Test
import org.junit.Assert.*

class OfflineLibraryTest {
  private val instrumentation = InstrumentationRegistry.getInstrumentation()
  private val context get() = instrumentation.targetContext
  private lateinit var root: File
  @Before fun fixture() { root = File(context.cacheDir, "offline-fixture-${UUID.randomUUID()}").apply { mkdirs() } }
  @After fun cleanup() {
    require(root.canonicalFile.parentFile == context.cacheDir.canonicalFile)
    root.deleteRecursively()
  }
  private fun source(): File {
    val pcm = ByteArray(8000 * 2)
    val bytes = ByteBuffer.allocate(44 + pcm.size).order(ByteOrder.LITTLE_ENDIAN).apply {
      put("RIFF".toByteArray()); putInt(36 + pcm.size); put("WAVEfmt ".toByteArray())
      putInt(16); putShort(1); putShort(1); putInt(8000); putInt(16000)
      putShort(2); putShort(16); put("data".toByteArray()); putInt(pcm.size); put(pcm)
    }.array()
    return File(root, "Offline fixture.wav").apply { writeBytes(bytes) }
  }
  @Test fun originalBytesPersistAcrossStoreRecreationWithoutChangingSource() {
    val original = source(); val bytes = original.readBytes()
    val directory = File(root, "library")
    val library = OfflineLibraryStore(context, directory)
    assertEquals(1, library.importFiles(listOf(Uri.fromFile(original))).added)
    val track = OfflineLibraryStore(context, directory).tracks().single()
    assertEquals("WAV", track.format)
    assertEquals("Offline fixture", track.title)
    assertEquals(1000L, track.durationMs)
    assertArrayEquals(bytes, File(Uri.parse(track.localUri).path!!).readBytes())
    assertArrayEquals(bytes, original.readBytes())
    assertEquals(1, library.importFiles(listOf(Uri.fromFile(original))).skipped)
    assertEquals(1, library.tracks().size)
    val item = mediaItem(SyncClient(), "http://127.0.0.1:1", track, StreamQuality.Mobile)
    assertEquals("file", item.localConfiguration!!.uri.scheme)
  }
  @Test fun highResolutionFlacRemainsByteExactWithItsActualSourceProperties() {
    // Generated 100 ms stereo silence, FLAC 24-bit/96 kHz; no owner audio.
    val bytes = android.util.Base64.decode("ZkxhQwAAACIgACAAAAAQAAASF3ADcAAAJYAlCqL8ueR/AQTb3PzgqIb8hAAALg0AAABMYXZmNjIuMTMuMTAxAQAAABUAAABlbmNvZGVyPUxhdmY2Mi4xMy4xMDH/+NscAOIAAAAAAAAAAAxp//h7HAEFf8oAAAAAAAAAAErm", android.util.Base64.DEFAULT)
    val source = File(root, "Hi-res fixture.flac").apply { writeBytes(bytes) }
    val store = OfflineLibraryStore(context, File(root, "flac-library"))
    assertEquals(1, store.importFiles(listOf(Uri.fromFile(source))).added)
    val track = store.tracks().single()
    assertEquals("FLAC", track.format); assertEquals(24, track.bitDepth)
    assertEquals(96000, track.sampleRateHz); assertEquals(2, track.channels)
    assertArrayEquals(bytes, source.readBytes())
    assertArrayEquals(bytes, File(Uri.parse(track.localUri).path!!).readBytes())
  }
  @Test fun aBrokenIndexIsNotOverwrittenByANewImport() {
    val original = source(); val directory = File(root, "library")
    val library = OfflineLibraryStore(context, directory)
    library.importFiles(listOf(Uri.fromFile(original)))
    val audio = File(Uri.parse(library.tracks().single().localUri).path!!)
    val index = File(directory, "index.json"); index.writeText("broken index", Charsets.UTF_8)
    val failure = runCatching { library.importFiles(listOf(Uri.fromFile(original))) }
    assertTrue(failure.isFailure)
    assertEquals("broken index", index.readText(Charsets.UTF_8))
    assertTrue(audio.isFile); assertTrue(original.isFile)
  }
  @Test fun cachedCatalogIsHostScopedAndCannotInjectPhoneFilePaths() {
    val file = File(root, "catalog.json")
    val cache = CatalogCache(file)
    val remote = CatalogTrack("remote", "Remote song")
    val local = CatalogTrack("local:fixture", "Local song", localUri = "file:///private/fixture")
    cache.save("fixture-host", Catalog("fixture", 1, "1", 4, "Fixture", listOf(remote, local)))
    assertEquals(listOf("remote"), CatalogCache(file).load("fixture-host")!!.tracks.map { it.id })
    assertNull(cache.load("another-host"))
    assertFalse(file.readText(Charsets.UTF_8).contains("file:///"))
    val injected = Json { ignoreUnknownKeys = true }.decodeFromString<CatalogTrack>(
      """{"id":"remote","title":"Remote","localUri":"file:///private/fixture","localArtworkUri":"file:///private/art"}""")
    assertNull(injected.localUri); assertNull(injected.localArtworkUri)
  }
  @Test fun disconnectedColdStartRestoresLocalMusicAndCachedBrowsing() {
    val namespace = "offline-test-${UUID.randomUUID()}"
    val application = object : Application() {
      init { attachBaseContext(context) }
      override fun getNoBackupFilesDir() = root
      override fun getSharedPreferences(name: String, mode: Int) = context.getSharedPreferences("$namespace.$name", mode)
    }
    val host = "http://127.0.0.1:1"
    val connection = ConnectionStore(application); connection.save(host, "fixture")
    OfflineLibraryStore(application).importFiles(listOf(Uri.fromFile(source())))
    CatalogCache(File(root, "last-catalog.json")).save(host,
      Catalog("fixture", 1, "1", 4, "Fixture", listOf(CatalogTrack("remote", "Remote song"))))
    val owner = object : ViewModelStoreOwner { override val viewModelStore = ViewModelStore() }
    lateinit var model: MainScreenViewModel
    try {
      instrumentation.runOnMainSync {
        val factory = object : ViewModelProvider.Factory {
          @Suppress("UNCHECKED_CAST") override fun <T : ViewModel> create(modelClass: Class<T>): T = MainScreenViewModel(application) as T
        }
        model = ViewModelProvider(owner, factory)[MainScreenViewModel::class.java]
      }
      val deadline = SystemClock.elapsedRealtime() + 10000
      while (SystemClock.elapsedRealtime() < deadline) {
        val state = model.state.value as? ClientUiState.Connected
        if (state?.connection == HostConnection.Offline && state.catalog.tracks.any { it.localUri != null }) break
        SystemClock.sleep(30)
      }
      val state = model.state.value as? ClientUiState.Connected
      assertNotNull("Network failure must leave a browsable library, not a blocking entry screen", state)
      assertEquals(HostConnection.Offline, state!!.connection)
      assertTrue(state.catalog.tracks.any { it.id == "remote" })
      assertTrue(state.catalog.tracks.any { it.localUri != null })
      instrumentation.runOnMainSync { model.forget() }
      assertNull(connection.load())
      val localOnly = model.state.value as ClientUiState.Connected
      assertTrue(localOnly.catalog.tracks.isNotEmpty())
      assertTrue(localOnly.catalog.tracks.all { it.localUri != null })
      assertFalse(File(root, "last-catalog.json").exists())
    } finally {
      instrumentation.runOnMainSync { owner.viewModelStore.clear() }
      application.getSharedPreferences(ConnectionStore.PREFS, Context.MODE_PRIVATE).edit().clear().commit()
    }
  }
}
