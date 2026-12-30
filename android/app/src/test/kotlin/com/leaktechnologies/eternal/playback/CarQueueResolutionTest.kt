package com.leaktechnologies.eternal.playback

import androidx.media3.common.MediaItem
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CarQueueResolutionTest {
  @Test
  fun itemsWithUrisBypassCatalogResolution() {
    assertFalse(queueNeedsCatalogResolution(listOf(true, true, true)))
    assertFalse(queueNeedsCatalogResolution(emptyList()))
  }

  @Test
  fun anyBareBrowseItemStillUsesCatalogResolution() {
    assertTrue(queueNeedsCatalogResolution(listOf(true, false)))
    assertTrue(queueNeedsCatalogResolution(listOf(false)))
  }

  @Test
  fun carBrowseContainersStillNeedCatalogResolution() {
    val container = MediaItem.Builder().setMediaId("album:fixture").build()
    assertFalse(itemHasPlayableUri(container))
  }
}
