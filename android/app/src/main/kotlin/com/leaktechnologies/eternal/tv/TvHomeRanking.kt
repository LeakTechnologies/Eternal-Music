package com.leaktechnologies.eternal.tv

import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.ui.main.CatalogAlbum
import com.leaktechnologies.eternal.ui.main.CatalogArtist
import com.leaktechnologies.eternal.ui.main.catalogSortKey

internal const val TV_HOME_SHELF_LIMIT = 12

/** Rank played tracks by the Home window, with lifetime plays as tie-break. */
internal fun rankTvTracksByPlays(
  tracks: Collection<CatalogTrack>,
  recentByTrack: Map<String, Int>,
  limit: Int? = TV_HOME_SHELF_LIMIT,
): List<CatalogTrack> {
  val ranked = tracks
    .mapNotNull { track ->
      val recent = recentByTrack[track.id] ?: 0
      val lifetime = track.playCount ?: 0
      if (recent <= 0 && lifetime <= 0) null
      else Triple(track, recent, lifetime)
    }
    .sortedWith(
      compareByDescending<Triple<CatalogTrack, Int, Int>> { it.second }
        .thenByDescending { it.third }
        .thenBy { catalogSortKey(it.first.title) }
        .thenBy { catalogSortKey(it.first.artist) },
    )
    .map { it.first }
  return if (limit != null) ranked.take(limit) else ranked
}

internal fun rankTvArtistsByPlays(
  artists: Collection<CatalogArtist>,
  recentByTrack: Map<String, Int>,
  limit: Int? = TV_HOME_SHELF_LIMIT,
): List<CatalogArtist> {
  val ranked = artists.sortedWith(
    compareByDescending<CatalogArtist> { artist ->
      artist.tracks.sumOf { recentByTrack[it.id] ?: 0 }
    }
      .thenByDescending { artist -> artist.tracks.sumOf { it.playCount ?: 0 } }
      .thenBy { catalogSortKey(it.name) },
  )
  return if (limit != null) ranked.take(limit) else ranked
}

internal fun rankTvAlbumsByPlays(
  albums: Collection<CatalogAlbum>,
  recentByTrack: Map<String, Int>,
  limit: Int? = TV_HOME_SHELF_LIMIT,
): List<CatalogAlbum> {
  val ranked = albums.sortedWith(
    compareByDescending<CatalogAlbum> { album ->
      album.tracks.sumOf { recentByTrack[it.id] ?: 0 }
    }
      .thenByDescending { album -> album.tracks.sumOf { it.playCount ?: 0 } }
      .thenBy { catalogSortKey(it.title) },
  )
  return if (limit != null) ranked.take(limit) else ranked
}
