package com.leaktechnologies.eternal.data

import android.app.UiModeManager
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import java.util.TimeZone

fun listeningPlatform(context: Context): String {
  val uiMode = context.getSystemService(UiModeManager::class.java)
  val modeType = context.resources.configuration.uiMode and Configuration.UI_MODE_TYPE_MASK
  val television = modeType == Configuration.UI_MODE_TYPE_TELEVISION ||
    uiMode?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION ||
    context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
  return if (television) "tv" else "mobile"
}

fun currentLocalOffsetMinutes(nowMs: Long = System.currentTimeMillis()): Int =
  TimeZone.getDefault().getOffset(nowMs) / 60_000

fun listeningSourceDetail(localUri: String?): String =
  if (localUri.isNullOrBlank()) "streamed" else "downloaded"
