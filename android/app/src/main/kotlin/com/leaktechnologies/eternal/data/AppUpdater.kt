package com.leaktechnologies.eternal.data

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.content.FileProvider
import com.leaktechnologies.eternal.BuildConfig
import java.io.ByteArrayOutputStream
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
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

internal fun isAllowedUpdateUrl(url: HttpUrl, allowReleaseCdn: Boolean = false): Boolean {
  if (url.scheme != "https") return false
  val host = url.host.lowercase()
  if (host == "github.com") {
    return url.encodedPath.startsWith("/LeakTechnologies/Eternal-Music/releases/")
  }
  if (!allowReleaseCdn) return false
  return host == "objects.githubusercontent.com" ||
    host == "release-assets.githubusercontent.com" ||
    host.endsWith(".githubusercontent.com")
}

internal fun isValidSha256Hex(value: String): Boolean =
  value.length == 64 && value.all { it in '0'..'9' || it in 'a'..'f' }

/**
 * Check the public GitHub Releases channel, verify its Ed25519 signature and
 * artifact digest, then hand a verified APK to Android's package installer with
 * explicit user confirmation from the UI. No paired desktop or bearer token is
 * involved.
 */
class AppUpdater(private val context: Context) {
  private val http = OkHttpClient.Builder()
    .followRedirects(false)
    .followSslRedirects(false)
    .connectTimeout(10, TimeUnit.SECONDS)
    .readTimeout(180, TimeUnit.SECONDS)
    .build()

  suspend fun check(): UpdateResult = withContext(Dispatchers.IO) {
    runCatching { performCheck() }
      .getOrElse { UpdateResult.Failed(it.message ?: "The update could not be checked.") }
  }

