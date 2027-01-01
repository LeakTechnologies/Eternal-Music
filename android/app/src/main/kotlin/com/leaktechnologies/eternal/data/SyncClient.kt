package com.leaktechnologies.eternal.data

import android.util.Log
import java.net.URLEncoder
import java.util.UUID
import java.util.concurrent.TimeUnit
import kotlinx.serialization.SerialName
import org.json.JSONArray
import org.json.JSONObject
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

@Serializable
data class ArtistCredit(
  val name: String,
  @SerialName("credited_name") val creditedName: String = "",
  @SerialName("artist_mbid") val artistMbid: String? = null,
  @SerialName("join_phrase") val joinPhrase: String = "",
  val role: String = "unspecified",
  val source: String = "local_tags",
)

@Serializable
data class ArtistCredits(
  @SerialName("raw_artist") val rawArtist: String = "",
  val credits: List<ArtistCredit> = emptyList(),
  @SerialName("display_credit") val displayCredit: String = "",
)

@Serializable
data class TitleAlias(
  val title: String = "",
  val language: String = "und",
  val kind: String = "translation",
  val source: String = "manual",
)

@Serializable
data class CatalogTrack(
  val id: String,
  val title: String,
  val artist: String = "",
  val album: String = "",
  val genre: String? = null,
  val year: Int? = null,
  @SerialName("release_date") val releaseDate: String? = null,
  @SerialName("date_added") val dateAdded: String? = null,
  val explicit: Boolean? = null,
  @SerialName("album_artist") val albumArtist: String = "",
  @SerialName("track_number") val trackNumber: Int? = null,
  @SerialName("disc_number") val discNumber: Int? = null,
  @SerialName("duration_ms") val durationMs: Long? = null,
  @SerialName("size_bytes") val sizeBytes: Long = 0,
  val format: String = "",
  @SerialName("bit_depth") val bitDepth: Int? = null,
  @SerialName("sample_rate_hz") val sampleRateHz: Int? = null,
  @SerialName("bit_rate_kbps") val bitRateKbps: Int? = null,
  val channels: Int? = null,
  @SerialName("play_count") val playCount: Int? = null,
  val rating: Int? = null,
  @SerialName("album_rating") val albumRating: Int? = null,
  val composer: String? = null,
  @SerialName("rating_updated_at") val ratingUpdatedAt: Long? = null,
  @SerialName("alternate_titles") val alternateTitles: List<TitleAlias> = emptyList(),
  @kotlinx.serialization.Transient val localUri: String? = null,
  @kotlinx.serialization.Transient val localArtworkUri: String? = null,
  @SerialName("display_artist") val displayArtist: String = "",
  @SerialName("artist_credits") val artistCredits: ArtistCredits = ArtistCredits(),
  @SerialName("display_album_artist") val displayAlbumArtist: String = "",
  @SerialName("album_artist_credits") val albumArtistCredits: ArtistCredits = ArtistCredits(),
)

@Serializable
data class CatalogPlaylist(
  val id: String,
  val name: String,
  @SerialName("track_ids") val trackIds: List<String> = emptyList(),
  val smart: Boolean = false,
  val pinned: Boolean = false,
  @SerialName("cover_track_id") val coverTrackId: String? = null,
  @Transient val localOnly: Boolean = false,
)

/**
 * Host revisions are unsigned 64-bit hashes. Kotlin's signed Long keeps the
 * same bits, but the JSON decoder must accept values above Long.MAX_VALUE.
 */
object U64LongSerializer : KSerializer<Long> {
  override val descriptor = PrimitiveSerialDescriptor("EternalU64", PrimitiveKind.LONG)

  override fun serialize(encoder: Encoder, value: Long) = encoder.encodeLong(value)

  override fun deserialize(decoder: Decoder): Long {
    if (decoder is JsonDecoder) {
      val text = decoder.decodeJsonElement().jsonPrimitive.content
      return text.toULongOrNull()?.toLong()
        ?: text.toLongOrNull()
        ?: error("Invalid unsigned 64-bit revision: $text")
    }
    return decoder.decodeLong()
  }
}

@Serializable
data class Catalog(
  val service: String,
  val protocol: Int,
  val version: String,
  @Serializable(with = U64LongSerializer::class) val revision: Long,
  val library: String,
  val tracks: List<CatalogTrack>,
  val computer: String = "",
  val playlists: List<CatalogPlaylist> = emptyList(),
  @SerialName("artwork_revision")
  @Serializable(with = U64LongSerializer::class)
  val artworkRevision: Long = 0,
)

