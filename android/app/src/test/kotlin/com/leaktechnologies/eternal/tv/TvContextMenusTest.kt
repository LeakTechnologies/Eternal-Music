package com.leaktechnologies.eternal.tv

import com.leaktechnologies.eternal.data.CatalogPlaylist
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.ui.main.catalogAlbums
import com.leaktechnologies.eternal.ui.main.catalogArtists
import org.junit.Assert.assertEquals
import org.junit.Test

class TvContextMenusTest {
  private class Recorder {
    var opened: TvContextSpec? = null
    val calls = mutableListOf<String>()
    val actions = TvContextMenuActions(
      open = { opened = it },
      play = { track, queue, shuffle -> calls += "play:${track.id}:${queue.size}:$shuffle" },
      playNext = { calls += "next:${it.id}" },
      addToQueue = { tracks -> calls += "queue:${tracks.joinToString(",") { it.id }}" },
      openArtist = { calls += "artist:$it" },
      openAlbumForTrack = { calls += "album:${it.id}" },
      saveToPlaylist = { tracks -> calls += "save:${tracks.joinToString(",") { it.id }}" },
      createPlaylist = { tracks -> calls += "create:${tracks.joinToString(",") { it.id }}" },
      addSongsToPlaylist = { playlist, tracks ->
        calls += "addSongs:${playlist.id}:${tracks.joinToString(",") { it.id }}"
      },
      setArtistHidden = { name, hidden -> calls += "hide:$name:$hidden" },
    )

    fun spec(): TvContextSpec = requireNotNull(opened)
    fun click(label: String) {
      spec().actions.first { it.label == label }.onClick()
    }
  }

  private val saki = CatalogTrack(
    id = "1872",
    title = "Saki",
    artist = "LE SSERAFIM",
    album = "HOT",
    albumArtist = "LE SSERAFIM",
  )

  @Test
  fun trackMenuOffersPlaybackPlaylistAndNavigationActions() {
    val recorder = Recorder()
    showTvTrackMenu(recorder.actions, saki, listOf(saki))
    val spec = recorder.spec()
    assertEquals("Saki", spec.title)
    assertEquals("LE SSERAFIM \u00b7 HOT", spec.subtitle)
    assertEquals(
      listOf(
        "Play",
        "Play next",
        "Add to queue",
        "Save to playlist\u2026",
        "New playlist\u2026",
        "Go to LE SSERAFIM",
        "Go to HOT",
      ),
      spec.actions.map { it.label },
    )
    recorder.click("Play")
    recorder.click("Play next")
    recorder.click("Add to queue")
    recorder.click("Save to playlist\u2026")
    recorder.click("New playlist\u2026")
    recorder.click("Go to LE SSERAFIM")
    recorder.click("Go to HOT")
    assertEquals(
      listOf(
        "play:1872:1:false",
        "next:1872",
        "queue:1872",
        "save:1872",
        "create:1872",
        "artist:LE SSERAFIM",
        "album:1872",
      ),
      recorder.calls,
    )
  }

  @Test
  fun trackMenuSplitsEveryCreditedArtist() {
    val duet = CatalogTrack(
      id = "duet",
      title = "Duet",
      artist = "Alpha; Beta",
      album = "Together",
      albumArtist = "Alpha; Beta",
    )
    val recorder = Recorder()
    showTvTrackMenu(recorder.actions, duet, listOf(duet))
    assertEquals(
      listOf("Go to Alpha", "Go to Beta", "Go to Together"),
      recorder.spec().actions.map { it.label }.filter { it.startsWith("Go to ") },
    )
  }