  private fun performCheck(): UpdateResult {
    val publicKeyHex = BuildConfig.UPDATE_PUBLIC_KEY_HEX.trim().lowercase()
    if (publicKeyHex.length != 64 || !publicKeyHex.all { it in '0'..'9' || it in 'a'..'f' }) {
      return UpdateResult.Failed("This build does not contain a release signing key.")
    }
    val publicKey = hexDecode(publicKeyHex)
    val manifestUrl = BuildConfig.UPDATE_MANIFEST_URL.trim()
    val parsedManifestUrl = manifestUrl.toHttpUrlOrNull()
      ?: return UpdateResult.Failed("The update channel address is invalid.")
    if (!isAllowedUpdateUrl(parsedManifestUrl)) {
      return UpdateResult.Failed("The update channel address is not an Eternal release URL.")
    }
    val expectedChannel =
      if (parsedManifestUrl.encodedPath.contains("/download/beta/")) "beta" else "stable"

    val manifestBytes = fetchBytes(manifestUrl, MAX_MANIFEST_BYTES)
    val signatureBytes = hexDecode(
      String(fetchBytes("$manifestUrl.sig", MAX_SIGNATURE_BYTES), Charsets.UTF_8).trim()
    )
    if (!Ed25519.verify(publicKey, manifestBytes, signatureBytes)) {
      return UpdateResult.Failed("The update manifest signature could not be verified.")
    }

    val manifest = JSONObject(String(manifestBytes, Charsets.UTF_8))
    if (manifest.optInt("schema", -1) != 1) {
      return UpdateResult.Failed("The update manifest uses an unsupported schema.")
    }
    if (manifest.optString("channel") != expectedChannel) {
      return UpdateResult.Failed("The update manifest is for a different release channel.")
    }
    val platforms = manifest.optJSONObject("platforms")
      ?: return UpdateResult.Failed("The update manifest has no platform entries.")
    val platform = platforms.optJSONObject("android")
      ?: return UpdateResult.UpToDate
    val version = platform.optString("version")
    val build = platform.optLong("build", 0L)
    val protocolMin = platform.optInt("protocol_min", 0)
    val protocolMax = platform.optInt("protocol_max", 0)
    if (version.isBlank() || build <= 0L || protocolMin <= 0 || protocolMax < protocolMin) {
      return UpdateResult.Failed("The update manifest is malformed.")
    }
    if (SyncClient.PROTOCOL !in protocolMin..protocolMax) {
      return UpdateResult.Failed("This update requires a different Eternal app version.")
    }
    if (!isNewerBuild(build, BuildConfig.VERSION_CODE.toLong())) {
      return UpdateResult.UpToDate
    }

    val artifact = platform.optJSONObject("artifacts")?.optJSONObject("apk")
      ?: return UpdateResult.Failed("The update manifest does not list an Android package.")
    val artifactUrl = artifact.optString("url")
    val artifactSize = artifact.optLong("size", 0L)
    val expectedSha = artifact.optString("sha256")
    if (!artifactUrl.startsWith(RELEASE_DOWNLOAD_PREFIX) ||
      artifactSize !in 1..MAX_APK_BYTES ||
      !isValidSha256Hex(expectedSha)
    ) {
      return UpdateResult.Failed("The update manifest has an invalid Android package entry.")
    }

    val directory = File(context.cacheDir, "updates").apply { mkdirs() }
    val apk = File(directory, "eternal-update.apk")
    val part = File(directory, "eternal-update.apk.part")
    if (part.exists()) part.delete()
    if (apk.exists()) apk.delete()
    try {
      downloadFile(artifactUrl, part, artifactSize, expectedSha)
      if (!part.renameTo(apk)) {
        part.copyTo(apk, overwrite = true)
        part.delete()
      }
    } catch (error: Exception) {
      part.delete()
      apk.delete()
      throw error
    }

    val pm = context.packageManager
    val flags = if (Build.VERSION.SDK_INT >= 28) {
      PackageManager.GET_SIGNING_CERTIFICATES
    } else {
      @Suppress("DEPRECATION")
      PackageManager.GET_SIGNATURES
    }
    val archive = pm.getPackageArchiveInfo(apk.absolutePath, flags)
      ?: return reject(apk, "The downloaded file is not an installable package.")
    if (archive.packageName != context.packageName) {
      return reject(apk, "The downloaded package is not Eternal.")
    }
    val installed = pm.getPackageInfo(context.packageName, flags)
    val archiveSigners = signingDigests(archive)
    if (archiveSigners.isEmpty() || archiveSigners != signingDigests(installed)) {
      return reject(apk, "The downloaded package is not signed by this Eternal build.")
    }
    val downloadedCode =
      if (Build.VERSION.SDK_INT >= 28) archive.longVersionCode else archive.versionCode.toLong()
    if (downloadedCode != build || !isNewerBuild(downloadedCode, BuildConfig.VERSION_CODE.toLong())) {
      return reject(apk, "The downloaded package version does not match the manifest.")
    }
    if (archive.versionName != version) {
      return reject(apk, "The downloaded package version name does not match the manifest.")
    }
    val uri = FileProvider.getUriForFile(
      context,
      "${context.packageName}.fileprovider",
      apk,
    )
    return UpdateResult.Ready(uri)
  }

  private fun fetchBytes(startUrl: String, maxBytes: Long): ByteArray {
    var current = startUrl.toHttpUrlOrNull() ?: error("The update address is invalid.")
    var redirects = 0
    while (true) {
      if (!isAllowedUpdateUrl(current, allowReleaseCdn = true)) {
        error("The update server redirected to an untrusted address.")
      }
      val request = Request.Builder()
        .url(current)
        .get()
        .header("User-Agent", "Eternal-Android/${BuildConfig.VERSION_NAME}")
        .build()
      var next: HttpUrl? = null
      http.newCall(request).execute().use { response ->
        if (response.code in 300..399) {
          if (redirects >= MAX_REDIRECTS) error("Too many redirects while downloading the update.")
          val location = response.header("Location")
            ?: error("The update server sent an invalid redirect.")
          val resolved = current.resolve(location)
            ?: error("The update server sent an invalid redirect address.")
          if (!isAllowedUpdateUrl(resolved, allowReleaseCdn = true)) {
            error("The update server redirected to an untrusted address.")
          }
          next = resolved
          redirects += 1
          return@use
        }
        if (!response.isSuccessful) {
          error("The update server returned ${response.code}.")
        }
        val body = response.body ?: error("The update response was empty.")
        if (body.contentLength() > maxBytes) {
          error("The update response is larger than expected.")
        }
        val output = ByteArrayOutputStream()
        body.byteStream().use { input ->
          val buffer = ByteArray(8192)
          var total = 0L
          while (true) {
            val read = input.read(buffer)
            if (read < 0) break
            total += read
            if (total > maxBytes) error("The update response is larger than expected.")
            output.write(buffer, 0, read)
          }
        }
        return output.toByteArray()
      }
      current = next ?: error("The update request did not complete.")
    }
  }

