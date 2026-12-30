package com.leaktechnologies.eternal.wearapp

import android.content.Context
import com.google.android.gms.wearable.MessageClient
import com.google.android.gms.wearable.MessageEvent
import com.google.android.gms.wearable.NodeClient
import com.google.android.gms.wearable.Wearable
import java.io.Closeable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

private const val COMMAND_PATH = "/eternal/watch/command"
private const val STATE_PATH = "/eternal/watch/state"
private const val BROWSE_PATH = "/eternal/watch/browse"
private const val REQUEST_STATE = "request_state"
private const val REQUEST_BROWSE = "request_browse"
private const val PLAY_PAUSE = "play_pause"
private const val PREVIOUS = "previous"
private const val NEXT = "next"
private const val PLAY_TRACK = "play_track"
private const val PLAY_SECTION = "play_section"
private const val TOGGLE_SHUFFLE = "toggle_shuffle"
private const val CYCLE_REPEAT = "cycle_repeat"

@Serializable
private data class WatchCommand(
  val type: String,
  val id: String = "",
  val section: String = "",
)

@Serializable
data class WatchState(
  val connected: Boolean = false,
  val title: String = "",
  val artist: String = "",
  val album: String = "",
  val artistId: String = "",
  val albumId: String = "",
  val isPlaying: Boolean = false,
  val shuffleOn: Boolean = false,
  val repeatMode: String = "off",
  val positionMs: Long = 0,
  val durationMs: Long = 0,
  val hasPrevious: Boolean = false,
  val hasNext: Boolean = false,
  val markPrimary: String = "#00A88F",
  val markInk: String = "#0B1F1C",
  val markBackground: String = "#F4F7F5",
)

@Serializable
data class WatchBrowseItem(
  val id: String,
  val label: String,
  val subtitle: String = "",
  /** section, track, play_section, artist, album or playlist */
  val kind: String,
  /** Base64 JPEG thumbnail supplied by the phone bridge; never a host URL. */
  val artwork: String = "",
)

@Serializable
data class WatchBrowsePage(
  val section: String = "root",
  val title: String = "Library",
  val items: List<WatchBrowseItem> = emptyList(),
  val artwork: String = "",
)

class WearRemoteClient(context: Context) : Closeable {
  private val appContext = context.applicationContext
  private val json = Json { ignoreUnknownKeys = true }
  private val messages = Wearable.getMessageClient(appContext)
  private val nodes = Wearable.getNodeClient(appContext)
  private var nodeId: String? = null
  private val _state = MutableStateFlow(WatchState())
  val state: StateFlow<WatchState> = _state
  private val _browse = MutableStateFlow<WatchBrowsePage?>(null)
  val browse: StateFlow<WatchBrowsePage?> = _browse

  private val listener = MessageClient.OnMessageReceivedListener { event: MessageEvent ->
    when (event.path) {
      STATE_PATH -> runCatching {
        json.decodeFromString<WatchState>(event.data.decodeToString())
      }.getOrNull()?.let { _state.value = it }
      BROWSE_PATH -> runCatching {
        json.decodeFromString<WatchBrowsePage>(event.data.decodeToString())
      }.getOrNull()?.let { _browse.value = it }
    }
  }

  init {
    messages.addListener(listener)
    refreshNode()
  }

  fun requestState() = withNode { send(it, REQUEST_STATE) }

  fun requestBrowse(section: String) = withNode { send(it, REQUEST_BROWSE, section = section) }

  fun playPause() = withNode { send(it, PLAY_PAUSE) }

  fun previous() = withNode { send(it, PREVIOUS) }

  fun next() = withNode { send(it, NEXT) }

  fun toggleShuffle() = withNode { send(it, TOGGLE_SHUFFLE) }

  fun cycleRepeat() = withNode { send(it, CYCLE_REPEAT) }

  fun playTrack(id: String, section: String) =
    withNode { send(it, PLAY_TRACK, id = id, section = section) }

  fun playSection(section: String) =
    withNode { send(it, PLAY_SECTION, section = section) }

  private fun send(node: String, type: String, id: String = "", section: String = "") {
    val payload = json.encodeToString(
      WatchCommand.serializer(),
      WatchCommand(type, id, section),
    ).encodeToByteArray()
    messages.sendMessage(node, COMMAND_PATH, payload)
  }

  private fun withNode(block: (String) -> Unit) {
    nodeId?.let(block) ?: refreshNode { block(it) }
  }

  private fun refreshNode(onReady: ((String) -> Unit)? = null) {
    nodes.connectedNodes.addOnSuccessListener { connected ->
      val node = connected.firstOrNull { it.isNearby } ?: connected.firstOrNull()
      nodeId = node?.id
      node?.id?.let { onReady?.invoke(it) }
    }
  }

  override fun close() {
    messages.removeListener(listener)
  }
}