  @Test
  fun albumMenuMirrorsSharedPlaybackQueuePlaylistAndArtistActions() {
    val album = catalogAlbums(listOf(saki)).single()
    val recorder = Recorder()
    showTvAlbumMenu(recorder.actions, album)
    assertEquals(
      listOf(
        "Play album",
        "Shuffle album",
        "Add album to queue",
        "Save to playlist\u2026",
        "New playlist\u2026",
        "Go to LE SSERAFIM",
      ),
      recorder.spec().actions.map { it.label },
    )
    recorder.click("Play album")
    recorder.click("Shuffle album")
    recorder.click("Add album to queue")
    recorder.click("Save to playlist\u2026")
    recorder.click("New playlist\u2026")
    recorder.click("Go to LE SSERAFIM")
    assertEquals(
      listOf(
        "play:1872:1:false",
        "play:1872:1:true",
        "queue:1872",
        "save:1872",
        "create:1872",
        "artist:LE SSERAFIM",
      ),
      recorder.calls,
    )
  }

  @Test
  fun artistMenuMirrorsSharedPlaybackQueuePlaylistAndHideActions() {
    val artist = catalogArtists(listOf(saki)).single()
    val recorder = Recorder()
    showTvArtistMenu(recorder.actions, artist)
    assertEquals("1 album \u00b7 1 song", recorder.spec().subtitle)
    assertEquals(
      listOf(
        "Play artist",
        "Shuffle artist",
        "Add artist to queue",
        "Save to playlist\u2026",
        "New playlist\u2026",
        "Hide from artist list",
      ),
      recorder.spec().actions.map { it.label },
    )
    recorder.click("Add artist to queue")
    recorder.click("Hide from artist list")
    assertEquals(listOf("queue:1872", "hide:LE SSERAFIM:true"), recorder.calls)
  }

  @Test
  fun playlistMenuOffersQueueAndAddSongsOnlyForEditablePlaylists() {
    val playlist = CatalogPlaylist(
      id = "p1",
      name = "Road trip",
      trackIds = listOf("1872"),
      pinned = true,
    )
    val recorder = Recorder()
    showTvPlaylistMenu(recorder.actions, playlist, listOf(saki))
    assertEquals(
      "1 song \u00b7 Pinned \u00b7 Playlist",
      recorder.spec().subtitle,
    )
    assertEquals(
      listOf("Play playlist", "Shuffle playlist", "Add to queue", "Add songs"),
      recorder.spec().actions.map { it.label },
    )
    recorder.click("Add songs")
    assertEquals(listOf("addSongs:p1:1872"), recorder.calls)

    val smart = Recorder()
    showTvPlaylistMenu(smart.actions, playlist.copy(smart = true), listOf(saki))
    assertEquals(
      listOf("Play playlist", "Shuffle playlist", "Add to queue"),
      smart.spec().actions.map { it.label },
    )
  }

  @Test
  fun queueMenuMatchesPhoneQueueActionsByPosition() {
    val middle = mutableListOf<String>()
    val middleSpec = buildTvQueueContextSpec(
      title = "Saki",
      subtitle = "LE SSERAFIM",
      index = 1,
      currentIndex = 0,
      count = 3,
      onPlayNow = { middle += "play" },
      onMoveUp = { middle += "up" },
      onMoveDown = { middle += "down" },
      onRemove = { middle += "remove" },
    )
    assertEquals(
      listOf("Play now", "Move up", "Move down", "Remove from queue"),
      middleSpec.actions.map { it.label },
    )
    middleSpec.actions.forEach { it.onClick() }
    assertEquals(listOf("play", "up", "down", "remove"), middle)

    val current = buildTvQueueContextSpec(
      title = "Saki",
      subtitle = "",
      index = 0,
      currentIndex = 0,
      count = 3,
      onPlayNow = {},
      onMoveUp = {},
      onMoveDown = {},
      onRemove = {},
    )
    assertEquals(listOf("Play now"), current.actions.map { it.label })

    val top = buildTvQueueContextSpec(
      title = "Saki",
      subtitle = "",
      index = 0,
      currentIndex = 2,
      count = 3,
      onPlayNow = {},
      onMoveUp = {},
      onMoveDown = {},
      onRemove = {},
    )
    assertEquals(
      listOf("Play now", "Move down", "Remove from queue"),
      top.actions.map { it.label },
    )
  }
}
