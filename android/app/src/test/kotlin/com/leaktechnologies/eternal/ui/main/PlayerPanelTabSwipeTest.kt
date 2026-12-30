package com.leaktechnologies.eternal.ui.main

import org.junit.Assert.assertEquals
import org.junit.Test

class PlayerPanelTabSwipeTest {
  @Test fun swipingLeftMovesToTheNextTab() {
    assertEquals(PlayerPanelTab.Lyrics, PlayerPanelTab.Info.afterHorizontalSwipe(1))
    assertEquals(PlayerPanelTab.Credits, PlayerPanelTab.Lyrics.afterHorizontalSwipe(1))
  }

  @Test fun swipingRightMovesToThePreviousTab() {
    assertEquals(PlayerPanelTab.Lyrics, PlayerPanelTab.Credits.afterHorizontalSwipe(-1))
    assertEquals(PlayerPanelTab.Info, PlayerPanelTab.Lyrics.afterHorizontalSwipe(-1))
  }

  @Test fun swipingPastEitherEdgeStaysOnTheEdgeTab() {
    assertEquals(PlayerPanelTab.Info, PlayerPanelTab.Info.afterHorizontalSwipe(-1))
    assertEquals(PlayerPanelTab.Credits, PlayerPanelTab.Credits.afterHorizontalSwipe(1))
  }
}