  private fun downloadFile(
    startUrl: String,
    destination: File,
    expectedSize: Long,
    expectedSha: String,
  ) {
    var current = startUrl.toHttpUrlOrNull() ?: error("The update address is invalid.")
    var redirects = 0
    while (true) {
      if (!isAllowedUpdateUrl(current, allowReleaseCdn = true)) {
        error("The update server redirected to an untrusted address.")
      }
      val request = Request.Builder()
        .url(current)
        .get()
        .header("User-Agent", "Eternal-Android/${BuildConfig.VERSION_NAME}")
        .build()
      var next: HttpUrl? = null
      http.newCall(request).execute().use { response ->
        if (response.code in 300..399) {
          if (redirects >= MAX_REDIRECTS) error("Too many redirects while downloading the update.")
          val location = response.header("Location")
            ?: error("The update server sent an invalid redirect.")
          val resolved = current.resolve(location)
            ?: error("The update server sent an invalid redirect address.")
          if (!isAllowedUpdateUrl(resolved, allowReleaseCdn = true)) {
            error("The update server redirected to an untrusted address.")
          }
          next = resolved
          redirects += 1
          return@use
        }
        if (!response.isSuccessful) {
          error("The update server returned ${response.code}.")
        }
        val body = response.body ?: error("The update response was empty.")
        if (body.contentLength() > expectedSize) {
          error("The update file is larger than expected.")
        }
        val digest = MessageDigest.getInstance("SHA-256")
        var total = 0L
        destination.outputStream().use { output ->
          body.byteStream().use { input ->
            val buffer = ByteArray(8192)
            while (true) {
              val read = input.read(buffer)
              if (read < 0) break
              total += read
              if (total > expectedSize) error("The update file is larger than expected.")
              digest.update(buffer, 0, read)
              output.write(buffer, 0, read)
            }
          }
        }
        if (total != expectedSize) {
          error("The update download size did not match the manifest.")
        }
        val actualSha = digest.digest().joinToString("") { "%02x".format(it) }
        if (actualSha != expectedSha) {
          error("The update download failed its SHA-256 check.")
        }
        return
      }
      current = next ?: error("The update request did not complete.")
    }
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
      ?.map { signature -> sha256Hex(signature.toByteArray()) }
      ?.toSet()
      .orEmpty()
  }

  private fun sha256Hex(bytes: ByteArray): String =
    MessageDigest.getInstance("SHA-256")
      .digest(bytes)
      .joinToString("") { "%02x".format(it) }

  private fun hexDecode(value: String): ByteArray {
    require(value.length % 2 == 0) { "The update signature is malformed." }
    return ByteArray(value.length / 2) { index ->
      value.substring(index * 2, index * 2 + 2).toInt(16).toByte()
    }
  }

  companion object {
    private const val MAX_MANIFEST_BYTES = 512L * 1024L
    private const val MAX_SIGNATURE_BYTES = 1024L
    private const val MAX_APK_BYTES = 256L * 1024L * 1024L
    private const val MAX_REDIRECTS = 5
    private const val RELEASE_DOWNLOAD_PREFIX =
      "https://github.com/LeakTechnologies/Eternal-Music/releases/download/"
  }
}
