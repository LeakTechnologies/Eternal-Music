package com.leaktechnologies.eternal.data

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class Ed25519VerifyTest {
  private fun hex(value: String): ByteArray =
    ByteArray(value.length / 2) { index ->
      value.substring(index * 2, index * 2 + 2).toInt(16).toByte()
    }

  @Test
  fun rfc8032EmptyMessageVectorVerifies() {
    val publicKey = hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
    val signature = hex(
      "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155" +
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    )
    assertTrue(Ed25519.verify(publicKey, ByteArray(0), signature))
    assertFalse(Ed25519.verify(publicKey, byteArrayOf(1), signature))
  }

  @Test
  fun rejectsMalformedLengthsAndTamperedSignature() {
    val publicKey = hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
    val signature = hex(
      "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155" +
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    )
    assertFalse(Ed25519.verify(ByteArray(31), ByteArray(0), signature))
    assertFalse(Ed25519.verify(publicKey, ByteArray(0), ByteArray(63)))
    val tampered = signature.copyOf()
    tampered[0] = (tampered[0].toInt() xor 1).toByte()
    assertFalse(Ed25519.verify(publicKey, ByteArray(0), tampered))
  }
}
