package com.leaktechnologies.eternal.ui.main

import androidx.activity.ComponentActivity
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import androidx.test.espresso.Espresso
import com.leaktechnologies.eternal.data.Catalog
import org.junit.Assert.*
import org.junit.Before
import org.junit.After
import org.junit.Rule
import org.junit.Test

class LibraryBrowseTest {
  @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
  private var savedLayouts = emptyMap<String, String>()
  @Before fun isolateLayoutPreferences() {
    val prefs = compose.activity.getSharedPreferences("eternal.library.layouts", android.content.Context.MODE_PRIVATE)
    savedLayouts = prefs.all.mapNotNull { (key, value) -> (value as? String)?.let { key to it } }.toMap()
    prefs.edit().clear().putString("albums", "grid").putString("artists", "list").commit()
  }
  @After fun restoreLayoutPreferences() {
    val edit = compose.activity.getSharedPreferences("eternal.library.layouts", android.content.Context.MODE_PRIVATE).edit().clear()
    savedLayouts.forEach { (key, value) -> edit.putString(key, value) }
    edit.commit()
  }
  private val tracks = listOf(
    CatalogTrack("two", "Second song", "Alpha", "Echo", trackNumber = 2, durationMs = 120000),
    CatalogTrack("one", "First song", "Alpha", "Echo", trackNumber = 1, durationMs = 60000),
    CatalogTrack("other", "Other song", "Beta", "Another album"),
  )
  @Test fun albumSearchFiltersByArtistAndOpensTheOrderedCollection() {
    var opened = emptyList<CatalogTrack>()
    compose.setContent { EternalTheme { AlbumLibrary(tracks, SyncClient(), "http://127.0.0.1:1", "", { opened = it }, Modifier.fillMaxSize()) } }
    compose.onNode(hasSetTextAction()).performTextInput("Alpha")
    compose.onNodeWithText("Another album").assertDoesNotExist()
    compose.onNodeWithText("Echo").performClick()
    compose.runOnIdle { assertEquals(listOf("one", "two"), opened.map { it.id }) }
    compose.onNode(hasSetTextAction()).performTextReplacement("no match")
    compose.onNodeWithText("No matching albums.").assertIsDisplayed()
    compose.onNodeWithContentDescription("Clear search").performClick()
    compose.onNodeWithText("Another album").assertIsDisplayed()
  }
  @Test fun artistSearchOpensTheCorrectArtist() {
    var opened = ""
    compose.setContent { EternalTheme { ArtistLibrary(tracks, SyncClient(), "http://127.0.0.1:1", "", { opened = it }, Modifier.fillMaxSize()) } }
    compose.onNode(hasSetTextAction()).performTextInput("beTA")
    compose.onNodeWithText("Alpha").assertDoesNotExist()
    compose.onNodeWithText("Beta").performClick()
    compose.runOnIdle { assertEquals("beta", opened) }
  }
  @Test fun albumSongSelectionAndShuffleUseTheFullAlbumInDiscOrder() {
    var selected = ""
    var queue = emptyList<CatalogTrack>()
    val album = tracks.filter { it.artist == "Alpha" } + CatalogTrack("disc2", "Disc two opener", "Alpha", "Echo", discNumber = 2, trackNumber = 1)
    compose.setContent { EternalTheme { AlbumDetail(album, SyncClient(), "http://127.0.0.1:1", "", null, {},
      { queue = it }, { track, items -> selected = track.id; queue = items }, Modifier.fillMaxSize()) } }
    compose.onNodeWithText("Disc 1").assertExists()
    compose.onNodeWithText("Disc 2").assertExists()
    compose.onNodeWithText("Second song").performScrollTo().performClick()
    compose.runOnIdle { assertEquals("two", selected); assertEquals(listOf("one", "two", "disc2"), queue.map { it.id }) }
    compose.onNodeWithContentDescription("Shuffle album").performScrollTo().performClick()
    compose.runOnIdle { assertEquals(listOf("one", "two", "disc2"), queue.map { it.id }) }
  }
  @Test fun artistAlbumAndSongsTabsKeepOwnedTracksAndPlaybackContext() {
    var selected = ""
    var opened = emptyList<CatalogTrack>()
    val artist = tracks.filter { it.artist == "Alpha" }
    compose.setContent { EternalTheme {
      ArtistDetail(
        artist = "Alpha",
        tracks = artist,
        client = SyncClient(),
        host = "http://127.0.0.1:1",
        token = "",
        currentId = null,
        onBack = {},
        onOpenAlbum = { opened = it },
        onShuffle = {},
        onPlay = { track, _ -> selected = track.id },
        modifier = Modifier.fillMaxSize(),
      )
    } }
    compose.onNodeWithText("Echo").performScrollTo().performClick()
    compose.runOnIdle { assertEquals(2, opened.size) }
    compose.onNodeWithText("Songs").performScrollTo().performClick()
    compose.onNodeWithText("Second song").performScrollTo().performClick()
    compose.runOnIdle { assertEquals("two", selected) }
  }
  @Test fun systemBackUnwindsArtistAlbumAndArtistLinkWithoutLeavingLibrary() {
    val state = ClientUiState.Connected("http://127.0.0.1:1", "", Catalog("fixture", 1, "1", 1L, "Fixture", tracks))
    compose.setContent { EternalTheme {
      LibraryScreen(
        state = state,
        mode = RootMode.Artists,
        controller = null,
        displayName = "Fixture",
        modifier = Modifier.fillMaxSize(),
      )
    } }
    compose.onNode(hasSetTextAction()).performTextInput("Alpha")
    compose.onNode(hasText("Alpha") and !hasSetTextAction()).performClick()
    compose.onNodeWithText("Echo").performScrollTo().performClick()
    compose.onNodeWithContentDescription("View artist Alpha").performScrollTo().performClick()
    Espresso.pressBack()
    compose.onNodeWithText("Echo").assertExists()
    Espresso.pressBack()
    compose.onNodeWithText("Songs").assertExists()
    Espresso.pressBack()
    compose.onNode(hasSetTextAction()).assertIsDisplayed().assertTextContains("Alpha")
  }

