package com.leaktechnologies.eternal.playback

import androidx.car.app.CarContext
import android.util.Log
import androidx.car.app.Screen
import androidx.car.app.ScreenManager
import androidx.car.app.model.Action
import androidx.car.app.model.CarColor
import androidx.car.app.model.CarIcon
import androidx.car.app.model.GridItem
import androidx.car.app.model.GridSection
import androidx.car.app.model.Header
import androidx.car.app.model.ItemList
import androidx.car.app.model.ListTemplate
import androidx.car.app.model.Row
import androidx.car.app.model.SectionedItemTemplate
import androidx.car.app.model.Tab
import androidx.car.app.model.TabContents
import androidx.car.app.model.TabTemplate
import androidx.car.app.model.Template
import androidx.car.app.media.model.MediaPlaybackTemplate
import androidx.core.graphics.drawable.IconCompat
import com.leaktechnologies.eternal.R
import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.ui.main.CatalogAlbum
import com.leaktechnologies.eternal.ui.main.CatalogArtist
import com.leaktechnologies.eternal.ui.main.displayArtist
import java.util.Locale

private const val TAB_ALBUMS = "albums"
private const val TAB_ARTISTS = "artists"
private const val TAB_PLAYLISTS = "playlists"
private const val TAB_MORE = "more"
private const val GRID_LIMIT = 24
private val EternalCarAccent = CarColor.createCustom(0xFF00796B.toInt(), 0xFF4DE8D0.toInt())

internal class CarLibraryScreen(
  carContext: CarContext,
  private val library: CarMediaLibrary,
  private val playback: CarPlayback,
  private val artwork: CarArtworkLoader,
) : Screen(carContext) {
  private var activeTab = TAB_ALBUMS

  override fun onGetTemplate(): Template {
    Log.i("EternalCar", "Car App Library template requested: $activeTab")
    val callback = object : TabTemplate.TabCallback {
      override fun onTabSelected(tabContentId: String) {
        if (tabContentId != activeTab) {
          activeTab = tabContentId
          invalidate()
        }
      }
    }
    val content = when (activeTab) {
      TAB_ARTISTS -> artistsTemplate()
      TAB_PLAYLISTS -> playlistsTemplate()
      TAB_MORE -> moreTemplate()
      else -> albumsTemplate()
    }
    return TabTemplate.Builder(callback)
      .setHeaderAction(Action.APP_ICON)
      .setActiveTabContentId(activeTab)
      .addTab(tab("Albums", R.drawable.ic_car_albums, TAB_ALBUMS))
      .addTab(tab("Artists", R.drawable.ic_car_artists, TAB_ARTISTS))
      .addTab(tab("Playlists", R.drawable.ic_car_playlists, TAB_PLAYLISTS))
      .addTab(tab("More", R.drawable.ic_car_more, TAB_MORE))
      .setTabContents(TabContents.Builder(content).build())
      .build()
  }

  private fun albumsTemplate(): Template {
    val albums = library.albums().take(GRID_LIMIT)
    if (albums.isEmpty()) return emptyTemplate("No albums")
    val section = GridSection.Builder()
      .setTitle("Albums")
      .setItemSize(GridSection.ITEM_SIZE_MEDIUM)
    albums.forEach { album ->
      val cover = album.tracks.firstOrNull()
      val icon = cover?.let { artwork.icon(it, 320) { invalidate() } }
      val item = GridItem.Builder()
        .setTitle(album.title)
        .setText(album.artist)
        .apply { if (icon != null) setImage(icon) }
        .setOnClickListener { push(CarAlbumScreen(carContext, library, playback, artwork, album)) }
        .build()
      section.addItem(item)
    }
    return SectionedItemTemplate.Builder().addSection(section.build()).build()
  }

  private fun artistsTemplate(): Template {
    val artists = library.artists().take(GRID_LIMIT)
    if (artists.isEmpty()) return emptyTemplate("No artists")
    val section = GridSection.Builder()
      .setTitle("Artists")
      .setItemSize(GridSection.ITEM_SIZE_MEDIUM)
      .setItemImageShape(GridSection.ITEM_IMAGE_SHAPE_CIRCLE)
    artists.forEach { artist ->
      val cover = artist.tracks.firstOrNull()
      val icon = cover?.let { artwork.icon(it, 256) { invalidate() } }
      val item = GridItem.Builder()
        .setTitle(artist.name)
        .apply { if (icon != null) setImage(icon) }
        .setOnClickListener {
          push(CarArtistScreen(carContext, library, playback, artwork, artist))
        }
        .build()
      section.addItem(item)
    }
    return SectionedItemTemplate.Builder().addSection(section.build()).build()
  }

  private fun playlistsTemplate(): Template {
    val playlists = library.playlists().take(GRID_LIMIT)
    if (playlists.isEmpty()) return emptyTemplate("No playlists")
    val section = GridSection.Builder()
      .setTitle("Playlists")
      .setItemSize(GridSection.ITEM_SIZE_MEDIUM)
    playlists.forEach { playlist ->
      val cover = library.playlistTracks(playlist).firstOrNull()
      val icon = cover?.let { artwork.icon(it, 320) { invalidate() } }
      val item = GridItem.Builder()
        .setTitle(playlist.name)
        .setText(trackCount(playlist.trackIds.size))
        .apply { if (icon != null) setImage(icon) }
        .setOnClickListener {
          push(CarPlaylistScreen(carContext, library, playback, artwork, playlist))
        }
        .build()
      section.addItem(item)
    }
    return SectionedItemTemplate.Builder().addSection(section.build()).build()
  }

  private fun moreTemplate(): Template {
    val items = ItemList.Builder()
      .addItem(
        Row.Builder()
          .setTitle("Songs")
          .addText(trackCount(library.songs().size))
          .setOnClickListener {
            push(CarTrackListScreen(carContext, library, playback, artwork, "Songs", library.songs()))
          }
          .build()
      )
      .addItem(
        Row.Builder()
          .setTitle("Recently played")
          .addText(trackCount(library.recentlyPlayed().size))
          .setOnClickListener {
            push(
              CarTrackListScreen(
                carContext,
                library,
                playback,
                artwork,
                "Recently played",
                library.recentlyPlayed(),
              )
            )
          }
          .build()
      )
      .addItem(
        Row.Builder()
          .setTitle("Now playing")
          .setOnClickListener { push(CarPlaybackScreen(carContext)) }
          .build()
      )
    return ListTemplate.Builder()
      .setTitle("More")
      .setHeaderAction(Action.APP_ICON)
      .setSingleList(items.build())
      .build()
  }

  private fun tab(title: String, icon: Int, contentId: String): Tab =
    Tab.Builder()
      .setTitle(title)
      .setContentId(contentId)
      .setIcon(CarIcon.Builder(IconCompat.createWithResource(carContext, icon)).setTint(EternalCarAccent).build())
      .build()

  private fun emptyTemplate(message: String): Template =
    ListTemplate.Builder()
      .setTitle("Eternal")
      .setHeaderAction(Action.APP_ICON)
      .setSingleList(ItemList.Builder().addItem(Row.Builder().setTitle(message).build()).build())
      .build()

  private fun push(screen: Screen) {
    carContext.getCarService(ScreenManager::class.java).push(screen)
  }
}

