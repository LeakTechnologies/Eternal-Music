package com.leaktechnologies.eternal.data

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.content.FileProvider
import com.leaktechnologies.eternal.BuildConfig
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject

sealed interface UpdateResult {
  data object UpToDate : UpdateResult

  data class Ready(val uri: Uri) : UpdateResult

  data class Failed(val message: String) : UpdateResult
}

internal fun isNewerBuild(remoteVersionCode: Long, installedVersionCode: Long): Boolean =
  remoteVersionCode > installedVersionCode

/** Download the host's APK and hand a newer build to Android's installer. */
class AppUpdater(private val context: Context) {
  private val sync = SyncClient { ConnectionStore(context).load()?.tlsPin }

  private fun http(): OkHttpClient =
    sync.httpClient()
      .newBuilder()
      .followRedirects(false)
      .followSslRedirects(false)
      .connectTimeout(10, TimeUnit.SECONDS)
      .readTimeout(180, TimeUnit.SECONDS)
      .build()

  /**
   * Ask for the host's advertised package version before downloading it. A host
   * that predates the version endpoint falls back to the original package
   * request, so an old pairing can still update.
   */
  suspend fun check(host: String, fallbackToDownload: Boolean = true): UpdateResult {
    val remote = withContext(Dispatchers.IO) { advertisedVersion(host) }
    if (remote == null) {
      return if (fallbackToDownload) download(host)
      else UpdateResult.Failed("The desktop did not advertise an update version.")
    }
    if (!isNewerBuild(remote, BuildConfig.VERSION_CODE.toLong())) return UpdateResult.UpToDate
    return download(host)
  }

  private fun request(url: String): Request {
    val token = ConnectionStore(context).load()?.token.orEmpty()
    return Request.Builder()
      .url(url)
      .get()
      .apply {
        if (token.isNotBlank()) header("Authorization", "Bearer $token")
      }
      .build()
  }

  private fun advertisedVersion(host: String): Long? = runCatching {
    val base = sync.normalize(host)
    val request = request("$base/api/v1/app/android.version")
    http().newCall(request).execute().use { response ->
      if (!response.isSuccessful) return@use null
      val json = JSONObject(response.body?.string() ?: return@use null)
      if (!json.optBoolean("available", false)) return@use null
      json.optLong("version_code", 0L).takeIf { it > 0L }
    }
  }.getOrNull()

  suspend fun download(host: String): UpdateResult = withContext(Dispatchers.IO) {
    runCatching {
        val base = sync.normalize(host)
        val request = request("$base/api/v1/app/android.apk")
        val directory = File(context.cacheDir, "updates").apply { mkdirs() }
        val apk = File(directory, "eternal-update.apk")
        if (apk.exists()) apk.delete()
        http().newCall(request).execute().use { response ->
          if (!response.isSuccessful) return@withContext UpdateResult.Failed(
            "The desktop returned ${response.code} for the update."
          )
          val body = response.body ?: return@withContext UpdateResult.Failed("The update download was empty.")
          apk.outputStream().use { output -> body.byteStream().copyTo(output) }
        }
        val pm = context.packageManager
        val flags = if (Build.VERSION.SDK_INT >= 28) {
          PackageManager.GET_SIGNING_CERTIFICATES
        } else {
          @Suppress("DEPRECATION")
          PackageManager.GET_SIGNATURES
        }
        val archive = pm.getPackageArchiveInfo(apk.absolutePath, flags)
          ?: return@withContext reject(apk, "The downloaded file is not an installable package.")
        if (archive.packageName != context.packageName) {
          return@withContext reject(apk, "The downloaded package is not Eternal.")
        }
        val installed = pm.getPackageInfo(context.packageName, flags)
        val archiveSigners = signingDigests(archive)
        if (archiveSigners.isEmpty() || archiveSigners != signingDigests(installed)) {
          return@withContext reject(apk, "The downloaded package is not signed by this Eternal build.")
        }
        val downloadedCode =
          if (Build.VERSION.SDK_INT >= 28) archive.longVersionCode else archive.versionCode.toLong()
        if (!isNewerBuild(downloadedCode, BuildConfig.VERSION_CODE.toLong())) {
          apk.delete()
          return@withContext UpdateResult.UpToDate
        }
        val uri = FileProvider.getUriForFile(
          context,
          "${context.packageName}.fileprovider",
          apk,
        )
        UpdateResult.Ready(uri)
      }
      .getOrElse { UpdateResult.Failed(it.message ?: "The update could not be downloaded.") }
  }

  private fun reject(apk: File, message: String): UpdateResult {
    apk.delete()
    return UpdateResult.Failed(message)
  }

  private fun signingDigests(info: PackageInfo): Set<String> {
    val signatures = if (Build.VERSION.SDK_INT >= 28) {
      info.signingInfo?.apkContentsSigners
    } else {
      @Suppress("DEPRECATION")
      info.signatures
    }
    return signatures
      ?.map { signature -> sha256(signature.toByteArray()) }
      ?.toSet()
      .orEmpty()
  }

  private fun sha256(bytes: ByteArray): String =
    MessageDigest.getInstance("SHA-256")
      .digest(bytes)
      .joinToString("") { "%02x".format(it) }
}
