package com.leaktechnologies.eternal.data

import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AppUpdaterVersionTest {
  @Test
  fun higherRemoteVersionCodeOffersAnUpdate() {
    assertTrue(isNewerBuild(remoteVersionCode = 301, installedVersionCode = 300))
  }

  @Test
  fun equalOrOlderRemoteVersionCodeDoesNotOfferAnUpdate() {
    assertFalse(isNewerBuild(remoteVersionCode = 300, installedVersionCode = 300))
    assertFalse(isNewerBuild(remoteVersionCode = 299, installedVersionCode = 300))
    assertFalse(isNewerBuild(remoteVersionCode = 0, installedVersionCode = 300))
  }

  @Test
  fun updateUrlsStayOnEternalGithubReleaseHosts() {
    assertTrue(
      isAllowedUpdateUrl(
        "https://github.com/LeakTechnologies/Eternal-Music/releases/latest/download/eternal.json"
          .toHttpUrlOrNull()!!
      )
    )
    assertFalse(
      isAllowedUpdateUrl(
        "http://github.com/LeakTechnologies/Eternal-Music/releases/latest/download/eternal.json"
          .toHttpUrlOrNull()!!
      )
    )
    assertFalse(
      isAllowedUpdateUrl(
        "https://github.com/SomeoneElse/Eternal-Music/releases/latest/download/eternal.json"
          .toHttpUrlOrNull()!!
      )
    )
    assertTrue(
      isAllowedUpdateUrl(
        "https://objects.githubusercontent.com/release-asset".toHttpUrlOrNull()!!,
        allowReleaseCdn = true,
      )
    )
  }

  @Test
  fun sha256RequiresLowercaseHexOfExactLength() {
    assertTrue(isValidSha256Hex("a".repeat(64)))
    assertFalse(isValidSha256Hex("A".repeat(64)))
    assertFalse(isValidSha256Hex("a".repeat(63)))
  }
}
