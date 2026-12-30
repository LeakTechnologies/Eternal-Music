package com.leaktechnologies.eternal.ui.main

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.playback.PlaybackUi
import com.leaktechnologies.eternal.ui.theme.EternalTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class FullPlayerTest {
  @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

  @Test fun largeTextOnShortScreenKeepsActionsReachableWithoutArtwork() {
    val track = CatalogTrack(id = "layout-fixture", title = "A very long song title for a compact display", artist = "Fixture artist", album = "Fixture album")
    val state = ClientUiState.Connected("http://127.0.0.1:1", "", Catalog("fixture", 1, "1", 1L, "Fixture", listOf(track)))
    var queueOpened = 0
    compose.setContent {
      val density = LocalDensity.current
      EternalTheme {
        CompositionLocalProvider(LocalDensity provides Density(density.density, 1.8f)) {
          Box(Modifier.requiredSize(320.dp, 640.dp)) {
            FullPlayer(
              state = state,
              client = SyncClient(),
              controller = null,
              playback = PlaybackUi(),
              track = track,
              quality = StreamQuality.Original,
              onQualityChange = {},
              showQueue = false,
              onShowQueue = { queueOpened++ },
              onDismissQueue = {},
              onClose = {},
            )
          }
        }
      }
    }
    compose.onNodeWithText("Playing from Fixture").assertIsDisplayed()
    compose.onNodeWithContentDescription("Playlist and up next").assertIsDisplayed().performClick()
    compose.runOnIdle { assertEquals(1, queueOpened) }
    compose.onNodeWithContentDescription("Track actions").performClick()
    compose.onNodeWithText("Track info").assertExists()
    compose.onNodeWithText("Lyrics").assertExists()
    compose.onNodeWithContentDescription("Close track actions").performClick()
    compose.onNodeWithContentDescription("Player volume").assertDoesNotExist()
    compose.onNodeWithContentDescription("Collapse player").assertIsDisplayed()
  }

  @Test fun outageAndPlaybackFailureStayVisibleInTheFullPlayer() {
    val track = CatalogTrack("offline", "Fixture song")
    val state = ClientUiState.Connected("http://127.0.0.1:1", "", Catalog("fixture", 1, "1", 1L, "Fixture", listOf(track), "Laptop"), HostConnection.Offline, 2)
    compose.setContent { EternalTheme {
      FullPlayer(
        state = state,
        client = SyncClient(),
        controller = null,
        playback = PlaybackUi(error = "Playback failed fixture"),
        track = track,
        quality = StreamQuality.Original,
        onQualityChange = {},
        showQueue = false,
        onShowQueue = {},
        onDismissQueue = {},
        onClose = {},
      )
    } }
    compose.onNodeWithText("Playing from Fixture").assertIsDisplayed()
    compose.onNodeWithText("Offline").assertExists()
    compose.onNodeWithText("Playback failed fixture").assertIsDisplayed()
  }

  @Test fun brightArtworkRetainsHueWithAReadableBackdrop() {
    val background = Color(0xFF101416)
    listOf(Color.White, Color.Green, Color.Magenta, Color.Yellow, Color.Black).forEach {
      assertTrue(playerBackdrop(it, background).luminance() <= 0.071f)
    }
    val green = playerBackdrop(Color.Green, background)
    assertTrue(green.green > green.red && green.green > green.blue)
    assertEquals(background, playerBackdrop(null, background))
  }
}