  @Test fun albumLayoutSwitchKeepsSearchSortAndSelection() {
    var opened = emptyList<CatalogTrack>()
    compose.setContent { EternalTheme { AlbumLibrary(tracks, SyncClient(), "http://127.0.0.1:1", "", { opened = it }, Modifier.fillMaxSize()) } }
    compose.onNode(hasSetTextAction()).performTextInput("Alpha")
    compose.onNodeWithText("Sort: Album").performClick()
    compose.onNodeWithContentDescription("Show albums as list").performClick()
    compose.onNodeWithContentDescription("Show albums as grid").assertIsDisplayed()
    compose.onNode(hasSetTextAction()).assertTextContains("Alpha")
    compose.onNodeWithText("Sort: Artist").assertIsDisplayed()
    compose.onNodeWithText("Another album").assertDoesNotExist()
    compose.onNodeWithText("Echo").performClick()
    compose.runOnIdle { assertEquals(listOf("one", "two"), opened.map { it.id }) }
  }
  @Test fun artistGridChoiceSurvivesANewPageAndDoesNotChangeAlbumChoice() {
    val visible = androidx.compose.runtime.mutableStateOf(true)
    compose.setContent { EternalTheme { if (visible.value) ArtistLibrary(tracks, SyncClient(), "http://127.0.0.1:1", "", {}, Modifier.fillMaxSize()) } }
    compose.onNodeWithContentDescription("Show artists as grid").performClick()
    compose.onNodeWithContentDescription("Show artists as list").assertIsDisplayed()
    compose.runOnIdle { visible.value = false }
    compose.waitForIdle()
    compose.runOnIdle { visible.value = true }
    compose.onNodeWithContentDescription("Show artists as list").assertIsDisplayed()
    compose.runOnIdle {
      val prefs = compose.activity.getSharedPreferences("eternal.library.layouts", android.content.Context.MODE_PRIVATE)
      assertEquals("grid", prefs.getString("artists", null))
      assertEquals("grid", prefs.getString("albums", null))
    }
  }

}
