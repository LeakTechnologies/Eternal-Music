package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.PlayEvent
import com.leaktechnologies.eternal.data.RecentPlayStore
import java.time.Instant
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.YearMonth
import java.time.ZoneOffset

const val NEW_ADDITION_DAYS = 14L
const val NEW_RELEASE_MONTHS = 3L

private fun parseTimeMs(value: String?): Long? {
  if (value.isNullOrBlank()) return null
  return runCatching { Instant.parse(value.trim()).toEpochMilli() }
    .recoverCatching { OffsetDateTime.parse(value.trim()).toInstant().toEpochMilli() }
    .getOrNull()
}

internal fun effectiveReleaseDate(releaseDate: String?, year: Int?): String? {
  val candidate = releaseDate?.trim().orEmpty()
  val validCandidate = candidate.isNotEmpty() && runCatching {
    val parts = candidate.split('-')
    when {
      parts.size == 3 && parts[0].length == 4 && parts[1].length == 2 && parts[2].length == 2 -> {
        LocalDate.parse(candidate)
        true
      }
      parts.size == 2 && parts[0].length == 4 && parts[1].length == 2 -> {
        YearMonth.parse(candidate)
        true
      }
      parts.size == 1 && parts[0].length == 4 -> parts[0].toInt() in 1000..9999
      else -> false
    }
  }.getOrDefault(false)
  if (validCandidate) return candidate
  return year?.takeIf { it in 1000..9999 }?.toString()
}

internal fun isNewAddition(dateAdded: String?, nowMs: Long = System.currentTimeMillis()): Boolean {
  val added = parseTimeMs(dateAdded) ?: return false
  val span = NEW_ADDITION_DAYS * 86_400_000L
  return added >= nowMs - span && added <= nowMs
}

internal fun isNewRelease(
  releaseDate: String?,
  nowMs: Long = System.currentTimeMillis(),
): Boolean = isNewReleaseFor(releaseDate, null, nowMs)

internal fun isNewReleaseFor(
  releaseDate: String?,
  year: Int?,
  nowMs: Long = System.currentTimeMillis(),
): Boolean {
  val value = effectiveReleaseDate(releaseDate, year) ?: return false
  val today = Instant.ofEpochMilli(nowMs).atZone(ZoneOffset.UTC).toLocalDate()
  val cutoff = today.minusMonths(NEW_RELEASE_MONTHS)
  val parts = value.split('-')
  return runCatching {
    when {
      parts.size == 3 && parts[0].length == 4 && parts[1].length == 2 && parts[2].length == 2 -> {
        val released = LocalDate.parse(value)
        !released.isBefore(cutoff) && !released.isAfter(today)
      }
      parts.size == 2 && parts[0].length == 4 && parts[1].length == 2 -> {
        val released = YearMonth.parse(value)
        !released.atEndOfMonth().isBefore(cutoff) && !released.atDay(1).isAfter(today)
      }
      parts.size == 1 && parts[0].length == 4 -> {
        val releasedYear = parts[0].toInt()
        releasedYear in 1000..9999 &&
          !LocalDate.of(releasedYear, 12, 31).isBefore(cutoff) &&
          !LocalDate.of(releasedYear, 1, 1).isAfter(today)
      }
      else -> false
    }
  }.getOrDefault(false)
}

internal fun highlightDaysLeft(dateAdded: String?, nowMs: Long = System.currentTimeMillis()): Long? {
  val added = parseTimeMs(dateAdded) ?: return null
  val span = NEW_ADDITION_DAYS * 86_400_000L
  if (added > nowMs || added < nowMs - span) return null
  val elapsedDays = (nowMs - added) / 86_400_000L
  return (NEW_ADDITION_DAYS - elapsedDays).coerceIn(1L, NEW_ADDITION_DAYS)
}

internal fun newestDateAdded(tracks: List<CatalogTrack>): String? =
  tracks.mapNotNull { it.dateAdded?.takeIf(String::isNotBlank) }
    .maxByOrNull { parseTimeMs(it) ?: Long.MIN_VALUE }

internal fun albumIsNewRelease(tracks: List<CatalogTrack>, nowMs: Long = System.currentTimeMillis()): Boolean =
  tracks.any { isNewReleaseFor(it.releaseDate, it.year, nowMs) }

/** Album-level freshness tags shown on album cards and album detail headers. */
internal fun albumFreshnessBadges(
  tracks: List<CatalogTrack>,
  nowMs: Long = System.currentTimeMillis(),
): List<String> = buildList {
  if (albumIsNewRelease(tracks, nowMs)) add("NEW RELEASE")
  if (isNewAddition(newestDateAdded(tracks), nowMs)) add("RECENTLY ADDED")
}

