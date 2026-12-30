package com.leaktechnologies.eternal.data

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import java.util.UUID
import org.json.JSONArray

/**
 * The remembered desktop connection. The token is protected with an Android
 * Keystore key; the preference file contains only the encrypted envelope.
 *
 * `host` is the stable primary address and the cache identity. `routes` holds
 * every address for the same desktop, so LAN and Tailscale can fail over without
 * changing the pairing or the host API.
 */
class ConnectionStore private constructor(
  context: Context,
  private val tokenCipher: TokenCipher,
) {
  constructor(context: Context) : this(context, AndroidKeystoreTokenCipher())

  private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
  private val connectivity = context.getSystemService(ConnectivityManager::class.java)

  /** Tailscale routes are only usable while a VPN transport is active. */
  fun hasVpnTransport(): Boolean =
    connectivity?.allNetworks?.any { network ->
      connectivity.getNetworkCapabilities(network)
        ?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
    } == true

  data class Saved(
    val host: String,
    val token: String,
    val routes: List<String> = listOf(host),
    val lastGood: String? = null,
    val hostId: String = "",
    val routeKey: String = "",
    val allowInsecureLan: Boolean = false,
    val tlsPin: String = "",
  ) {
    fun candidates(): List<String> = orderedRoutes(host, routes, lastGood)
  }

  fun load(): Saved? {
    val host = prefs.getString(KEY_HOST, null)?.trim().orEmpty()
    if (host.isBlank()) return null
    val encrypted = prefs.getString(KEY_TOKEN_ENC, null)
    val legacy = prefs.getString(KEY_TOKEN, null)
    val decrypted = encrypted?.takeIf { it.isNotBlank() }?.let(tokenCipher::decrypt)
    val token = decrypted
      ?: legacy?.takeIf { it.isNotBlank() }?.let(::migrateLegacyToken)
      ?: run {
        if (!encrypted.isNullOrBlank()) {
          // The stored envelope is unusable (for example an invalidated key).
          // Do not keep a value that can never be decrypted.
          prefs.edit().remove(KEY_TOKEN_ENC).apply()
        }
        return null
      }
    if (decrypted != null && !legacy.isNullOrBlank()) {
      // A previous migration may have completed the encrypted write but failed
      // to remove the legacy plaintext value.
      prefs.edit().remove(KEY_TOKEN).apply()
    }
    val routes = decodeRoutes(prefs.getString(KEY_ROUTES, null)).ifEmpty { listOf(host) }
    val lastGood = prefs.getString(KEY_LAST_GOOD, null)?.takeIf { it in routes }
    val hostId = prefs.getString(KEY_HOST_ID, null).orEmpty().trim()
    val routeKey = prefs.getString(KEY_ROUTE_KEY_ENC, null)
      ?.takeIf { it.isNotBlank() }
      ?.let(tokenCipher::decrypt)
      .orEmpty()
    val allowInsecureLan = prefs.getBoolean(KEY_ALLOW_INSECURE_LAN, false)
    val tlsPin = prefs.getString(KEY_TLS_PIN, "").orEmpty().trim()
    return Saved(host, token, routes, lastGood, hostId, routeKey, allowInsecureLan, tlsPin)
  }

  fun host(): String = prefs.getString(KEY_HOST, "").orEmpty()

  /** Stable desktop identity learned during pairing, without decrypting the token. */
  fun hostId(): String = prefs.getString(KEY_HOST_ID, "").orEmpty().trim()

  /**
   * Stable installation identity for listen and rating events. It survives
   * forget/re-pair so the same phone is always one device to the host.
   */
  @Synchronized
  fun deviceId(): String {
    val existing = prefs.getString(KEY_DEVICE_ID, null)?.trim().orEmpty()
    if (existing.isNotEmpty()) return existing
    val generated = UUID.randomUUID().toString()
    if (prefs.edit().putString(KEY_DEVICE_ID, generated).commit()) return generated
    return prefs.getString(KEY_DEVICE_ID, null)?.trim()?.takeIf { it.isNotEmpty() } ?: generated
  }

  fun displayName(): String =
    prefs.getString(KEY_NAME, "").orEmpty().trim()

  fun setDisplayName(name: String): Boolean = prefs.edit().putString(KEY_NAME, name.trim()).commit()

  /** New pairings start with the address that was just verified. */
  fun save(host: String, token: String): Boolean =
    save(host, listOf(host), token, null, "", "")

  fun save(
    host: String,
    routes: List<String>,
    token: String,
    lastGood: String? = null,
    hostId: String = "",
    routeKey: String = "",
    allowInsecureLan: Boolean = false,
    tlsPin: String = "",
  ): Boolean {
    val storedRoutes = (listOf(host) + routes)
      .map { it.trim() }
      .filter { it.isNotEmpty() }
      .distinct()
    val preferred = lastGood?.trim()?.takeIf { it in storedRoutes }
    val encryptedToken = runCatching { tokenCipher.encrypt(token) }.getOrElse { return false }
    val editor = prefs.edit()
      .putString(KEY_HOST, host)
      .putString(KEY_TOKEN_ENC, encryptedToken)
      .remove(KEY_TOKEN)
      .putString(KEY_ROUTES, JSONArray(storedRoutes).toString())
      .putBoolean(KEY_ALLOW_INSECURE_LAN, allowInsecureLan)
      .putString(KEY_HOST_ID, hostId.trim())
    if (tlsPin.isBlank()) editor.remove(KEY_TLS_PIN) else {
      val normalizedPin = SyncTls.normalizePin(tlsPin)
      if (normalizedPin == null) editor.remove(KEY_TLS_PIN) else editor.putString(KEY_TLS_PIN, normalizedPin)
    }
    if (routeKey.isBlank()) editor.remove(KEY_ROUTE_KEY_ENC)
    else editor.putString(
      KEY_ROUTE_KEY_ENC,
      runCatching { tokenCipher.encrypt(routeKey) }.getOrElse { return false },
    )
    if (preferred == null) editor.remove(KEY_LAST_GOOD) else editor.putString(KEY_LAST_GOOD, preferred)
    return editor.commit()
  }

  /** Add host-advertised routes without making the user edit the address list. */
  fun addRoutes(routes: List<String>, hostId: String = "", routeKey: String = ""): Boolean {
    val saved = load() ?: return false
    val merged = (saved.routes + routes).map { it.trim() }.filter { it.isNotEmpty() }.distinct()
    val identity = saved.hostId.ifBlank { hostId.trim() }
    val signingKey = saved.routeKey.ifBlank { routeKey.trim() }
    if (merged == saved.routes && identity == saved.hostId && signingKey == saved.routeKey) return true
    return save(
      saved.host, merged, saved.token, saved.lastGood, identity, signingKey,
      saved.allowInsecureLan, saved.tlsPin,
    )
  }

  fun rememberGood(route: String) {
    val saved = load() ?: return
    if (route in saved.routes) prefs.edit().putString(KEY_LAST_GOOD, route).apply()
  }

  /**
   * A secure route succeeded. Make it the primary address so the UI and the
   * next reconnect no longer put a stale LAN address first.
   */
  fun promoteRoute(route: String): Boolean {
    val saved = load() ?: return false
    val route = route.trim()
    if (route !in saved.routes) return false
    if (saved.host == route && saved.lastGood == route) return true
    return save(
      route, saved.routes, saved.token, route, saved.hostId, saved.routeKey,
      saved.allowInsecureLan, saved.tlsPin,
    )
  }

  /** Persist identity and routes learned from an authenticated host response. */
  fun adoptIdentity(hostId: String, routeKey: String, routes: List<String>): Boolean {
    val saved = load() ?: return false
    val merged = (saved.routes + routes).map { it.trim() }.filter { it.isNotEmpty() }.distinct()
    val identity = hostId.trim().ifBlank { saved.hostId }
    val signingKey = routeKey.trim().ifBlank { saved.routeKey }
    if (merged == saved.routes && identity == saved.hostId && signingKey == saved.routeKey) {
      return true
    }
    return save(
      saved.host, merged, saved.token, saved.lastGood, identity, signingKey,
      saved.allowInsecureLan, saved.tlsPin,
    )
  }

  fun fontChoice(): String? = prefs.getString(KEY_FONT, null)

  fun setFontChoice(id: String) {
    prefs.edit().putString(KEY_FONT, id).apply()
  }

  fun themeChoice(): String? = prefs.getString(KEY_THEME, null)

  fun setThemeChoice(id: String) {
    prefs.edit().putString(KEY_THEME, id).apply()
  }

  /** Artists hidden from the artist index only; credits remain untouched. */
  fun hiddenArtists(): Set<String> =
    prefs.getStringSet(KEY_HIDDEN_ARTISTS, emptySet())?.toSet().orEmpty()

  fun setArtistHidden(name: String, hidden: Boolean): Boolean {
    val clean = name.trim()
    if (clean.isEmpty()) return false
    val names = hiddenArtists().toMutableSet()
    if (hidden) {
      names.removeAll { it.equals(clean, ignoreCase = true) }
      names += clean
    } else {
      names.removeAll { it.equals(clean, ignoreCase = true) }
    }
    return prefs.edit().putStringSet(KEY_HIDDEN_ARTISTS, names).commit()
  }

  fun clearToken() {
    prefs.edit().remove(KEY_TOKEN).remove(KEY_TOKEN_ENC).apply()
  }

  fun clear() {
    prefs.edit()
      .remove(KEY_HOST)
      .remove(KEY_TOKEN)
      .remove(KEY_TOKEN_ENC)
      .remove(KEY_ROUTES)
      .remove(KEY_LAST_GOOD)
      .remove(KEY_HOST_ID)
      .remove(KEY_ROUTE_KEY_ENC)
      .remove(KEY_ALLOW_INSECURE_LAN)
      .remove(KEY_TLS_PIN)
      .remove(KEY_HIDDEN_ARTISTS)
      .apply()
  }

  private fun migrateLegacyToken(value: String): String? {
    val encrypted = runCatching { tokenCipher.encrypt(value) }.getOrNull() ?: run {
      // Do not leave a plaintext token behind when the Keystore cannot protect it.
      prefs.edit().remove(KEY_TOKEN).apply()
      return null
    }
    val committed = prefs.edit()
      .putString(KEY_TOKEN_ENC, encrypted)
      .remove(KEY_TOKEN)
      .commit()
    if (!committed) {
      prefs.edit().remove(KEY_TOKEN).apply()
      return null
    }
    return value
  }

  private fun decodeRoutes(raw: String?): List<String> {
    if (raw.isNullOrBlank()) return emptyList()
    return runCatching {
      val array = JSONArray(raw)
      buildList {
        for (index in 0 until array.length()) {
          array.optString(index).trim().takeIf { it.isNotEmpty() }?.let(::add)
        }
      }.distinct()
    }.getOrDefault(emptyList())
  }

  companion object {
    const val PREFS = "eternal.connection"
    private const val KEY_HOST = "host"
    private const val KEY_TOKEN = "token"
    private const val KEY_TOKEN_ENC = "token_enc"
    private const val KEY_ROUTES = "routes"
    private const val KEY_LAST_GOOD = "last_good"
    private const val KEY_HOST_ID = "host_id"
    private const val KEY_ROUTE_KEY_ENC = "route_key_enc"
    private const val KEY_ALLOW_INSECURE_LAN = "allow_insecure_lan"
    private const val KEY_TLS_PIN = "tls_pin"
    private const val KEY_FONT = "font"
    private const val KEY_THEME = "theme"
    private const val KEY_NAME = "profile_name"
    private const val KEY_HIDDEN_ARTISTS = "hidden_artists"
    private const val KEY_DEVICE_ID = "installation_device_id"

    const val WORDMARK_FONT = "michroma"
  }
}
