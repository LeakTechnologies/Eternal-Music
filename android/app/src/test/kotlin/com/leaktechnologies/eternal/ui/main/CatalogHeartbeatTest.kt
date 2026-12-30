package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.Catalog
import com.leaktechnologies.eternal.data.SyncClient
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CatalogHeartbeatTest {
  private fun catalog(revision: Long) =
    Catalog("Eternal", SyncClient.PROTOCOL, "1", revision, "Eternal Library", emptyList())

  @Test
  fun unchangedPollReusesTheCurrentCatalogReference() {
    val currentCatalog = catalog(7)
    val state = ClientUiState.Connected(
      "192.0.2.16:47831",
      "token",
      currentCatalog,
      identity = "192.0.2.16:47831",
    )
    assertFalse(shouldMergeResolvedCatalog(state, currentCatalog))
  }

  @Test
  fun aNewCatalogResponseStillMergesEvenWhenTheRevisionMatches() {
    val state = ClientUiState.Connected(
      "192.0.2.16:47831",
      "token",
      catalog(7),
      identity = "192.0.2.16:47831",
    )
    assertTrue(shouldMergeResolvedCatalog(state, catalog(7)))
  }

  @Test
  fun offlineOrUnconnectedStatesAlwaysMergeTheResolvedCatalog() {
    val staleOffline = ClientUiState.Connected(
      "192.0.2.16:47831",
      "token",
      catalog(7),
      connection = HostConnection.Offline,
      identity = "192.0.2.16:47831",
    )
    // Resolution when offline reconnects with a freshly fetched catalog object.
    assertTrue(shouldMergeResolvedCatalog(staleOffline, catalog(7)))
    assertTrue(shouldMergeResolvedCatalog(null, catalog(7)))
    assertTrue(shouldMergeResolvedCatalog(ClientUiState.Disconnected, catalog(7)))
  }
}
