package com.leaktechnologies.eternal.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal interface TokenCipher {
  fun encrypt(plaintext: String): String
  fun decrypt(payload: String): String?
}

/**
 * Protects the pairing bearer token with a non-exportable Android Keystore key.
 * The key is not included in Android backup, so a restored backup must re-pair.
 */
internal class AndroidKeystoreTokenCipher(
  private val alias: String = "eternal.pairing.token.v1",
) : TokenCipher {
  override fun encrypt(plaintext: String): String {
    val cipher = Cipher.getInstance(TRANSFORMATION)
    runCatching { cipher.init(Cipher.ENCRYPT_MODE, key()) }.getOrElse {
      // A key can be invalidated by a device-security change. Recreate it once
      // so a new pairing can still be protected.
      deleteKey()
      cipher.init(Cipher.ENCRYPT_MODE, key())
    }
    val iv = cipher.iv
    val ciphertext = cipher.doFinal(plaintext.toByteArray(Charsets.UTF_8))
    return PREFIX + encode(iv) + ":" + encode(ciphertext)
  }

  override fun decrypt(payload: String): String? {
    if (!payload.startsWith(PREFIX)) return null
    val parts = payload.removePrefix(PREFIX).split(':', limit = 2)
    if (parts.size != 2) return null
    val iv = runCatching { decode(parts[0]) }.getOrNull() ?: return null
    val ciphertext = runCatching { decode(parts[1]) }.getOrNull() ?: return null
    if (iv.size != IV_BYTES || ciphertext.size < TAG_BITS / 8) return null
    return runCatching {
      val cipher = Cipher.getInstance(TRANSFORMATION)
      cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, iv))
      String(cipher.doFinal(ciphertext), Charsets.UTF_8)
    }.getOrElse {
      // A permanently invalidated key makes the stored token unusable. Drop the
      // key so the next pairing creates a fresh one; the caller must re-pair.
      deleteKey()
      null
    }
  }

  private fun key(): SecretKey {
    val keyStore = keyStore()
    val existing = keyStore.getKey(alias, null) as? SecretKey
    if (existing != null) return existing
    val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
    generator.init(
      KeyGenParameterSpec.Builder(
        alias,
        KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
      )
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        .setUserAuthenticationRequired(false)
        .build(),
    )
    return generator.generateKey()
  }

  private fun deleteKey() {
    runCatching { keyStore().deleteEntry(alias) }
  }

  private fun keyStore(): KeyStore =
    KeyStore.getInstance(KEYSTORE).apply { load(null) }

  private fun encode(bytes: ByteArray): String =
    Base64.encodeToString(bytes, Base64.NO_WRAP)

  private fun decode(value: String): ByteArray =
    Base64.decode(value, Base64.NO_WRAP)

  private companion object {
    const val KEYSTORE = "AndroidKeyStore"
    const val TRANSFORMATION = "AES/GCM/NoPadding"
    const val PREFIX = "v1:"
    const val IV_BYTES = 12
    const val TAG_BITS = 128
  }
}
