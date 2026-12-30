package com.leaktechnologies.eternal.data

import java.io.File
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OfflineSyncIdentityTest {
  private fun tempFile(name: String): File =
    File.createTempFile("eternal-$name-", ".json").also { it.delete() }

  @Test
  fun ratingMergeUsesNewestTimestampAndLegacyHostFallback() {
    val localNewer = resolveTrackRating(80, 2_000, 20, 1_000)
    assertEquals(80, localNewer.rating)
    assertEquals(2_000L, localNewer.updatedAt)
    val remoteNewer = resolveTrackRating(80, 1_000, 60, 2_000)
    assertEquals(60, remoteNewer.rating)
    assertEquals(2_000L, remoteNewer.updatedAt)
    val tie = resolveTrackRating(80, 2_000, 60, 2_000)
    assertEquals(60, tie.rating)
    val legacy = resolveTrackRating(80, null, 60, null)
    assertEquals(60, legacy.rating)
    assertNull(legacy.updatedAt)
    assertEquals(80, resolveTrackRating(80, 2_000, 60, null).rating)
    assertEquals(60, resolveTrackRating(80, null, 60, 2_000).rating)
  }

  @Test
  fun pendingOverlayOnlyWinsWhileNewerThanTheDisplayedRating() {
    val base = ResolvedRating(60, 2_000)
    val newer = PendingRating("track-1", 20, 3_000, "host|Library")
    val stale = PendingRating("track-1", 20, 1_000, "host|Library")
    val equal = PendingRating("track-1", 20, 2_000, "host|Library")
    assertEquals(ResolvedRating(20, 3_000), applyPendingRating(base, newer))
    assertEquals(base, applyPendingRating(base, stale))
    assertEquals(base, applyPendingRating(base, equal))
    assertEquals(
      ResolvedRating(null, 3_900),
      applyPendingRating(ResolvedRating(null, null), PendingRating("t", null, 3_900, "s")),
    )
  }

  @Test
  fun scopeStaysWithHostIdentityWhenItsAddressChanges() {
    val lan = syncScope("host-abc", "https://192.0.2.16:47831", "Main Library")
    val tailscale = syncScope("host-abc", "https://100.100.100.100:47831", "Main Library")
    assertEquals(lan, tailscale)
    assertFalse(lan == syncScope("host-abc", "https://100.100.100.100:47831", "Other Library"))
    assertEquals("https://phone:1|l", syncScope("", " HTTPS://PHONE:1 ", "l"))
  }

  @Test
  fun ratingOutboxKeepsOnlyTheNewestEditPerTrackAndScope() {
    val file = tempFile("ratings")
    try {
      val store = PendingRatingStore(file)
      store.record("t1", 20, 1_000, "host-a|lib")
      store.record("t1", 80, 2_000, "host-a|lib")
      store.record("t1", 60, 1_500, "host-a|lib")
      store.record("t1", 40, 1_200, "host-b|lib")
      store.record("t2", null, 1_300, "host-a|lib")
      val hostA = store.loadForScope("host-a|lib")
      assertEquals(listOf("t2", "t1"), hostA.map { it.trackId })
      assertEquals(80, hostA.first { it.trackId == "t1" }.rating)
      assertEquals(2_000L, hostA.first { it.trackId == "t1" }.updatedAt)
      assertEquals("host-b|lib", store.loadForScope("host-b|lib").single().scope)
      // Acknowledging the older edit must not remove a newer one.
      store.remove("t1", "host-a|lib", 1_500)
      assertEquals(2_000L, store.loadForScope("host-a|lib").first { it.trackId == "t1" }.updatedAt)
      store.remove("t1", "host-a|lib", 2_000)
      assertEquals(listOf("t2"), store.loadForScope("host-a|lib").map { it.trackId })
      val reloaded = PendingRatingStore(file).load()
      assertTrue(reloaded.any { it.trackId == "t2" && it.rating == null })
    } finally {
      file.delete()
    }
  }

  @Test
  fun playOutboxReusesOneEventIdentityAndStaysScoped() {
    val file = tempFile("plays")
    try {
      val store = PendingPlayStore(file)
      val base = System.currentTimeMillis() - 10_000
      store.record("track-1", base, "event-a", "host-a|lib", "phone-a", "mobile", 120, 90_000L, 120_000L, "downloaded", "0.1.220", "session-a")
      store.record("track-1", base, "event-a", "host-a|lib", "phone-a", "mobile", 120, 90_000L, 120_000L, "downloaded", "0.1.220", "session-a")
      store.record("track-1", base + 500, "event-b", "host-b|lib", "phone-b")
      store.record("track-2", base + 1_000, "event-c", "host-a|lib", "phone-a")
      val hostA = store.loadForScope("host-a|lib")
      assertEquals(listOf("event-a", "event-c"), hostA.map { it.id })
      assertEquals(base, hostA.first().playedAt)
      assertEquals("phone-a", hostA.first().deviceId)
      assertEquals("mobile", hostA.first().platform)
      assertEquals(120, hostA.first().localOffsetMinutes)
      assertEquals(90_000L, hostA.first().audibleMs)
      assertEquals(120_000L, hostA.first().durationMs)
      assertEquals("downloaded", hostA.first().sourceDetail)
      assertEquals("0.1.220", hostA.first().appVersion)
      assertEquals("session-a", hostA.first().playbackSessionId)
      assertNull(hostA.last().playbackSessionId)
      assertEquals(listOf("event-b"), store.loadForScope("host-b|lib").map { it.id })
      store.remove("event-a")
      assertEquals(listOf("event-c"), store.loadForScope("host-a|lib").map { it.id })
      assertEquals(2, PendingPlayStore(file).load().size)
    } finally {
      file.delete()
    }
  }

  @Test
  fun catalogAcceptsAlbumArtistCredits() {
    val catalog = Json { ignoreUnknownKeys = true }.decodeFromString<Catalog>(
      """{"service":"eternal-sync","protocol":2,"version":"0.1.0","revision":7,"library":"L","tracks":[{"id":"t1","title":"ICONIC BY MISTAKE","artist":"LE SSERAFIM;ILLit;KATSEYE","album_artist":"LE SSERAFIM, ILLit, KATSEYE","display_album_artist":"LE SSERAFIM \u00b7 ILLit \u00b7 KATSEYE","album_artist_credits":{"raw_artist":"LE SSERAFIM, ILLit, KATSEYE","display_credit":"LE SSERAFIM \u00b7 ILLit \u00b7 KATSEYE","credits":[{"name":"LE SSERAFIM","credited_name":"LE SSERAFIM","join_phrase":" \u00b7 ","role":"collaborator","source":"local_tags"},{"name":"ILLit","credited_name":"ILLit","join_phrase":" \u00b7 ","role":"collaborator","source":"local_tags"},{"name":"KATSEYE","credited_name":"KATSEYE","join_phrase":"","role":"collaborator","source":"local_tags"}]}}],"artwork_revision":0}""",
    )
    val track = catalog.tracks.single()
    assertEquals(
      listOf("collaborator", "collaborator", "collaborator"),
      track.albumArtistCredits.credits.map { it.role },
    )
    assertEquals(
      listOf("LE SSERAFIM", "ILLit", "KATSEYE"),
      track.albumArtistCredits.credits.map { it.name },
    )
  }

  @Test
  fun catalogAcceptsRatingUpdatedAtFromHost() {
    val catalog = Json { ignoreUnknownKeys = true }.decodeFromString<Catalog>(
      """{"service":"eternal-sync","protocol":2,"version":"0.1.0","revision":7,"library":"L","tracks":[{"id":"t1","title":"One","rating":80,"rating_updated_at":1700000000123}],"artwork_revision":0}""",
    )
    val track = catalog.tracks.single()
    assertEquals(80, track.rating)
    assertEquals(1_700_000_000_123L, track.ratingUpdatedAt)
  }
}
