package com.leaktechnologies.eternal.playback

import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.okhttp.OkHttpDataSource
import com.leaktechnologies.eternal.data.ConnectionStore
import com.leaktechnologies.eternal.data.HostRouteKind
import com.leaktechnologies.eternal.data.SyncClient
import com.leaktechnologies.eternal.data.isTrustedRoute
import com.leaktechnologies.eternal.data.orderedMediaRoutes
import com.leaktechnologies.eternal.data.routeKind
import java.io.IOException

/**
 * Media3 data source that resolves every stream open against the current route
 * order instead of the host that happened to be active when the queue was built.
 *
 * A read failure closes the current response. ExoPlayer retries the same media
 * item at its current position, which calls `open` again and tries the next
 * pinned route. The queue and playback position are therefore preserved while
 * the network path changes.
 */
@OptIn(UnstableApi::class)
internal class RouteAwareDataSource(
  private val store: ConnectionStore,
) : DataSource {
  private var current: DataSource? = null
  private val listeners = mutableListOf<TransferListener>()

  override fun addTransferListener(transferListener: TransferListener) {
    listeners += transferListener
    current?.addTransferListener(transferListener)
  }

  override fun open(dataSpec: DataSpec): Long {
    close()
    val session = store.load() ?: throw IOException("No paired desktop is available.")
    val routes = orderedMediaRoutes(
      session
        .candidates()
        .filter { isTrustedRoute(it, session.tlsPin) }
        .filter { routeKind(it) != HostRouteKind.Tailnet || store.hasVpnTransport() },
    )
    if (routes.isEmpty()) {
      throw IOException("No trusted desktop route is available.")
    }

    val sync = SyncClient().apply { trust(session.tlsPin) }
    val headers =
      if (session.token.isBlank()) emptyMap()
      else mapOf("Authorization" to "Bearer ${session.token}")
    var lastError: IOException? = null

    for (route in routes) {
      val source =
        OkHttpDataSource.Factory(sync.httpClient())
          .setDefaultRequestProperties(headers)
          .createDataSource()
      listeners.forEach(source::addTransferListener)
      val rewritten = dataSpec.buildUpon().setUri(rewrite(route, dataSpec.uri)).build()
      try {
        val length = source.open(rewritten)
        current = source
        store.rememberGood(route)
        return length
      } catch (error: IOException) {
        source.close()
        lastError = error
      }
    }
    throw lastError ?: IOException("Every desktop route failed.")
  }

  override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
    current?.read(buffer, offset, length) ?: -1

  override fun getUri(): Uri? = current?.uri

  override fun close() {
    current?.close()
    current = null
  }

  private fun rewrite(route: String, original: Uri): Uri =
    Uri.parse(route)
      .buildUpon()
      .encodedPath(original.encodedPath)
      .encodedQuery(original.encodedQuery)
      .build()
}

@OptIn(UnstableApi::class)
internal class RouteAwareDataSourceFactory(
  private val store: ConnectionStore,
) : DataSource.Factory {
  override fun createDataSource(): DataSource = RouteAwareDataSource(store)
}
