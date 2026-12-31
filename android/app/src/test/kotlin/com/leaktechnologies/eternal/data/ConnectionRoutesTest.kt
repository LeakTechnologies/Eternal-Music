package com.leaktechnologies.eternal.data

import java.io.IOException
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class ConnectionRoutesTest {
  @Test
  fun savedRoutesPreferLastGoodWithoutLosingThePrimary() {
    val saved = ConnectionStore.Saved(
      host = "http://10.0.0.16:47831",
      token = "token",
      routes = listOf("http://10.0.0.16:47831", "http://100.100.100.100:47831"),
      lastGood = "http://100.100.100.100:47831",
    )

    assertEquals(
      listOf("http://100.100.100.100:47831", "http://10.0.0.16:47831"),
      saved.candidates(),
    )
  }

  @Test
  fun orderedRoutesDeduplicatesAndKeepsSavedOrder() {
    assertEquals(
      listOf("http://tail:1", "http://lan:1", "http://manual:1"),
      orderedRoutes(
        primary = "http://lan:1",
        routes = listOf("http://lan:1", "http://tail:1", "http://manual:1"),
        lastGood = "http://tail:1",
      ),
    )
  }

  @Test
  fun pairingRouteSkipsTailscaleWithoutVpnAndFallsBackToTheBeaconLanHost() {
    val routes = listOf(
      "https://100.85.219.71:47831",
      "https://192.168.2.16:47831",
    )
    assertEquals(
      "https://192.168.2.16:47831",
      preferredSecureRoute("192.168.2.16", 47831, routes, hasVpnTransport = false),
    )
    assertEquals(
      "https://100.85.219.71:47831",
      preferredSecureRoute("192.168.2.16", 47831, routes, hasVpnTransport = true),
    )
    assertEquals(
      "https://192.168.2.16:47831",
      preferredSecureRoute("192.168.2.16", 47831, emptyList(), hasVpnTransport = false),
    )
  }

  @Test
  fun routeKindsDistinguishLanTailnetAndManual() {
    assertEquals(HostRouteKind.Lan, routeKind("http://10.0.0.16:47831"))
    assertEquals(HostRouteKind.Lan, routeKind("http://10.0.0.5:47831"))
    assertEquals(HostRouteKind.Lan, routeKind("http://127.0.0.1:47831"))
    assertEquals(HostRouteKind.Tailnet, routeKind("http://100.100.100.100:47831"))
    assertEquals(HostRouteKind.Tailnet, routeKind("http://desktop.tailnet.ts.net:47831"))
    assertEquals(HostRouteKind.Manual, routeKind("https://music.example.com"))
  }

  @Test
  fun onlyHttpsOrLoopbackRoutesMayCarryTheToken() {
    assertFalse(isSecureRoute("http://100.100.100.100:47831"))
    assertFalse(isSecureRoute("http://desktop.tailnet.ts.net:47831"))
    assertTrue(isSecureRoute("http://127.0.0.1:47831"))
    assertTrue(isSecureRoute("https://100.100.100.100:47831"))
    assertTrue(isSecureRoute("https://music.example.com"))
    assertFalse(isSecureRoute("http://10.0.0.16:47831"))
    assertFalse(isSecureRoute("http://10.0.0.5:47831"))
    assertFalse(isSecureRoute("http://music.example.com"))
  }

  @Test
  fun aNonLoopbackRouteNeedsAPinnedCertificate() {
    assertFalse(isTrustedRoute("https://10.0.0.16:47831", null))
    assertFalse(isTrustedRoute("https://10.0.0.16:47831", ""))
    assertTrue(isTrustedRoute("https://10.0.0.16:47831", "ab12"))
    assertTrue(isTrustedRoute("http://127.0.0.1:47831", null))
    assertFalse(isTrustedRoute("http://10.0.0.16:47831", "ab12"))
  }

  @Test
  fun tailscaleWinsOverLanForHandoverEvenWhenLanWasLastGood() {
    assertEquals(
      listOf(
        "https://100.100.100.100:47831",
        "https://10.0.0.16:47831",
      ),
      orderedRoutes(
        primary = "https://10.0.0.16:47831",
        routes = listOf("https://10.0.0.16:47831", "https://100.100.100.100:47831"),
        lastGood = "https://10.0.0.16:47831",
      ),
    )
  }

  @Test
  fun loopbackStaysLastForUsbFallback() {
    assertEquals(
      listOf(
        "https://100.100.100.100:47831",
        "https://10.0.0.16:47831",
        "http://127.0.0.1:47831",
      ),
      orderedRoutes(
        primary = "http://127.0.0.1:47831",
        routes = listOf("https://10.0.0.16:47831", "https://100.100.100.100:47831"),
        lastGood = "http://127.0.0.1:47831",
      ),
    )
  }

  @Test
  fun mediaRoutesPreferTrustedLanBeforeTailscale() {
    assertEquals(
      listOf(
        "https://10.0.0.16:47831",
        "https://100.100.100.100:47831",
        "https://manual.example:47831",
      ),
      orderedMediaRoutes(
        listOf(
          "https://100.100.100.100:47831",
          "https://manual.example:47831",
          "https://10.0.0.16:47831",
        ),
      ),
    )
  }

  @Test
  fun fallbackTriesTheNextRouteAfterAnUnreachableOne() = runTest {
    val attempts = mutableListOf<String>()
    val result = firstReachable(listOf("http://lan:1", "http://tail:1")) { route ->
      attempts += route
      if (route == "http://lan:1") throw IOException("offline")
      "catalog"
    }

    assertEquals("http://tail:1" to "catalog", result)
    assertEquals(listOf("http://lan:1", "http://tail:1"), attempts)
  }

  @Test
  fun unauthorizedStopsTheWalkImmediately() = runTest {
    var attempts = 0
    try {
      firstReachable(listOf("http://lan:1", "http://tail:1")) {
        attempts += 1
        throw HostUnauthorized("revoked")
      }
      fail("expected HostUnauthorized")
    } catch (expected: HostUnauthorized) {
      assertEquals("revoked", expected.message)
    }
    assertEquals(1, attempts)
  }

  @Test
  fun allUnreachableRoutesReturnTheLastFailure() = runTest {
    try {
      firstReachable(listOf("http://lan:1", "http://tail:1")) { route ->
        throw IOException(route)
      }
      fail("expected IOException")
    } catch (expected: IOException) {
      assertEquals("http://tail:1", expected.message)
    }
  }
}
