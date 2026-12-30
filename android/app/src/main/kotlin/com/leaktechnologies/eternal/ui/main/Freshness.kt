package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.PlayEvent
import com.leaktechnologies.eternal.data.RecentPlayStore
import java.time.Instant
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneOffset

const val NEW_ADDITION_DAYS = 14L
const val NEW_RELEASE_MONTHS = 3L

private fun parseTimeMs(value: String?): Long? {
  if (value.isNullOrBlank()) return null
  return runCatching { Instant.parse(value.trim()).toEpochMilli() }
    .recoverCatching { OffsetDateTime.parse(value.trim()).toInstant().toEpochMilli() }
    .getOrNull()
}

private fun parseFullDate(value: String?): LocalDate? {
  if (value.isNullOrBlank()) return null
  val trimmed = value.trim()
  if (!Regex("\\d{4}-\\d{2}-\\d{2}").matches(trimmed)) return null
  return runCatching { LocalDate.parse(trimmed) }.getOrNull()
}

internal fun isNewAddition(dateAdded: String?, nowMs: Long = System.currentTimeMillis()): Boolean {
  val added = parseTimeMs(dateAdded) ?: return false
  val span = NEW_ADDITION_DAYS * 86_400_000L
  return added >= nowMs - span && added <= nowMs
}

internal fun isNewRelease(releaseDate: String?, nowMs: Long = System.currentTimeMillis()): Boolean {
  val released = parseFullDate(releaseDate) ?: return false
  val today = Instant.ofEpochMilli(nowMs).atZone(ZoneOffset.UTC).toLocalDate()
  val cutoff = today.minusMonths(NEW_RELEASE_MONTHS)
  return !released.isBefore(cutoff) && !released.isAfter(today)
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
  tracks.any { isNewRelease(it.releaseDate, nowMs) }

/** Album-level freshness tags shown on album cards and album detail headers. */
internal fun albumFreshnessBadges(
  tracks: List<CatalogTrack>,
  nowMs: Long = System.currentTimeMillis(),
): List<String> = buildList {
  if (albumIsNewRelease(tracks, nowMs)) add("NEW RELEASE")
  if (isNewAddition(newestDateAdded(tracks), nowMs)) add("RECENTLY ADDED")
}

/** The single timed New Release highlight shown on Home; newest addition wins. */
internal fun newReleaseHighlightAlbum(
  tracks: List<CatalogTrack>,
  nowMs: Long = System.currentTimeMillis(),
): List<CatalogTrack>? =
  catalogAlbums(tracks)
    .filter {
      albumIsNewRelease(it.tracks, nowMs) &&
        isNewAddition(newestDateAdded(it.tracks), nowMs)
    }
    .maxByOrNull { parseTimeMs(newestDateAdded(it.tracks)) ?: Long.MIN_VALUE }
    ?.tracks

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
  exclude: List<CatalogTrack>? = null,
  limit: Int = 6,
  playHistory: List<PlayEvent> = emptyList(),
  host: String = "",
  window: ArtistPlayWindow = ArtistPlayWindow.Month,
  now: Long = System.currentTimeMillis(),
  recentTrackPlays: Map<String, Int> = emptyMap(),
): List<List<CatalogTrack>> {
  val excluded = exclude?.firstOrNull()?.let(::albumKey)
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
      (lifetime > 0 || recentPlays > 0) && album.key != excluded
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
    if (isNewRelease(track.releaseDate, nowMs)) add("NEW RELEASE")
    if (isNewAddition(track.dateAdded, nowMs)) add("RECENTLY ADDED")
  }