internal class CarArtistScreen(
  carContext: CarContext,
  private val library: CarMediaLibrary,
  private val playback: CarPlayback,
  private val artwork: CarArtworkLoader,
  private val artist: CatalogArtist,
) : Screen(carContext) {
  override fun onGetTemplate(): Template {
    val albums = library.artistAlbums(artist).take(GRID_LIMIT)
    val section = GridSection.Builder()
      .setTitle("${trackCount(albums.size, "album")} \u00b7 ${trackCount(artist.tracks.size)}")
      .setItemSize(GridSection.ITEM_SIZE_MEDIUM)
    if (artist.tracks.isNotEmpty()) {
      val cover = artist.tracks.firstOrNull()
      val icon = cover?.let { artwork.icon(it, 320) { invalidate() } }
      section.addItem(
        GridItem.Builder()
          .setTitle("Play all")
          .setText(trackCount(artist.tracks.size))
          .apply { if (icon != null) setImage(icon) }
          .setOnClickListener {
            playback.play(library.playableTracks(artist.tracks), 0)
          }
          .build()
      )
    }
    albums.forEach { album ->
      val cover = album.tracks.firstOrNull()
      val icon = cover?.let { artwork.icon(it, 320) { invalidate() } }
      section.addItem(
        GridItem.Builder()
          .setTitle(album.title)
          .setText(album.artist)
          .apply { if (icon != null) setImage(icon) }
          .setOnClickListener {
            carContext.getCarService(ScreenManager::class.java)
              .push(CarAlbumScreen(carContext, library, playback, artwork, album))
          }
          .build()
      )
    }
    return SectionedItemTemplate.Builder()
      .setHeader(
        Header.Builder()
          .setTitle(artist.name)
          .setStartHeaderAction(Action.BACK)
          .build()
      )
      .addSection(section.build())
      .build()
  }
}

