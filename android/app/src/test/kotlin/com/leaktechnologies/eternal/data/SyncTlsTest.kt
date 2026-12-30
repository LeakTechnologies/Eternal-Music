package com.leaktechnologies.eternal.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SyncTlsTest {
  @Test
  fun fingerprintsAcceptHexWithSeparatorsAndNormalizeToLowercase() {
    assertEquals("ab12", SyncTls.normalizePin(" AB:12 "))
    assertEquals("ab12", SyncTls.normalizePin("ab12"))
  }

  @Test
  fun emptyOrNonHexFingerprintsAreRejected() {
    assertNull(SyncTls.normalizePin(null))
    assertNull(SyncTls.normalizePin(""))
    assertNull(SyncTls.normalizePin("not-a-fingerprint"))
  }
}
