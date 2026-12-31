package com.leaktechnologies.eternal.data

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import java.net.URI
import kotlinx.coroutines.CancellationException

internal enum class HostRouteKind { Lan, Tailnet, Manual }

internal fun routeKind(url: String): HostRouteKind {
  val raw = url.trim()
  if (raw.isEmpty()) return HostRouteKind.Manual
  val host = runCatching {
    URI(if (raw.contains("://")) raw else "http://$raw").host
  }.getOrNull()?.lowercase()?.trimEnd('.') ?: return HostRouteKind.Manual
  return when {
    host == "localhost" || host == "::1" || host.startsWith("127.") -> HostRouteKind.Lan
    host.endsWith(".ts.net") || host.endsWith(".tailscale.net") -> HostRouteKind.Tailnet
    isTailnetIpv4(host) -> HostRouteKind.Tailnet
    isLanIpv4(host) -> HostRouteKind.Lan
    else -> HostRouteKind.Manual
  }
}

internal fun routeKindLabel(kind: HostRouteKind): String = when (kind) {
  HostRouteKind.Lan -> "LAN"
  HostRouteKind.Tailnet -> "Tailscale"
  HostRouteKind.Manual -> "Manual"
}

/**
 * A route may receive the bearer token only when the transport is protected:
 * HTTPS with a pinned host certificate, or loopback/USB. Plain HTTP is never
 * trusted on a LAN or tailnet, even when Tailscale supplies encryption, because
 * WireGuard does not prove which process is listening at the far end.
 */
internal fun isSecureRoute(url: String): Boolean {
  val raw = url.trim()
  if (raw.startsWith("https://", ignoreCase = true)) return true
  if (!raw.startsWith("http://", ignoreCase = true)) return false
  return isLoopbackHost(raw)
}

/** HTTPS is only useful once the host certificate has been pinned. */
internal fun isTrustedRoute(url: String, tlsPin: String?): Boolean {
  if (isLoopbackHost(url)) return true
  return isSecureRoute(url) && !SyncTls.normalizePin(tlsPin).isNullOrBlank()
}

/** Tailscale addresses are only routable while a VPN transport is present. */
internal fun vpnTransportActive(context: Context): Boolean {
  val connectivity = context.getSystemService(ConnectivityManager::class.java) ?: return false
  return connectivity.allNetworks.any { network ->
    connectivity.getNetworkCapabilities(network)
      ?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
  }
}

/**
 * Pick a route advertised by the LAN beacon for the pairing screen. Without
 * an active VPN transport a Tailscale number cannot be routed, so the LAN
 * route or beacon source address wins even if the beacon lists Tailscale first.
 */
internal fun preferredSecureRoute(
  host: String,
  port: Int,
  routes: List<String>,
  hasVpnTransport: Boolean,
): String? {
  val fallback = "https://${host.trim()}:$port"
  return (routes + fallback)
    .map { it.trim() }
    .filter { it.isNotEmpty() && isSecureRoute(it) }
    .filter { hasVpnTransport || routeKind(it) != HostRouteKind.Tailnet }
    .firstOrNull()
}

private fun isLoopbackHost(url: String): Boolean {
  val host = runCatching {
    URI(if (url.contains("://")) url else "http://$url").host
  }.getOrNull()?.lowercase()?.trimEnd('.') ?: return false
  return host == "localhost" || host == "::1" || host.startsWith("127.")
}

/**
 * The primary route stays the stable host identity. Tailscale is preferred for
 * new connections because it adds the tailnet transport on top of the pinned
 * TLS host identity; the last-good route breaks ties inside the same class, then
 * the remaining saved routes keep their stored order.
 */
internal fun orderedRoutes(primary: String, routes: List<String>, lastGood: String?): List<String> {
  val all = (listOf(primary) + routes)
    .map { it.trim() }
    .filter { it.isNotEmpty() }
    .distinct()
  val preferred = lastGood?.trim()?.takeIf { it in all }
  return all.sortedWith(
    compareBy<String> { routePriority(it) }
      .thenBy { if (preferred != null && it == preferred) 0 else 1 },
  )
}

private fun routePriority(url: String): Int = when {
  isLoopbackHost(url) -> 3
  routeKind(url) == HostRouteKind.Tailnet -> 0
  routeKind(url) == HostRouteKind.Lan -> 1
  else -> 2
}

private fun isTailnetIpv4(host: String): Boolean {
  val octets = host.split('.').mapNotNull(String::toIntOrNull)
  return octets.size == 4 &&
    octets[0] == 100 &&
    octets[1] in 64..127 &&
    octets.all { it in 0..255 }
}

private fun isLanIpv4(host: String): Boolean {
  val octets = host.split('.').mapNotNull(String::toIntOrNull)
  if (octets.size != 4 || octets.any { it !in 0..255 }) return false
  return octets[0] == 10 ||
    (octets[0] == 192 && octets[1] == 168) ||
    (octets[0] == 172 && octets[1] in 16..31)
}

/**
 * Media opens prefer a trusted LAN route before Tailscale. Control traffic can
 * keep the tailnet as its stable identity, but a local stream should not take a
 * relayed path while the phone is on the same LAN; range seeks are sensitive to
 * that extra latency. Every route here has already passed the trust filter.
 */
internal fun orderedMediaRoutes(routes: List<String>): List<String> =
  routes
    .filter { it.isNotBlank() }
    .distinct()
    .sortedBy {
      when (routeKind(it)) {
        HostRouteKind.Lan -> 0
        HostRouteKind.Tailnet -> 1
        HostRouteKind.Manual -> 2
      }
    }

/**
 * Try saved routes in order. An authentication failure is authoritative and
 * stops the walk; every other failure is treated as this route being
 * unreachable, so the token is kept and the next route is tried.
 */
internal suspend fun <T> firstReachable(
  routes: List<String>,
  onFailure: (String, Exception) -> Unit = { _, _ -> },
  probe: suspend (String) -> T,
): Pair<String, T> {
  val candidates = routes.map { it.trim() }.filter { it.isNotEmpty() }.distinct()
  var last: Exception? = null
  for (route in candidates) {
    try {
      return route to probe(route)
    } catch (error: HostUnauthorized) {
      throw error
    } catch (error: CancellationException) {
      throw error
    } catch (error: Exception) {
      onFailure(route, error)
      last = error
    }
  }
  throw last ?: IllegalStateException("No desktop route is saved.")
}
