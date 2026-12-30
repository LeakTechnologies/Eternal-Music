package com.leaktechnologies.eternal.ui.main

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.playback.PlaybackUi
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class PlayerPullDismissTest {
  @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
  private var previous = 0
  private var next = 0
  private var closed = 0
  private fun player() {
    val track = CatalogTrack("gesture", "Fixture song", "Fixture artist", "Fixture album")
    val state = ClientUiState.Connected("http://127.0.0.1:1", "", Catalog("fixture", 1, "1", 1L, "Fixture", listOf(track)))
    compose.setContent { EternalTheme { Box(Modifier.requiredSize(360.dp, 640.dp)) {
      FullPlayer(
        state = state,
        client = SyncClient(),
        controller = null,
        playback = PlaybackUi(isPlaying = true),
        track = track,
        quality = StreamQuality.Original,
        onQualityChange = {},
        showQueue = false,
        onShowQueue = {},
        onDismissQueue = {},
        onClose = { closed++ },
        onPrevious = { previous++ },
        onNext = { next++ },
      )
    } } }
  }
  @Test fun artworkSwipesChangeTracksOnceInEachDirection() {
    player()
    compose.onNodeWithTag("player-track-swipe").performTouchInput { swipeLeft() }
    compose.runOnIdle { assertEquals(1, next); assertEquals(0, previous); assertEquals(0, closed) }
    compose.onNodeWithTag("player-track-swipe").performTouchInput { swipeRight() }
    compose.runOnIdle { assertEquals(1, next); assertEquals(1, previous); assertEquals(0, closed) }
  }
  @Test fun smallHorizontalDragsDoNotAccumulateIntoTrackChanges() {
    player()
    repeat(2) {
      compose.onNodeWithTag("player-track-swipe").performTouchInput {
        swipe(center, Offset(centerX - width * 0.1f, centerY), 600)
      }
    }
    compose.runOnIdle { assertEquals(0, next); assertEquals(0, previous); assertEquals(0, closed) }
  }
  @Test fun downwardPullAwayFromTheSmallButtonMinimizesOnce() {
    player()
    compose.onNodeWithTag("player-pull-handle").performTouchInput {
      swipe(Offset(width * 0.8f, centerY), Offset(width * 0.8f, centerY + height * 6), 500)
    }
    compose.runOnIdle { assertEquals(1, closed) }
  }
  @Test fun smallPullReturnsAndDoesNotAccumulateIntoDismissal() {
    player()
    repeat(2) {
      compose.onNodeWithTag("player-pull-handle").performTouchInput {
        swipe(center, Offset(centerX, centerY + height * 1.5f), 1000)
      }
      compose.runOnIdle { assertEquals(0, closed) }
    }
    compose.onNodeWithContentDescription("Collapse player").performClick()
    compose.runOnIdle { assertEquals(1, closed) }
  }
  @Test fun aMediumPullDoesNotDismiss() {
    player()
    compose.onNodeWithTag("player-pull-handle").performTouchInput {
      swipe(center, Offset(centerX, centerY + height * 4), 600)
    }
    compose.runOnIdle { assertEquals(0, closed) }
  }
  @Test fun horizontalSwipeDoesNotMinimize() {
    player()
    compose.onNodeWithTag("player-pull-handle").performTouchInput { swipeLeft() }
    compose.runOnIdle { assertEquals(0, closed) }
  }
  @Test fun pullOnArtworkAtTheTopMinimizes() {
    player()
    compose.onNodeWithTag("player-scroll-content").performTouchInput {
      swipe(Offset(width * 0.8f, height * 0.3f), Offset(width * 0.8f, height * 0.7f), 500)
    }
    compose.runOnIdle { assertEquals(1, closed) }
  }
  @Test fun detailsScrollBackBeforeThePlayerCanBePulledAway() {
    player()
    compose.onNodeWithTag("player-scroll-content").assertExists()
    compose.onNodeWithTag("player-scroll-content").performTouchInput {
      swipe(Offset(width * 0.8f, height * 0.5f), Offset(width * 0.8f, height * 0.58f), 500)
    }
    compose.runOnIdle { assertEquals(0, closed) }
  }
}
