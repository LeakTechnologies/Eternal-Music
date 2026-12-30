package com.leaktechnologies.eternal.ui.main

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class SongBrowseTest {
  @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
  private val tracks = listOf(
    CatalogTrack("flac", "First song", "Alpha", "Echo", format = " flac "),
    CatalogTrack("mp3", "Second song", "Alpha", "Echo", format = "MP3"),
    CatalogTrack("unknown", "Third song", "Beta", "Other"),
  )
  @Test fun reconnectAttemptsHaveBoundedCooldowns() {
    assertEquals(listOf(5000L, 3000L, 6000L, 60000L, 60000L, 60000L), (0..5).map(::reconnectDelayMs))
    assertTrue(reconnectMessage(4).contains("4 of 5"))
    assertTrue(reconnectMessage(5).contains("every 60 seconds"))
  }
  @Test fun formatAndTextFiltersComposeWithoutTreatingUnknownAsFlac() {
    assertEquals(listOf("flac"), filterSongs(tracks, " alpha ", "FLAC").map { it.id })
    assertEquals(listOf("unknown"), filterSongs(tracks, "", "Unknown").map { it.id })
    assertEquals(emptyList<String>(), filterSongs(tracks, "Beta", "FLAC").map { it.id })
  }
  @Test fun flacSelectionUsesOnlyTheFilteredQueueAndCanBeCleared() {
    var queued = emptyList<CatalogTrack>()
    compose.setContent { EternalTheme { SongsView(SyncClient(), "http://127.0.0.1:1", "", tracks, null,
      { _, queue -> queued = queue }, Modifier.fillMaxSize()) } }
    compose.onNode(hasSetTextAction()).performTextInput("Alpha")
    compose.onNodeWithContentDescription("Filter songs").performClick()
    compose.onNodeWithContentDescription("Filter format FLAC").performClick()
    compose.onNodeWithText("Second song").assertDoesNotExist()
    compose.onNodeWithText("First song").performClick()
    compose.runOnIdle { assertEquals(listOf("flac"), queued.map { it.id }) }
    compose.onNodeWithContentDescription("Filter songs").performClick()
    compose.onNodeWithText("Clear filters").performClick()
    compose.onNodeWithText("Second song").assertIsDisplayed()
  }
  @Test fun globalSearchFindsOwnedArtistsAlbumsAndSongs() {
    var opened = ""
    compose.setContent { EternalTheme { GlobalSearchView(tracks, SyncClient(), "http://127.0.0.1:1", "",
      {}, { opened = it }, { _, _ -> }, Modifier.fillMaxSize()) } }
    compose.onNode(hasSetTextAction()).performTextInput("Alpha")
    compose.onNodeWithText("Artists").assertIsDisplayed()
    compose.onNodeWithText("Albums").assertIsDisplayed()
    compose.onNodeWithText("Songs").performScrollTo().assertIsDisplayed()
    compose.onNodeWithContentDescription("Open artist Alpha").performScrollTo().performClick()
    compose.runOnIdle { assertEquals("Alpha", opened) }
  }
}