@Serializable
data class HostStatus(
  @Serializable(with = U64LongSerializer::class) val revision: Long,
  @SerialName("artwork_revision")
  @Serializable(with = U64LongSerializer::class) val artworkRevision: Long = 0,
  val library: String,
  val computer: String = "",
  @SerialName("host_id") val hostId: String = "",
  @SerialName("route_key") val routeKey: String = "",
  val routes: List<String> = emptyList(),
  @SerialName("tls_fingerprint") val tlsFingerprint: String = "",
)

@Serializable
data class ArtistEvent(
  val title: String = "",
  val venue: String = "",
  val city: String = "",
  val country: String = "",
  val date: String = "",
  val url: String = "",
)

@Serializable
data class ArtistProfile(
  val provider: String = "",
  val name: String = "",
  val url: String = "",
  val bio: String = "",
  val tags: List<String> = emptyList(),
  val similar: List<String> = emptyList(),
  val events: List<ArtistEvent> = emptyList(),
  @SerialName("image_url") val imageUrl: String? = null,
  @SerialName("fetched_at_epoch_seconds") val fetchedAtEpochSeconds: Long = 0,
)

@Serializable
data class TrackCredit(
  val role: String = "",
  val name: String = "",
  val detail: String = "",
)

@Serializable
data class RecentTrackPlays(
  val id: String,
  val plays: Int = 0,
)

@Serializable
data class RecentListeningReply(
  val status: String = "",
  val days: Int = 30,
  val tracks: List<RecentTrackPlays> = emptyList(),
)

@Serializable
data class TrackCreditsReply(
  val status: String = "",
  val message: String = "",
  @SerialName("recording_id") val recordingId: String? = null,
  @SerialName("release_id") val releaseId: String? = null,
  @SerialName("release_title") val releaseTitle: String = "",
  @SerialName("release_date") val releaseDate: String = "",
  val country: String = "",
  @SerialName("country_name") val countryName: String = "",
  val label: String = "",
  val barcode: String = "",
  @SerialName("release_type") val releaseType: String = "",
  val performers: List<String> = emptyList(),
  val credits: List<TrackCredit> = emptyList(),
  val attribution: String = "",
)

@Serializable
data class ArtistProfileReply(
  val status: String,
  val profile: ArtistProfile? = null,
  val message: String = "",
  val attribution: String = "",
  val stale: Boolean = false,
)

@Serializable
data class ArtistRelationRecord(
  @SerialName("relation_id") val relationId: String = "",
  @SerialName("subject_name") val subjectName: String = "",
  @SerialName("subject_mbid") val subjectMbid: String? = null,
  @SerialName("relation_kind") val relationKind: String = "",
  @SerialName("related_name") val relatedName: String = "",
  @SerialName("related_mbid") val relatedMbid: String? = null,
  val source: String = "",
  @SerialName("source_url") val sourceUrl: String? = null,
  @SerialName("begin_date") val beginDate: String? = null,
  @SerialName("end_date") val endDate: String? = null,
  val ended: Boolean? = null,
  val attributes: List<String> = emptyList(),
  val confidence: String = "",
  @SerialName("fetched_at") val fetchedAt: String? = null,
)

@Serializable
data class ArtistRelationsReply(
  val status: String = "ok",
  val relations: List<ArtistRelationRecord> = emptyList(),
)

@Serializable
private data class PairRequest(
  val code: String,
  @SerialName("device_name") val deviceName: String,
  @SerialName("client_version") val clientVersion: String = "",
  @SerialName("client_protocol") val clientProtocol: Int = SyncClient.PROTOCOL,
)

@Serializable
private data class RatingRequest(
  @SerialName("track_id") val trackId: String,
  val rating: Int?,
  @SerialName("updated_at") val updatedAt: Long? = null,
  @SerialName("device_id") val deviceId: String? = null,
)

@Serializable
private data class PairResponse(
  val token: String,
  @SerialName("host_id") val hostId: String = "",
  @SerialName("route_key") val routeKey: String = "",
  val routes: List<String> = emptyList(),
  @SerialName("tls_fingerprint") val tlsFingerprint: String = "",
)

