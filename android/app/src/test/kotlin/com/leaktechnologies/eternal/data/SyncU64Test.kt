package com.leaktechnologies.eternal.data

import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Test

class SyncU64Test {
  private val json = Json { ignoreUnknownKeys = true }

  @Test
  fun catalogAcceptArtworkRevisionAboveSignedLongMax() {
    val catalog = json.decodeFromString<Catalog>(
      """{"service":"eternal-sync","protocol":2,"version":"0.1.0","revision":7,"library":"L","tracks":[],"artwork_revision":9835668043662710657}""",
    )
    assertEquals("9835668043662710657", catalog.artworkRevision.toULong().toString())
  }

  @Test
  fun hostStatusAcceptsUnsignedRevision() {
    val status = json.decodeFromString<HostStatus>(
      """{"revision":18446744073709551615,"library":"L"}""",
    )
    assertEquals("18446744073709551615", status.revision.toULong().toString())
  }
}