internal class CarAlbumScreen(
  carContext: CarContext,
  private val library: CarMediaLibrary,
  private val playback: CarPlayback,
  private val artwork: CarArtworkLoader,
  private val album: CatalogAlbum,
) : Screen(carContext) {
  override fun onGetTemplate(): Template =
    CarTrackListScreen.template(
      title = album.title,
      tracks = library.albumTracks(album),
      library = library,
      playback = playback,
      artwork = artwork,
      onArtworkReady = { invalidate() },
      playAllTitle = "Play album",
      playAllDetail = albumProfile(album),
    )
}

internal class CarPlaylistScreen(
  carContext: CarContext,
  private val library: CarMediaLibrary,
  private val playback: CarPlayback,
  private val artwork: CarArtworkLoader,
  private val playlist: CatalogPlaylist,
) : Screen(carContext) {
  override fun onGetTemplate(): Template {
    val tracks = library.playlistTracks(playlist)
    return CarTrackListScreen.template(
      title = playlist.name,
      tracks = tracks,
      library = library,
      playback = playback,
      artwork = artwork,
      onArtworkReady = { invalidate() },
      playAllTitle = "Play playlist",
      playAllDetail = trackCount(tracks.size),
    )
  }
}

internal class CarTrackListScreen(
  carContext: CarContext,
  private val library: CarMediaLibrary,
  private val playback: CarPlayback,
  private val artwork: CarArtworkLoader,
  private val title: String,
  private val tracks: List<com.leaktechnologies.eternal.data.CatalogTrack>,
) : Screen(carContext) {
  override fun onGetTemplate(): Template =
    template(
      title = title,
      tracks = tracks,
      library = library,
      playback = playback,
      artwork = artwork,
      onArtworkReady = { invalidate() },
      playAllTitle = "Play all",
      playAllDetail = trackCount(tracks.size),
    )

  companion object {
    fun template(
      title: String,
      tracks: List<com.leaktechnologies.eternal.data.CatalogTrack>,
      library: CarMediaLibrary,
      playback: CarPlayback,
      artwork: CarArtworkLoader,
      onArtworkReady: () -> Unit,
      playAllTitle: String? = null,
      playAllDetail: String? = null,
    ): Template {
      val items = ItemList.Builder()
      // A container is browsable-only in the legacy tree, so the collection
      // screen carries the explicit way to start it.
      if (playAllTitle != null && tracks.isNotEmpty()) {
        val row = Row.Builder().setTitle(playAllTitle)
        if (playAllDetail != null) row.addText(playAllDetail)
        tracks.firstOrNull()?.let { cover ->
          artwork.icon(cover, 160, onArtworkReady)?.let(row::setImage)
        }
        row.setOnClickListener { playback.play(library.playableTracks(tracks), 0) }
        items.addItem(row.build())
      }
      tracks.forEachIndexed { index, track ->
        val row = Row.Builder()
          .setTitle(track.title)
          .addText(displayArtist(track))
          .addText(formatDuration(track.durationMs ?: 0L))
        val icon = artwork.icon(track, 160, onArtworkReady)
        if (icon != null) row.setImage(icon)
        row.setOnClickListener {
          playback.play(library.playableTracks(tracks), index)
        }
        items.addItem(row.build())
      }
      if (tracks.isEmpty()) {
        items.addItem(Row.Builder().setTitle("No tracks").build())
      }
      return ListTemplate.Builder()
        .setTitle(title)
        .setHeaderAction(Action.BACK)
        .setSingleList(items.build())
        .build()
    }
  }
}

internal class CarPlaybackScreen(carContext: CarContext) : Screen(carContext) {
  override fun onGetTemplate(): Template =
    MediaPlaybackTemplate.Builder()
      .setHeader(
        Header.Builder()
          .setTitle("Now playing")
          .setStartHeaderAction(Action.BACK)
          .build()
      )
      .build()
}

private fun albumProfile(album: CatalogAlbum): String = buildList {
  album.artist.takeIf { it.isNotBlank() }?.let(::add)
  album.year?.takeIf { it > 0 }?.let { add(it.toString()) }
  add(trackCount(album.tracks.size))
}.joinToString(" \u00b7 ")

private fun trackCount(value: Int, singular: String = "song"): String =
  if (value == 1) "1 $singular" else "$value ${singular}s"

private fun formatDuration(durationMs: Long): String {
  if (durationMs <= 0) return ""
  val totalSeconds = durationMs / 1000
  val minutes = totalSeconds / 60
  val seconds = totalSeconds % 60
  return String.format(Locale.US, "%d:%02d", minutes, seconds)
}
