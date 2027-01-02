package com.leaktechnologies.eternal.ui.main

import java.io.File
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MobileUiGuardTest {
  private fun mainSource(name: String): String {
    val root = listOf(
      File("src/main/kotlin/com/leaktechnologies/eternal/ui/main"),
      File("android/app/src/main/kotlin/com/leaktechnologies/eternal/ui/main"),
    ).firstOrNull { it.isDirectory } ?: error("Android UI source directory not found")
    return File(root, name).readText()
  }

  @Test fun primaryPhoneControlsMeetThe48dpTarget() {
    val main = mainSource("MainScreen.kt")
    assertTrue(main.contains("IconButton(onClick = onPrevious, modifier = Modifier.size(48.dp))"))
    assertTrue(main.contains("IconButton(onClick = onTogglePlay, modifier = Modifier.size(48.dp))"))
    assertTrue(main.contains("IconButton(onClick = onNext, modifier = Modifier.size(48.dp))"))
    assertTrue(main.contains("IconButton(onClick = onExpand, modifier = Modifier.size(48.dp))"))
    assertTrue(main.contains("Box(modifier = Modifier.size(48.dp), contentAlignment = Alignment.Center)"))

    val browse = mainSource("LibraryBrowse.kt")
    assertTrue(browse.contains("heightIn(min = 48.dp)"))
    assertTrue(browse.contains("IconButton(onClick = { onQuery(\"\") }, modifier = Modifier.size(48.dp))"))
    assertFalse(browse.contains("height(40.dp)"))

    assertTrue(main.contains("heightIn(min = 60.dp)"))
    assertFalse(
      "Bottom-bar destinations must not fill unbounded height",
      Regex("\\.weight\\(1f\\)\\s*\\.fillMaxHeight\\(\\)\\s*\\.selectable\\(")
        .containsMatchIn(main),
    )
  }

  @Test fun contextActionsAndEditingControlsUseAMinimumTouchHeight() {
    val context = mainSource("TrackContextSheet.kt")
    assertTrue(context.contains(".heightIn(min = 48.dp)"))
    assertTrue(context.contains(".heightIn(min = 92.dp)"))

    val details = mainSource("LibraryDetails.kt")
    assertFalse(details.contains(".height(40.dp)"))
    assertTrue(details.contains("heightIn(min = 48.dp)"))
  }

  @Test fun topStatusUsesFloatingCardsInsteadOfInlineBanners() {
    val main = mainSource("MainScreen.kt")
    assertTrue(main.contains("private fun DownloadStatusCard("))
    assertTrue(main.contains("private fun StatusMessageCard("))
    assertTrue(main.replace("\r\n", "\n").contains("Modifier\n        .align(Alignment.TopCenter)"))
    assertFalse(main.contains("private fun DownloadStatusBar("))
  }

  @Test fun searchFieldsGrowInsteadOfClippingAtLargeFontScale() {
    val browse = mainSource("LibraryBrowse.kt")
    assertTrue(browse.contains("modifier = modifier.fillMaxWidth().heightIn(min = height)"))
    assertFalse(browse.contains("modifier = modifier.fillMaxWidth().height(height)"))
    assertTrue(browse.contains("height: androidx.compose.ui.unit.Dp = 48.dp"))
  }

  @Test fun newReleaseBadgeHasNoCountdownCopy() {
    val main = mainSource("MainScreen.kt")
    assertTrue(main.contains("\"NEW RELEASE\""))
    assertTrue(main.contains("SectionHeader(\"New releases\", onClick = onOpenNewReleases)"))
    assertTrue(main.contains("SectionHeader(\"Popular albums\", onClick = onOpenPopularAlbums)"))
    assertFalse(main.contains("Highlighted for"))
    val tv = listOf(
      File("src/main/kotlin/com/leaktechnologies/eternal/tv/TvApp.kt"),
      File("android/app/src/main/kotlin/com/leaktechnologies/eternal/tv/TvApp.kt"),
    ).firstOrNull { it.isFile }?.readText() ?: error("TV source not found")
    assertTrue(tv.contains("title = \"New releases\""))
    assertFalse(tv.contains("highlighted for"))
  }

  @Test fun alphabetRailShowsTheActiveLetterOnScreenAndKeepsEveryLetter() {
    val rail = mainSource("AlphabetRail.kt")
    assertTrue(rail.contains("onActiveLetter"))
    assertTrue(rail.contains("Modifier.align(Alignment.Center)"))
    assertTrue(rail.contains("fontSize = letterSize"))
    assertFalse(rail.contains("animateFloatAsState"))
    assertFalse(rail.contains("graphicsLayer"))
    val index = mainSource("AlphabetIndex.kt")
    assertTrue(index.contains("internal fun buildRailKeys(keys: List<AlphabetRailKey>): List<AlphabetRailKey> = keys"))
    assertFalse(index.contains("MaxRailKeys"))
  }
}
