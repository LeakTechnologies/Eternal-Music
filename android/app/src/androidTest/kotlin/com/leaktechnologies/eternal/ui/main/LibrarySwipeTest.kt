package com.leaktechnologies.eternal.ui.main

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.playback.PlaybackUi
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class LibrarySwipeTest {
  @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
  private val selected = mutableStateOf(RootMode.Songs)
  private val track = CatalogTrack("swipe", "Fixture song", "Fixture artist", "Fixture album")
  private fun library(start: RootMode = RootMode.Songs) {
    selected.value = start
    val state = ClientUiState.Connected("http://127.0.0.1:1", "", Catalog("fixture", 1, "1", 1L, "Fixture", listOf(track)))
    compose.setContent { EternalTheme {
      LibraryScreen(
        state = state,
        mode = selected.value,
        controller = null,
        displayName = "Fixture",
        modifier = Modifier.fillMaxSize(),
        onModeChange = { selected.value = it },
      )
    } }
  }
  @Test fun swipesTraverseAllCategoriesInBothDirectionsWithoutWrapping() {
    library()
    compose.onNodeWithTag("library-category-swipe").performTouchInput { swipeRight() }
    compose.runOnIdle { assertEquals(RootMode.Songs, selected.value) }
    listOf(RootMode.Albums, RootMode.Artists, RootMode.Genres, RootMode.Playlists).forEach { mode ->
      compose.onNodeWithTag("library-category-swipe").performTouchInput { swipeLeft() }
      compose.runOnIdle { assertEquals(mode, selected.value) }
    }
    compose.onNodeWithTag("library-category-swipe").performTouchInput { swipeLeft() }
    compose.runOnIdle { assertEquals(RootMode.Playlists, selected.value) }
    listOf(RootMode.Genres, RootMode.Artists, RootMode.Albums, RootMode.Songs).forEach { mode ->
      compose.onNodeWithTag("library-category-swipe").performTouchInput { swipeRight() }
      compose.runOnIdle { assertEquals(mode, selected.value) }
    }
  }
  @Test fun smallDragsAndVerticalScrollDoNotChangeCategory() {
    library()
    repeat(2) { compose.onNodeWithTag("library-category-swipe").performTouchInput {
      swipe(center, Offset(centerX - width * 0.08f, centerY), 600)
    } }
    compose.onNodeWithTag("library-category-swipe").performTouchInput { swipeUp() }
    compose.runOnIdle { assertEquals(RootMode.Songs, selected.value) }
  }
  @Test fun albumDetailsDoNotAccidentallySwitchLibraryCategory() {
    library(RootMode.Albums)
    compose.onNodeWithText("Fixture album").performClick()
    compose.onNodeWithTag("library-category-swipe").assertDoesNotExist()
    compose.onNodeWithTag("library-category-content").performTouchInput { swipeLeft() }
    compose.runOnIdle { assertEquals(RootMode.Albums, selected.value) }
  }
  @Test fun homeAndGlobalSearchDoNotEnterTheCategorySwipeLoop() {
    library(RootMode.Home)
    compose.onNodeWithTag("library-category-swipe").assertDoesNotExist()
    compose.runOnIdle { selected.value = RootMode.Search }
    compose.onNodeWithTag("library-category-swipe").assertDoesNotExist()
  }
  @Test fun miniPlayerSwipesChangeSongsButTapsKeepTheirActions() {
    var previous = 0; var next = 0; var expanded = 0; var toggled = 0
    compose.setContent { EternalTheme {
      MiniPlayer(
        client = SyncClient(),
        host = "http://127.0.0.1:1",
        token = "",
        track = track,
        playback = PlaybackUi(isPlaying = true),
        onExpand = { expanded++ },
        onTogglePlay = { toggled++ },
        onPrevious = { previous++ },
        onNext = { next++ },
        onOpenArtist = {},
      )
    } }
    compose.onNodeWithTag("mini-player-track-swipe").performTouchInput { swipeLeft() }
    compose.onNodeWithTag("mini-player-track-swipe").performTouchInput { swipeRight() }
    compose.runOnIdle { assertEquals(1, next); assertEquals(1, previous); assertEquals(0, expanded); assertEquals(0, toggled) }
    compose.onNodeWithTag("mini-player-artwork", useUnmergedTree = true).performTouchInput { click() }
    compose.runOnIdle { assertEquals(1, expanded); assertEquals(0, toggled) }
    compose.onNodeWithContentDescription("Pause").performClick()
    compose.runOnIdle { assertEquals(1, expanded); assertEquals(1, toggled) }
  }
}
