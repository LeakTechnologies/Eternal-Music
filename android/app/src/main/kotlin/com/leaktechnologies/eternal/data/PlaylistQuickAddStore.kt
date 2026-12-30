package com.leaktechnologies.eternal.data

import android.content.Context

/**
 * The playlist most recently written from this phone.
 *
 * This is intentionally a local convenience, not a host modification
 * timestamp. It lets the next song/album menu offer "Add to <playlist>"
 * without asking the desktop to model every playlist edit.
 */
class PlaylistQuickAddStore(context: Context) {
  private val prefs = context.applicationContext
    .getSharedPreferences("playlist-quick-add", Context.MODE_PRIVATE)

  val playlistId: String?
    get() = prefs.getString(KEY_PLAYLIST_ID, null)?.takeIf { it.isNotBlank() }

  fun remember(id: String, name: String) {
    prefs.edit()
      .putString(KEY_PLAYLIST_ID, id)
      .putString(KEY_PLAYLIST_NAME, name)
      .apply()
  }

  private companion object {
    const val KEY_PLAYLIST_ID = "playlist-id"
    const val KEY_PLAYLIST_NAME = "playlist-name"
  }
}