data class PairingResult(
  val token: String,
  val hostId: String,
  val routeKey: String,
  val routes: List<String>,
  val tlsPin: String = "",
)

/** The host rejected the bearer token; this session must be forgotten. */
class HostUnauthorized(message: String) : java.io.IOException(message)

/** The phone side of the local sync protocol. Errors carry the host's text. */
class SyncClient(private val pinProvider: (() -> String?)? = null) {
  companion object {
    const val PROTOCOL = 2
  }
  private val json = Json { ignoreUnknownKeys = true }
  @Volatile private var explicitPin: String? = null
  private val clients = java.util.concurrent.ConcurrentHashMap<String, OkHttpClient>()

  /** Install the host identity learned during pairing or loaded from storage. */
  fun trust(fingerprint: String?) {
    explicitPin = SyncTls.normalizePin(fingerprint)
  }

  fun trustedPin(): String? = activePin()

  private fun activePin(): String? =
    explicitPin ?: SyncTls.normalizePin(pinProvider?.invoke())

  private fun buildClient(pin: String?, quick: Boolean): OkHttpClient =
    SyncTls.builder(pin)
      .followRedirects(false)
      .followSslRedirects(false)
      .connectTimeout(10, TimeUnit.SECONDS)
      .readTimeout(120, TimeUnit.SECONDS)
      .addInterceptor { chain ->
        val requestId = UUID.randomUUID().toString()
        val request =
          chain.request().newBuilder()
            .header("X-Eternal-Request-Id", requestId)
            .build()
        Log.i("EternalNet", "request id=$requestId ${request.method} ${request.url.encodedPath}")
        try {
          val response = chain.proceed(request)
          Log.i("EternalNet", "response id=$requestId status=${response.code}")
          response
        } catch (error: Exception) {
          Log.w("EternalNet", "request failed id=$requestId ${error.javaClass.simpleName}: ${error.message}")
          throw error
        }
      }
      .apply {
        if (quick) {
          callTimeout(4, TimeUnit.SECONDS)
          connectTimeout(3, TimeUnit.SECONDS)
          readTimeout(4, TimeUnit.SECONDS)
        }
      }
      .build()

  private fun client(quick: Boolean = false): OkHttpClient {
    val pin = activePin()
    val key = "${pin ?: "unpinned"}:${if (quick) "quick" else "full"}"
    return clients.getOrPut(key) { buildClient(pin, quick) }
  }

  /** A client for media and artwork. The caller must have pinned the host. */
  fun httpClient(): OkHttpClient = client()

  fun normalize(host: String): String {
    val trimmed = host.trim()
    if (trimmed.isEmpty()) return ""
    val withScheme =
      when {
        trimmed.startsWith("https://", ignoreCase = true) -> trimmed
        trimmed.startsWith("http://", ignoreCase = true) -> {
          val loopback = runCatching {
            java.net.URI(trimmed).host?.let {
              it == "localhost" || it == "::1" || it.startsWith("127.")
            } ?: false
          }.getOrDefault(false)
          if (loopback) trimmed else "https://" + trimmed.removePrefix("http://")
        }
        else -> "https://$trimmed"
      }
    return withScheme.trimEnd('/')
  }

  fun pair(host: String, code: String, deviceName: String): PairingResult {
    val base = normalize(host)
    require(base.isNotEmpty()) { "Enter the desktop address first." }
    val body =
      json
        .encodeToString(PairRequest(code = code.trim(), deviceName = deviceName))
        .toRequestBody("application/json".toMediaType())
    val request = Request.Builder().url("$base/api/v1/pair").post(body).build()
    val captured = java.util.concurrent.atomic.AtomicReference<String?>(null)
    val firstUse =
      if (base.startsWith("http://", ignoreCase = true)) {
        client()
      } else {
        SyncTls.builder(expectedPin = null, allowFirstUse = true) { pin -> captured.set(pin) }
          .followRedirects(false)
          .followSslRedirects(false)
          .connectTimeout(10, TimeUnit.SECONDS)
          .readTimeout(120, TimeUnit.SECONDS)
          .build()
      }
    firstUse.newCall(request).execute().use { response ->
      val text = response.body?.string().orEmpty()
      if (response.code == 401) throw HostUnauthorized(text.ifBlank { "The pairing code is wrong." })
      if (!response.isSuccessful) {
        error(text.ifBlank { "Pairing failed (${response.code})." })
      }
      val reply = json.decodeFromString<PairResponse>(text)
      val observed = SyncTls.normalizePin(captured.get())
      if (!base.startsWith("http://", ignoreCase = true)) {
        if (observed == null) {
          error("The desktop did not present a TLS identity. Update the desktop and pair again.")
        }
        val announced = SyncTls.normalizePin(reply.tlsFingerprint)
        if (announced == null || announced != observed) {
          error("The desktop's TLS identity did not match its pairing reply. Pairing was refused.")
        }
        trust(observed)
      } else {
        trust(null)
      }
      return PairingResult(
        reply.token,
        reply.hostId,
        reply.routeKey,
        reply.routes,
        observed.orEmpty(),
      )
    }
  }