const val HOME_NEW_RELEASE_LIMIT = 6

/** New Release highlights shown on Home and TV; newest release wins. */
internal fun newReleaseHighlightAlbums(
  tracks: List<CatalogTrack>,
  nowMs: Long = System.currentTimeMillis(),
  limit: Int = HOME_NEW_RELEASE_LIMIT,
): List<List<CatalogTrack>> {
  if (limit <= 0) return emptyList()
  return catalogAlbums(tracks)
    .filter { albumIsNewRelease(it.tracks, nowMs) }
    .sortedWith(
      compareByDescending<CatalogAlbum> { album ->
        album.tracks
          .mapNotNull { effectiveReleaseDate(it.releaseDate, it.year) }
          .maxOrNull()
          .orEmpty()
      }.thenByDescending {
        parseTimeMs(newestDateAdded(it.tracks)) ?: Long.MIN_VALUE
      }.thenBy { catalogSortKey(it.title) }
        .thenBy { it.key.stableId },
    )
    .take(limit)
    .map { it.tracks }
}

/** The first timed New Release highlight, for callers that need one album. */
internal fun newReleaseHighlightAlbum(
  tracks: List<CatalogTrack>,
  nowMs: Long = System.currentTimeMillis(),
): List<CatalogTrack>? = newReleaseHighlightAlbums(tracks, nowMs, limit = 1).firstOrNull()

/** Per-track plays inside the selected Home window, merging host and local history. */
internal fun recentTrackPlaysById(
  tracks: List<CatalogTrack>,
  playHistory: List<PlayEvent>,
  host: String,
  window: ArtistPlayWindow,
  now: Long = System.currentTimeMillis(),
  hostTrackPlays: Map<String, Int> = emptyMap(),
): Map<String, Int> {
  if (window == ArtistPlayWindow.AllTime) return emptyMap()
  val byId = tracks.associateBy { it.id }
  val cutoff = now - (window.days ?: 30L) * 24L * 60L * 60L * 1000L
  val local = HashMap<String, Int>()
  for (event in playHistory) {
    if (event.playedAt < cutoff) continue
    if (event.host != host && event.host != RecentPlayStore.LOCAL_HOST) continue
    if (event.trackId !in byId) continue
    local[event.trackId] = (local[event.trackId] ?: 0) + 1
  }
  val ids = HashSet<String>().apply {
    addAll(local.keys)
    addAll(hostTrackPlays.keys)
  }
  val result = HashMap<String, Int>()
  for (id in ids) {
    if (id !in byId) continue
    val plays = maxOf(local[id] ?: 0, hostTrackPlays[id] ?: 0)
    if (plays > 0) result[id] = plays
  }
  return result
}

/** Albums with the strongest plays in the selected Home ranking window, excluding the highlighted release. */
internal fun popularAlbums(
  tracks: List<CatalogTrack>,
  exclude: List<List<CatalogTrack>> = emptyList(),
  limit: Int = 6,
  playHistory: List<PlayEvent> = emptyList(),
  host: String = "",
  window: ArtistPlayWindow = ArtistPlayWindow.Month,
  now: Long = System.currentTimeMillis(),
  recentTrackPlays: Map<String, Int> = emptyMap(),
): List<List<CatalogTrack>> {
  val excluded = exclude.mapNotNull { it.firstOrNull() }.map(::albumKey).toSet()
  val byId = tracks.associateBy { it.id }
  val recent = HashMap<String, Int>()
  for ((id, plays) in recentTrackPlaysById(
    tracks = tracks,
    playHistory = playHistory,
    host = host,
    window = window,
    now = now,
    hostTrackPlays = recentTrackPlays,
  )) {
    val track = byId[id] ?: continue
    val key = albumKey(track).stableId
    recent[key] = (recent[key] ?: 0) + plays
  }
  return catalogAlbums(tracks)
    .filter { album ->
      val lifetime = album.tracks.sumOf { it.playCount ?: 0 }
      val recentPlays = recent[album.key.stableId] ?: 0
      (lifetime > 0 || recentPlays > 0) && album.key !in excluded
    }
    .sortedWith(
      compareByDescending<CatalogAlbum> { album -> recent[album.key.stableId] ?: 0 }
        .thenByDescending { album -> album.tracks.sumOf { it.playCount ?: 0 } }
        .thenBy { catalogSortKey(it.title) },
    )
    .take(limit)
    .map { it.tracks }
}

internal fun freshnessBadges(track: CatalogTrack, nowMs: Long = System.currentTimeMillis()): List<String> =
  buildList {
    if (isNewReleaseFor(track.releaseDate, track.year, nowMs)) add("NEW RELEASE")
    if (isNewAddition(track.dateAdded, nowMs)) add("RECENTLY ADDED")
  }
