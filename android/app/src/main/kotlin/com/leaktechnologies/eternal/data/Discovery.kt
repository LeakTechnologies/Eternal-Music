package com.leaktechnologies.eternal.data

import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetSocketAddress
import java.net.SocketTimeoutException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

@Serializable
data class DiscoveredHost(
  val name: String = "Eternal",
  val host: String,
  val port: Int,
  val library: String = "",
  val protocol: Int = 1,
  @SerialName("host_id") val hostId: String = "",
  val routes: List<String> = emptyList(),
  @SerialName("routes_sig") val routesSig: String = "",
  @SerialName("tls_fingerprint") val tlsFingerprint: String = "",
)

/**
 * Listens for the host's LAN beacon. This is the first discovery transport: a
 * UDP broadcast on 47832, replaced by mDNS once the client is stable. It only
 * proposes addresses; pairing still authenticates the device.
 */
class Discovery {
  private val _hosts = MutableStateFlow<List<DiscoveredHost>>(emptyList())
  val hosts: StateFlow<List<DiscoveredHost>> = _hosts.asStateFlow()
  private val json = Json { ignoreUnknownKeys = true }

  @Volatile private var running = false

  fun start() {
    if (running) return
    running = true
    Thread {
        try {
          val socket = DatagramSocket(null)
          socket.reuseAddress = true
          socket.bind(InetSocketAddress(47832))
          socket.soTimeout = 1500
          val buffer = ByteArray(4096)
          while (running) {
            try {
              val packet = DatagramPacket(buffer, buffer.size)
              socket.receive(packet)
              val text = String(packet.data, packet.offset, packet.length)
              val found = json.decodeFromString<DiscoveredHost>(text)
              _hosts.value =
                _hosts.value.filterNot { it.host == found.host && it.port == found.port } + found
            } catch (_: SocketTimeoutException) {
            } catch (_: Exception) {
            }
          }
          socket.close()
        } catch (_: Exception) {
        }
      }
      .start()
  }

  fun stop() {
    running = false
  }

  companion object {
    /**
     * Verify the host's advertised route set. The signing key is delivered
     * only during secure pairing, so a LAN device cannot inject a new route
     * and receive the bearer token.
     */
    fun verifyRoutes(
      routeKey: String,
      hostId: String,
      routes: List<String>,
      signature: String,
    ): Boolean {
      if (routeKey.isBlank() || hostId.isBlank() || signature.isBlank()) return false
      return try {
        val message = buildString {
          append(hostId)
          routes.forEach {
            append('\n')
            append(it)
          }
        }
        val mac = javax.crypto.Mac.getInstance("HmacSHA256")
        mac.init(javax.crypto.spec.SecretKeySpec(routeKey.toByteArray(Charsets.UTF_8), "HmacSHA256"))
        val expected = mac.doFinal(message.toByteArray(Charsets.UTF_8))
        val actual = ByteArray(signature.length / 2)
        for (index in actual.indices) {
          actual[index] =
            ((signature[index * 2].digitToIntOrNull(16) ?: return false) shl 4 or
              (signature[index * 2 + 1].digitToIntOrNull(16) ?: return false)).toByte()
        }
        java.security.MessageDigest.isEqual(expected, actual)
      } catch (_: Exception) {
        false
      }
    }

    /**
     * One bounded beacon read for reconnect recovery. This deliberately does
     * not start the long-lived pairing listener: a stale pairing should be
     * able to learn the host's current secure route without requiring the
     * pairing screen to be open.
     */
    fun discoverOnce(timeoutMillis: Int = 2_500): List<DiscoveredHost> {
      val found = linkedMapOf<String, DiscoveredHost>()
      return try {
        val socket = DatagramSocket(null)
        socket.reuseAddress = true
        socket.bind(InetSocketAddress(47832))
        socket.soTimeout = timeoutMillis
        val deadline = System.currentTimeMillis() + timeoutMillis
        val buffer = ByteArray(4096)
        val json = Json { ignoreUnknownKeys = true }
        while (System.currentTimeMillis() < deadline) {
          try {
            val packet = DatagramPacket(buffer, buffer.size)
            socket.receive(packet)
            val host =
              json.decodeFromString<DiscoveredHost>(
                String(packet.data, packet.offset, packet.length),
              )
            found["${host.host}:${host.port}"] = host
          } catch (_: SocketTimeoutException) {
            break
          } catch (_: Exception) {
          }
        }
        socket.close()
        found.values.toList()
      } catch (_: Exception) {
        found.values.toList()
      }
    }
  }
}
