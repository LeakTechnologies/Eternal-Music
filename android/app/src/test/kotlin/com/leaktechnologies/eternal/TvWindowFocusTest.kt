package com.leaktechnologies.eternal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TvWindowFocusTest {
  @Test fun mainWindowFocusLossPausesOnlyWithoutAnOwnedDialog() {
    assertTrue(shouldPauseOnWindowFocusLoss(hasFocus = false, openDialogWindows = 0))
    assertFalse(shouldPauseOnWindowFocusLoss(hasFocus = false, openDialogWindows = 1))
    assertFalse(shouldPauseOnWindowFocusLoss(hasFocus = true, openDialogWindows = 0))
    assertFalse(shouldPauseOnWindowFocusLoss(hasFocus = true, openDialogWindows = 2))
  }

  @Test fun dialogWindowTrackingBalancesOpenAndClose() {
    val initial = TvDialogWindowState.openCount()
    TvDialogWindowState.opened()
    TvDialogWindowState.opened()
    assertEquals(initial + 2, TvDialogWindowState.openCount())
    TvDialogWindowState.closed()
    TvDialogWindowState.closed()
    assertEquals(initial, TvDialogWindowState.openCount())
  }
}
