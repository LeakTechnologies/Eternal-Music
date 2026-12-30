package com.leaktechnologies.eternal.data

import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager
import okhttp3.OkHttpClient

/**
 * The host's TLS identity is its certificate SHA-256 fingerprint. The pin is
 * learned during pairing and checked before any bearer token is sent.
 *
 * `allowFirstUse` is only for the pairing request. Every other request needs a
 * non-blank pin; a TLS endpoint must never be accepted merely because it
 * answered.
 */
internal object SyncTls {
  fun normalizePin(raw: String?): String? =
    raw
      ?.trim()
      ?.replace(":", "")
      ?.replace(" ", "")
      ?.lowercase()
      ?.takeIf { it.isNotEmpty() && it.all { character -> character in '0'..'9' || character in 'a'..'f' } }

  fun fingerprint(certificate: X509Certificate): String =
    MessageDigest
      .getInstance("SHA-256")
      .digest(certificate.encoded)
      .joinToString("") { byte -> "%02x".format(byte) }

  fun builder(
    expectedPin: String?,
    allowFirstUse: Boolean = false,
    capture: ((String) -> Unit)? = null,
  ): OkHttpClient.Builder {
    val pin = normalizePin(expectedPin)
    val trust = PinnedTrustManager(pin, allowFirstUse, capture)
    val context = SSLContext.getInstance("TLS")
    context.init(null, arrayOf<TrustManager>(trust), null)
    val verifier =
      HostnameVerifier { _, session ->
        val certificate = session?.peerCertificates?.firstOrNull() as? X509Certificate
        certificate != null && (pin == null && allowFirstUse || fingerprint(certificate) == pin)
      }
    return OkHttpClient.Builder()
      .sslSocketFactory(context.socketFactory, trust)
      .hostnameVerifier(verifier)
  }
}

private class PinnedTrustManager(
  private val expectedPin: String?,
  private val allowFirstUse: Boolean,
  private val capture: ((String) -> Unit)?,
) : X509TrustManager {
  override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    throw CertificateException("the sync host does not accept client certificates")
  }

  override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    val certificate =
      chain?.firstOrNull() ?: throw CertificateException("the sync host presented no certificate")
    val actual = SyncTls.fingerprint(certificate)
    when {
      expectedPin != null && actual == expectedPin -> Unit
      expectedPin == null && allowFirstUse -> capture?.invoke(actual)
      expectedPin == null -> throw CertificateException(
        "this desktop has not been pinned; pair with it again",
      )
      else -> throw CertificateException(
        "the desktop presented a different TLS identity; pair with it again",
      )
    }
  }

  override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}