  fun catalog(host: String, token: String, quick: Boolean = false): Catalog {
    val base = normalize(host)
    val request =
      Request.Builder()
        .url("$base/api/v1/catalog")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    (if (quick) client(quick = true) else client()).newCall(request).execute().use { response ->
      val text = response.body?.string().orEmpty()
      if (response.code == 401) throw HostUnauthorized(text.ifBlank { "The desktop rejected this session." })
      if (!response.isSuccessful) {
        error(text.ifBlank { "The catalog could not be read (${response.code})." })
      }
      return json.decodeFromString<Catalog>(text)
    }
  }

  /** Authenticated short request; null supports a pre-status desktop host. */
  fun status(host: String, token: String): HostStatus? {
    val request = Request.Builder().url("${normalize(host)}/api/v1/status")
      .header("Authorization", "Bearer $token").get().build()
    client(quick = true).newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return null
      check(response.isSuccessful) { "Desktop status unavailable (${response.code})." }
      return json.decodeFromString<HostStatus>(response.body?.string().orEmpty())
    }
  }

  /** Resolve one track's private lyrics document from the host. */
  fun lyrics(host: String, token: String, trackId: String): LyricsReply? {
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/lyrics/${java.net.URLEncoder.encode(trackId, "UTF-8")}")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return null
      check(response.isSuccessful) { "Lyrics unavailable (${response.code})." }
      return json.decodeFromString<LyricsReply>(response.body?.string().orEmpty())
    }
  }

  @Serializable
  private data class PlayRequest(
    @SerialName("track_id") val trackId: String,
    @SerialName("event_id") val eventId: String? = null,
    @SerialName("playback_session_id") val playbackSessionId: String? = null,
    @SerialName("played_at") val playedAt: Long? = null,
    @SerialName("device_id") val deviceId: String? = null,
    @SerialName("library_id") val libraryId: String? = null,
    @SerialName("platform") val platform: String? = null,
    @SerialName("local_offset_minutes") val localOffsetMinutes: Int? = null,
    @SerialName("audible_ms") val audibleMs: Long? = null,
    @SerialName("duration_ms") val durationMs: Long? = null,
    @SerialName("source_detail") val sourceDetail: String? = null,
    @SerialName("app_version") val appVersion: String? = null,
  )

  /** Tell the host that a track was played, preserving event identity on retries. */
  fun recordPlay(
    host: String,
    token: String,
    trackId: String,
    eventId: String? = null,
    playedAt: Long? = null,
    deviceId: String? = null,
    libraryId: String? = null,
    platform: String? = null,
    localOffsetMinutes: Int? = null,
    audibleMs: Long? = null,
    durationMs: Long? = null,
    sourceDetail: String? = null,
    appVersion: String? = null,
    playbackSessionId: String? = null,
  ) {
    val body =
      json.encodeToString(
        PlayRequest(trackId, eventId, playbackSessionId, playedAt, deviceId, libraryId, platform, localOffsetMinutes, audibleMs, durationMs, sourceDetail, appVersion)
      ).toRequestBody("application/json".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/play")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return
      check(response.isSuccessful) { "The play count could not be recorded (${response.code})." }
    }
  }


  @Serializable
  private data class PlaybackSessionRequest(
    @SerialName("session_id") val sessionId: String,
    @SerialName("track_id") val trackId: String? = null,
    @SerialName("state") val state: String? = null,
    @SerialName("position_ms") val positionMs: Long? = null,
    @SerialName("audible_ms") val audibleMs: Long? = null,
    @SerialName("played_at") val playedAt: Long? = null,
    @SerialName("ended_at") val endedAt: Long? = null,
    @SerialName("device_id") val deviceId: String? = null,
    @SerialName("library_id") val libraryId: String? = null,
    @SerialName("platform") val platform: String? = null,
    @SerialName("local_offset_minutes") val localOffsetMinutes: Int? = null,
    @SerialName("duration_ms") val durationMs: Long? = null,
    @SerialName("source_detail") val sourceDetail: String? = null,
    @SerialName("app_version") val appVersion: String? = null,
    @SerialName("end_reason") val endReason: String? = null,
  )

  /** Best-effort live presence; the completion outbox remains canonical. */
  private fun postPlaybackSession(
    host: String,
    token: String,
    path: String,
    payload: PlaybackSessionRequest,
  ): Boolean {
    val body = json.encodeToString(payload).toRequestBody("application/json".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}$path")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return false
      check(response.isSuccessful) { "Playback presence was not recorded (${response.code})." }
      return true
    }
  }

  fun playbackStarted(
    host: String,
    token: String,
    sessionId: String,
    trackId: String,
    playedAt: Long,
    deviceId: String?,
    libraryId: String?,
    platform: String?,
    localOffsetMinutes: Int?,
    durationMs: Long?,
    sourceDetail: String?,
    appVersion: String?,
  ): Boolean =
    postPlaybackSession(
      host,
      token,
      "/api/v1/playback/start",
      PlaybackSessionRequest(
        sessionId = sessionId,
        trackId = trackId,
        playedAt = playedAt,
        deviceId = deviceId,
        libraryId = libraryId,
        platform = platform,
        localOffsetMinutes = localOffsetMinutes,
        durationMs = durationMs,
        sourceDetail = sourceDetail,
        appVersion = appVersion,
      ),
    )

  fun playbackHeartbeat(
    host: String,
    token: String,
    sessionId: String,
    playing: Boolean,
    positionMs: Long,
    audibleMs: Long,
  ): Boolean =
    postPlaybackSession(
      host,
      token,
      "/api/v1/playback/heartbeat",
      PlaybackSessionRequest(
        sessionId = sessionId,
        state = if (playing) "playing" else "paused",
        positionMs = positionMs.coerceAtLeast(0L),
        audibleMs = audibleMs.coerceAtLeast(0L),
      ),
    )

  fun playbackEnded(
    host: String,
    token: String,
    sessionId: String,
    endedAt: Long,
    positionMs: Long,
    audibleMs: Long,
    endReason: String,
  ): Boolean =
    postPlaybackSession(
      host,
      token,
      "/api/v1/playback/end",
      PlaybackSessionRequest(
        sessionId = sessionId,
        endedAt = endedAt,
        positionMs = positionMs.coerceAtLeast(0L),
        audibleMs = audibleMs.coerceAtLeast(0L),
        endReason = endReason,
      ),
    )

  @Serializable
  private data class MixNextRequest(
    @SerialName("seed_track_ids") val seedTrackIds: List<String> = emptyList(),
    @SerialName("exclude_track_ids") val excludeTrackIds: List<String> = emptyList(),
    val count: Int = 5,
    @SerialName("exclude_explicit") val excludeExplicit: Boolean = false,
    val seed: Long = 0,
  )

  @Serializable
  private data class MixNextResponse(
    @SerialName("track_ids") val trackIds: List<String> = emptyList(),
  )

  /** Ask the host for local mix candidates; the host does no selection-time network work. */
  fun mixNext(
    host: String,
    token: String,
    seedTrackIds: List<String>,
    excludeTrackIds: List<String>,
    count: Int = 5,
    excludeExplicit: Boolean = false,
    seed: Long = System.currentTimeMillis(),
  ): List<String> {
    val body =
      json.encodeToString(
        MixNextRequest(
          seedTrackIds = seedTrackIds.take(100),
          excludeTrackIds = excludeTrackIds.take(5_000),
          count = count.coerceIn(1, 100),
          excludeExplicit = excludeExplicit,
          seed = seed.coerceAtLeast(1L),
        ),
      ).toRequestBody("application/json".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/mix/next")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return emptyList()
      check(response.isSuccessful) { "Mix candidates could not be loaded (${response.code})." }
      return json.decodeFromString<MixNextResponse>(response.body?.string().orEmpty()).trackIds
    }
  }

  private fun playlistBody(name: String? = null, trackIds: List<String>): org.json.JSONObject =
    JSONObject().apply {
      if (name != null) put("name", name)
      put("track_ids", JSONArray(trackIds))
    }

  /** Create a playlist in the desktop library; the phone owns no second copy. */
  fun createPlaylist(host: String, token: String, name: String, trackIds: List<String>) {
    val body = playlistBody(name, trackIds).toString()
      .toRequestBody("application/json".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/playlist")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      check(response.isSuccessful) { "The playlist could not be created (${response.code})." }
    }
  }

  /** Add catalog tracks to an existing desktop playlist. */
  fun addTracksToPlaylist(
    host: String,
    token: String,
    playlistId: String,
    trackIds: List<String>,
  ) {
    val body = playlistBody(null, trackIds).toString()
      .toRequestBody("application/json".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/playlist/${URLEncoder.encode(playlistId, "UTF-8")}/tracks")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      check(response.isSuccessful) { "The tracks could not be added (${response.code})." }
    }
  }

  /**
   * Host-cached artist portrait. `cachedOnly` is used by browsing cards so a
   * grid does not trigger a provider request for every visible artist.
   */
  fun artistPortrait(
    host: String,
    token: String,
    artist: String,
    cachedOnly: Boolean = false,
  ): ByteArray? {
    val encoded = URLEncoder.encode(artist.trim(), "UTF-8")
    val suffix = if (cachedOnly) "&cached=1" else ""
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/artist/portrait?name=$encoded$suffix")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return null
      check(response.isSuccessful) { "Artist portrait could not be read (${response.code})." }
      return response.body?.bytes()
    }
  }

  /**
   * Persist a user-chosen portrait on the paired desktop. The desktop validates
   * the bytes and keeps the existing portrait GET path as the single read path.
   */
  fun uploadArtistPortrait(host: String, token: String, artist: String, bytes: ByteArray) {
    val encoded = URLEncoder.encode(artist.trim(), "UTF-8")
    val body = bytes.toRequestBody("application/octet-stream".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/artist/portrait?name=$encoded")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      check(response.isSuccessful) { "The desktop could not store the artist image (${response.code})." }
    }
  }

  /** Host-cached wide artist backdrop; separate from the square portrait. */
  fun artistBackdrop(
    host: String,
    token: String,
    artist: String,
    cachedOnly: Boolean = false,
  ): ByteArray? {
    val encoded = URLEncoder.encode(artist.trim(), "UTF-8")
    val suffix = if (cachedOnly) "&cached=1" else ""
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/artist/backdrop?name=$encoded$suffix")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return null
      check(response.isSuccessful) { "Artist backdrop could not be read (${response.code})." }
      return response.body?.bytes()
    }
  }

  /** Host-resolved MusicBrainz credits for one track. */
  fun trackCredits(host: String, token: String, trackId: String): TrackCreditsReply {
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/credits/$trackId")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (!response.isSuccessful) {
        throw IllegalStateException("Credits are unavailable (${response.code}).")
      }
      return json.decodeFromString<TrackCreditsReply>(response.body?.string().orEmpty())
    }
  }

  /** Host recent qualified listen counts across devices for a trailing day window. */
  fun recentListening(host: String, token: String, days: Int): RecentListeningReply {
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/home/popular-albums?days=${days.coerceIn(1, 3650)}")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) return RecentListeningReply(status = "unsupported", days = days)
      if (!response.isSuccessful) {
        throw IllegalStateException("Recent listening is unavailable (${response.code}).")
      }
      return json.decodeFromString<RecentListeningReply>(response.body?.string().orEmpty())
    }
  }

  /** Host-owned artist profile. The phone never receives the provider key. */
  fun artistProfile(host: String, token: String, artist: String): ArtistProfileReply {
    val encoded = URLEncoder.encode(artist.trim(), "UTF-8")
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/artist?name=$encoded")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (response.code == 404) {
        return ArtistProfileReply(status = "unavailable", message = "This desktop does not serve artist information.")
      }
      if (!response.isSuccessful) {
        return ArtistProfileReply(status = "unavailable", message = "Artist information is unavailable (${response.code}).")
      }
      return json.decodeFromString<ArtistProfileReply>(response.body?.string().orEmpty())
    }
  }

  /** Host-exported artist relations from EternalDB (local-first, provenance-backed). */
  fun artistRelations(host: String, token: String, artist: String): ArtistRelationsReply {
    val encoded = URLEncoder.encode(artist.trim(), "UTF-8")
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/artist-relations?name=$encoded")
        .header("Authorization", "Bearer $token")
        .get()
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (!response.isSuccessful) return ArtistRelationsReply(status = "unavailable")
      return json.decodeFromString<ArtistRelationsReply>(response.body?.string().orEmpty())
    }
  }

  /** Persist a 0-100 rating through the host library; null/0 clears it. */
  fun setRating(
    host: String,
    token: String,
    trackId: String,
    rating: Int?,
    updatedAt: Long? = null,
    deviceId: String? = null,
  ): Boolean {
    val body =
      json.encodeToString(RatingRequest(trackId, rating, updatedAt, deviceId))
        .toRequestBody("application/json".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/rating")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      val reply = response.body?.string().orEmpty().trim()
      check(response.isSuccessful) { "Rating could not be saved (${response.code})." }
      // The host accepts a stale edit for idempotence but keeps its newer one.
      return reply != "rating already current"
    }
  }

  /** Tell the paired desktop which tracks and playlists this phone keeps offline. */
  fun reportDeviceDownloads(
    host: String,
    token: String,
    downloads: List<String>,
    subscriptions: List<String>,
  ) {
    val payload = buildString {
      append("{\"downloads\":[")
      append(downloads.joinToString(",") { json.encodeToString(it) })
      append("],\"subscriptions\":[")
      append(subscriptions.joinToString(",") { json.encodeToString(it) })
      append("]}")
    }
    val body = payload.toRequestBody("application/json".toMediaType())
    val request =
      Request.Builder()
        .url("${normalize(host)}/api/v1/device-downloads")
        .header("Authorization", "Bearer $token")
        .post(body)
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      check(response.isSuccessful) { "Device downloads could not be saved (${response.code})." }
    }
  }

  /**
   * Download one original rendition to an app-private temporary file. The
   * completed file is accepted only when the host's SHA-256 header matches.
   */
  fun download(
    host: String,
    token: String,
    trackId: String,
    destination: java.io.File,
    quality: String = "original",
    onProgress: (downloaded: Long, total: Long?) -> Unit = { _, _ -> },
  ): String {
    val id = URLEncoder.encode(trackId, "UTF-8")
    val request = Request.Builder()
      .url("${normalize(host)}/api/v1/download/$id?quality=$quality")
      .header("Authorization", "Bearer $token")
      .get()
      .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 401) throw HostUnauthorized("The desktop rejected this session.")
      if (!response.isSuccessful) {
        error("Download failed (${response.code}).")
      }
      val expected = response.header("X-Eternal-Sha256")
        ?: error("The desktop did not provide a download checksum.")
      val body = response.body ?: error("The desktop returned an empty download.")
      val total = body.contentLength().takeIf { it > 0 }
      val digest = java.security.MessageDigest.getInstance("SHA-256")
      var downloaded = 0L
      try {
        body.byteStream().use { input ->
          destination.outputStream().use { output ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
              val read = input.read(buffer)
              if (read < 0) break
              if (read == 0) continue
              output.write(buffer, 0, read)
              digest.update(buffer, 0, read)
              downloaded += read
              onProgress(downloaded, total)
            }
          }
        }
      } catch (error: Exception) {
        destination.delete()
        throw error
      }
      val actual = digest.digest().joinToString("") { "%02x".format(it) }
      if (!actual.equals(expected.trim(), ignoreCase = true)) {
        destination.delete()
        error("The downloaded file did not match the desktop checksum.")
      }
      return expected.trim().lowercase()
    }
  }

  fun streamUrl(host: String, id: String): String = "${normalize(host)}/api/v1/stream/$id"

  fun artworkUrl(host: String, id: String, width: Int? = null): String {
    val base = "${normalize(host)}/api/v1/art/$id"
    return if (width == null) base else "$base?w=${width.coerceIn(64, 1600)}"
  }

  fun artwork(host: String, token: String, id: String, width: Int? = null): ByteArray? {
    val request =
      Request.Builder()
        .url(artworkUrl(host, id, width))
        .header("Authorization", "Bearer $token")
        .build()
    client().newCall(request).execute().use { response ->
      if (response.code == 404) return null
      check(response.isSuccessful) { "Artwork could not be read (${response.code})." }
      return response.body?.bytes()
    }
  }
}


