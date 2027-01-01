package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.ArtistCredit
import com.leaktechnologies.eternal.data.ArtistCredits
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.PlayEvent
import org.junit.Assert.*
import org.junit.Test

class CatalogGroupsTest {
  @Test fun sameTitleDifferentArtistsStaySeparateAndCaseVariantsCombine() {
    val tracks = listOf(
      CatalogTrack("1", "One", "Alpha", "Echo"),
      CatalogTrack("2", "Two", "Beta", "Echo"),
      CatalogTrack("3", "Three", " alpha ", " ECHO "),
    )
    val albums = catalogAlbums(tracks)
    assertEquals(2, albums.size)
    assertEquals(setOf("1", "3"), albums.single { it.artist == "Alpha" }.tracks.map { it.id }.toSet())
    assertEquals(2, catalogArtists(tracks).size)
  }
  @Test fun explicitAlbumArtistKeepsCollaborationsTogether() {
    val tracks = listOf(
      CatalogTrack("1", "One", "Alpha", "Release", albumArtist = "Various Artists"),
      CatalogTrack("2", "Two", "Beta", "Release", albumArtist = "Various Artists"),
    )
    assertEquals(1, catalogAlbums(tracks).size)
    assertEquals(2, catalogAlbums(tracks).single().tracks.size)
    // Album artist groups the release; the performers remain the artist index.
    assertEquals(listOf("Alpha", "Beta"), catalogArtists(tracks).map { it.name })
  }

  @Test fun albumArtistDoesNotCreateASecondArtistForTheSamePerformer() {
    val track = CatalogTrack("1", "Lady Don't Tek No", "Latyrx",
      "Now Look What You've Done, Lyrics Born! Greatest Hits", albumArtist = "Lyrics Born")
    val artists = catalogArtists(listOf(track))
    assertEquals(1, artists.size)
    assertEquals("Latyrx", artists.single().name)
    assertEquals(listOf("Latyrx"), artistNames(track))
    assertEquals(listOf("Latyrx", "Lyrics Born"), artistCredits(track))
  }

  @Test fun semicolonSeparatedPerformersBecomeSeparateArtists() {
    val track = CatalogTrack("iconic", "Iconic by Mistake",
      "Katseye; Illit; Le Sserafim", "Iconic by Mistake")
    assertEquals(listOf("Katseye", "Illit", "Le Sserafim"), artistNames(track))
    assertEquals("Katseye \u00b7 Illit \u00b7 Le Sserafim", displayArtist(track))
    assertFalse(displayArtist(track).contains(';'))
    assertEquals(listOf("Illit", "Katseye", "Le Sserafim"),
      catalogArtists(listOf(track)).map { it.name })
    assertEquals(track, catalogArtists(listOf(track)).first().tracks.single())
    assertEquals(listOf("collaborator", "collaborator", "collaborator"), performerCredits(track).map { it.role })
  }

  @Test fun searchFoldsAccentsWithoutChangingDisplayNames() {
    assertEquals("rose", catalogSearchKey("Rosé"))
    assertTrue(catalogSearchMatches("Rosé", "Rose"))
    assertTrue(catalogSearchMatches("Beyoncé", "Beyonce"))
    assertEquals("Rosé", "Rosé")
  }

  @Test fun songSearchFindsAnAccentedPerformerByPlainSpelling() {
    val track = CatalogTrack(
      "1", "Shut Down", artist = "Rosé", album = "BORN PINK",
      albumArtist = "Rosé", displayArtist = "Rosé",
    )
    assertEquals(listOf(track), filterSongs(listOf(track), "Rose", "All formats"))
  }

  @Test fun sourceFilterKeepsDownloadedAndDesktopListsDistinct() {
    val downloaded = CatalogTrack("1", "On device", "Alpha", "Release",
      localUri = "file:///private/one.flac")
    val remote = CatalogTrack("2", "On desktop", " Alpha ", "Release")
    val tracks = listOf(downloaded, remote)
    assertEquals(listOf(downloaded), filterSongSource(tracks, "Downloaded only"))
    assertEquals(listOf(remote), filterSongSource(tracks, "Desktop only"))
    assertEquals(tracks, filterSongSource(tracks, "All sources"))
  }

  @Test fun aCommaSeparatedAlbumArtistSplitsIntoSeparateActs() {
    val track = CatalogTrack(
      "iconic", "Iconic by Mistake", "Katseye; Illit; Le Sserafim",
      "Iconic by Mistake", albumArtist = "Katseye, Illit, Le Sserafim",
    )
    val album = catalogAlbums(listOf(track)).single()
    assertEquals(
      listOf("Katseye", "Illit", "Le Sserafim"),
      albumArtistNames(album),
    )
  }

  @Test fun aCompilationAlbumArtistStaysAsOneCredit() {
    val track = CatalogTrack(
      "1", "One", "Alpha; Beta", "Compilation", albumArtist = "Various Artists",
    )
    val album = catalogAlbums(listOf(track)).single()
    assertEquals(listOf("Various Artists"), albumArtistNames(album))
  }

  @Test fun aMissingPerformerFallsBackToTheAlbumArtist() {
    val track = CatalogTrack("1", "Untitled", artist = "", album = "Release",
      albumArtist = "Album Artist")
    assertEquals(listOf("Album Artist"), artistNames(track))
    assertEquals(listOf("Album Artist"), catalogArtists(listOf(track)).map { it.name })
  }
  @Test fun unknownAlbumAndUnknownArtistLabelsNeverBecomeIdentities() {
    val tracks = listOf(CatalogTrack("1", "One"), CatalogTrack("2", "Two"),
      CatalogTrack("3", "Three", artist = "Unknown artist", album = "Unknown album"))
    assertEquals(3, catalogAlbums(tracks).size)
    assertEquals(2, catalogArtists(tracks).size)
    assertEquals(3, catalogAlbums(tracks).map { it.key.stableId }.distinct().size)
  }
  @Test fun structuredCreditsDriveDisplayAndArtistNavigation() {
    val track = CatalogTrack(
      "raiva", "Raiva", artist = "Trikk;MEUTE", album = "Harmonia", albumArtist = "Trikk",
      displayArtist = "Trikk & MEUTE",
      artistCredits = ArtistCredits(
        rawArtist = "Trikk;MEUTE",
        credits = listOf(
          ArtistCredit(name = "Trikk", creditedName = "Trikk", joinPhrase = " & "),
          ArtistCredit(name = "MEUTE", creditedName = "MEUTE"),
        ),
        displayCredit = "Trikk & MEUTE",
      ),
    )
    assertEquals(listOf("Trikk", "MEUTE"), artistNames(track))
    assertEquals("Trikk & MEUTE", displayArtist(track))
    assertEquals(listOf("MEUTE", "Trikk"), catalogArtists(listOf(track)).map { it.name })
    assertEquals("Trikk", catalogAlbums(listOf(track)).single().artist)
  }

  @Test fun accentedArtistSortsWithItsAsciiLetter() {
    val tracks = listOf(
      CatalogTrack("z", "Zed", "Zed"),
      CatalogTrack("a", "Ame", "\u00c2me"),
      CatalogTrack("b", "Beta", "Beta"),
    )
    assertEquals(listOf("\u00c2me", "Beta", "Zed"), catalogArtists(tracks).map { it.name })
    assertEquals("ame", catalogSortKey("\u00c2me"))
  }

  @Test fun featureMarkersWithoutPeriodsAndLeadingFeatSegmentsWorkInFallback() {
    val inline = CatalogTrack("1", "Song", "JENNIE feat Doechii", "Album")
    assertEquals("JENNIE feat. Doechii", displayArtist(inline))
    assertEquals(listOf("featured"), performerCredits(inline).drop(1).map { it.role })

    val leading = CatalogTrack("2", "Song", "J Balvin;Dua Lipa;Bad Bunny;feat. Tainy", "Album")
    val credits = performerCredits(leading)
    assertEquals(listOf("collaborator", "collaborator", "collaborator", "featured"), credits.map { it.role })
    assertEquals("J Balvin \u00b7 Dua Lipa \u00b7 Bad Bunny feat. Tainy", displayArtist(leading))

    val ft = CatalogTrack("3", "Song", "JENNIE;ft Doechii", "Album")
    assertEquals("JENNIE feat. Doechii", displayArtist(ft))
  }

  @Test fun stylizedSArtistSortsAfterAespaNotBeforeIt() {
    val tracks = listOf(
      CatalogTrack("z", "Zed", "Zed"),
      CatalogTrack("s", "Just", "\$ana"),
      CatalogTrack("a", "Next Level", "aespa"),
    )
    assertEquals(listOf("aespa", "\$ana", "Zed"), catalogArtists(tracks).map { it.name })
    assertEquals("sana", catalogSortKey("\$ana"))
    assertTrue(catalogSearchMatches("\$ana", "Sana"))
  }

  @Test fun performerChipNamesCoverEveryCreditedArtistAndGroupWithoutSemicolons() {
    val collaboration = CatalogTrack(
      "kiss", "Kiss and Make Up", artist = "Dua Lipa;BLACKPINK",
      album = "Dua Lipa (complete edition)", albumArtist = "Dua Lipa",
    )
    assertEquals(
      listOf("Dua Lipa", "BLACKPINK"),
      trackPerformerChipNames(collaboration),
    )
    val overridden = CatalogTrack(
      "handlebars", "Handlebars", artist = "Jennie", displayArtist = "JENNIE; Dua Lipa",
      artistCredits = ArtistCredits(
        rawArtist = "Jennie",
        credits = listOf(
          ArtistCredit(name = "JENNIE", creditedName = "JENNIE", joinPhrase = "; ", source = "user_correction"),
          ArtistCredit(name = "Dua Lipa", creditedName = "Dua Lipa", source = "user_correction"),
        ),
        displayCredit = "JENNIE; Dua Lipa",
      ),
    )
    assertEquals(listOf("JENNIE", "Dua Lipa"), trackPerformerChipNames(overridden))
    assertEquals(
      listOf("Silk City", "Dua Lipa"),
      creditPerformerChipNames(listOf("Silk City", "Dua Lipa", "Silk City; Dua Lipa")),
    )
  }

  @Test fun semicolonInStructuredJoinPhraseIsNeverRendered() {
    val raw = "Jennie"
    val track = CatalogTrack(
      "handlebars", "Handlebars", artist = raw, album = "Ruby", albumArtist = "JENNIE",
      displayArtist = "JENNIE; Dua Lipa",
      artistCredits = ArtistCredits(
        rawArtist = raw,
        credits = listOf(
          ArtistCredit(name = "JENNIE", creditedName = "JENNIE", joinPhrase = "; ", role = "primary", source = "user_correction"),
          ArtistCredit(name = "Dua Lipa", creditedName = "Dua Lipa", joinPhrase = "", role = "primary", source = "user_correction"),
        ),
        displayCredit = "JENNIE; Dua Lipa",
      ),
    )
    assertEquals("JENNIE \u00b7 Dua Lipa", displayArtist(track))
    assertFalse(displayArtist(track).contains(';'))
    val rendered = displayCreditSegments(track).joinToString("") { it.text }
    assertEquals("JENNIE \u00b7 Dua Lipa", rendered)
    assertFalse(rendered.contains(';'))
    assertEquals(" \u00b7 ", displayCreditJoin("; "))
    assertEquals("JENNIE \u00b7 Dua Lipa", displayCreditText("JENNIE; Dua Lipa"))
  }

  @Test fun rawFallbackArtistAndAlbumArtistNeverShowSemicolonSeparators() {
    val track = CatalogTrack("1", "Title", artist = "Alpha;Beta", album = "Album", albumArtist = "Gamma;Delta")
    assertEquals("Alpha \u00b7 Beta", displayArtist(track))
    assertEquals("Gamma \u00b7 Delta", displayAlbumArtist(track))
    assertFalse(displayArtist(track).contains(';'))
    assertFalse(displayAlbumArtist(track).contains(';'))
    assertEquals("Alpha \u00b7 Beta", displayArtist(track.copy(displayArtist = "Alpha; Beta")))
    assertEquals("Gamma \u00b7 Delta", displayAlbumArtist(track.copy(displayAlbumArtist = "Gamma; Delta")))
  }

  @Test fun semicolonInAlbumArtistIsNeverRendered() {
    val track = CatalogTrack("1", "Title", artist = "\u00c2me", album = "Trikk",
      albumArtist = "\u00c2me;Trikk")
    assertEquals("\u00c2me \u00b7 Trikk", displayAlbumArtist(track))
    assertFalse(displayAlbumArtist(track).contains(';'))
  }

  @Test fun featuredArtistIsContributingWithoutBecomingThePrimaryArtistCard() {
    val track = CatalogTrack(
      "switchblade", "Switchblade", artist = "aespa feat. Ty Dolla \$ign",
      album = "LEMONADE", albumArtist = "aespa",
      displayArtist = "aespa feat. Ty Dolla \$ign",
      artistCredits = ArtistCredits(
        rawArtist = "aespa feat. Ty Dolla \$ign",
        credits = listOf(
          ArtistCredit(name = "aespa", creditedName = "aespa", joinPhrase = " feat. ", role = "primary"),
          ArtistCredit(name = "Ty Dolla \$ign", creditedName = "Ty Dolla \$ign", role = "featured"),
        ),
        displayCredit = "aespa feat. Ty Dolla \$ign",
      ),
    )
    assertEquals(listOf("aespa"), artistNames(track))
    assertEquals("aespa", primaryArtistName(track))
    assertEquals("aespa feat. Ty Dolla \$ign", displayArtist(track))
    assertEquals(listOf("aespa"), catalogArtists(listOf(track)).map { it.name })
    assertEquals(listOf("aespa", "Ty Dolla \$ign"), artistCredits(track))
  }

  @Test fun titleFeatureEvidenceCreditsHeadingArtistsWithoutChangingTitle() {
    val title = "Adidas (feat. \$ana & Vale42)"
    val rawArtist = "DJ Blyatman;\$ana;Vale42"
    val track = CatalogTrack(
      "adidas",
      title,
      artist = rawArtist,
      album = "Konnichiwa",
      albumArtist = "DJ Blyatman",
      displayArtist = "DJ Blyatman \u00b7 \$ana \u00b7 Vale42",
      artistCredits = ArtistCredits(
        rawArtist = rawArtist,
        credits = listOf(
          ArtistCredit(name = "DJ Blyatman", role = "primary"),
          ArtistCredit(name = "\$ana", role = "primary"),
          ArtistCredit(name = "Vale42", role = "primary"),
        ),
        displayCredit = "DJ Blyatman \u00b7 \$ana \u00b7 Vale42",
      ),
    )
    assertEquals("DJ Blyatman feat. \$ana & Vale42", displayArtist(track))
    assertEquals(
      "DJ Blyatman feat. \$ana & Vale42",
      displayCreditSegments(track).joinToString("") { it.text },
    )
    assertEquals(listOf("DJ Blyatman"), artistNames(track))
    assertEquals("DJ Blyatman", catalogArtists(listOf(track)).single().name)
    assertEquals(title, track.title)
    assertEquals(rawArtist, track.artist)
  }

  @Test fun unresolvedCommaCreditIsNotSplitWithoutAuthoritativeResolution() {
    val track = CatalogTrack("drop", "DROP TOP", artist = "INJI, Eddie Zuko", displayArtist = "INJI, Eddie Zuko")
    assertEquals(listOf("INJI, Eddie Zuko"), artistNames(track))
    assertEquals("INJI, Eddie Zuko", displayArtist(track))
  }

  @Test fun legacyFeaturedCreditKeepsTheLeadCardAndBothNavigationTargets() {
    val raw = "Dua Lipa feat. DaBaby"
    val track = CatalogTrack("levitating", "Levitating", artist = raw, albumArtist = "Dua Lipa",
      artistCredits = ArtistCredits(
        credits = listOf(ArtistCredit(name = raw)),
        displayCredit = raw,
      ))

    for (version in listOf(track, track.copy(artistCredits = ArtistCredits()))) {
      assertEquals(listOf("Dua Lipa"), catalogArtists(listOf(version)).map { it.name })
      assertEquals(listOf("main", "featured"), performerCredits(version).map { it.role })
      assertEquals(listOf("Dua Lipa", "DaBaby"), artistCredits(version))
      assertEquals(listOf("Dua Lipa", "DaBaby"), displayCreditSegments(version).mapNotNull { it.artist })
      assertEquals(raw, displayArtist(version))
      assertEquals(raw, version.artist)
    }
  }

  @Test fun resolvedFeverKeepsBothCoLeadsAndTheAlbumOwner() {
    val angele = "Ang\u00e8le"
    val raw = "Dua Lipa \u00d7 $angele"
    val track = CatalogTrack("fever", "Fever", artist = raw, album = "Release", albumArtist = "Dua Lipa",
      artistCredits = ArtistCredits(
        credits = listOf(
          ArtistCredit(name = "Dua Lipa", joinPhrase = " \u00d7 ", role = "primary", source = "user_correction"),
          ArtistCredit(name = angele, role = "primary", source = "user_correction"),
        ),
        displayCredit = raw,
      ))

    assertEquals(setOf("Dua Lipa", angele), catalogArtists(listOf(track)).map { it.name }.toSet())
    assertEquals(listOf("collaborator", "collaborator"), performerCredits(track).map { it.role })
    assertEquals(raw, displayCreditSegments(track).joinToString("") { it.text })
    assertEquals("Dua Lipa", catalogAlbums(listOf(track)).single().artist)
  }

  @Test fun leadingArticlesChangeArtistOrderingButNotDisplayedNames() {
    assertEquals("supremes", artistSortKey("The Supremes"))
    assertEquals("perfect circle", artistSortKey("A Perfect Circle"))
    assertEquals("emotional fish", artistSortKey("An Emotional Fish"))
    assertEquals("cafe", artistSortKey("An Cafe"))
    assertEquals("the", artistSortKey("The The"))
    // A number or symbol after the article is not pulled into the # bucket.
    assertEquals("the 1975", artistSortKey("The 1975"))
    assertEquals("a", artistSortKey("A"))
    assertEquals("the 1975", artistSortKey("The 1975", ignoreLeadingArticles = false))

    val tracks = listOf(
      CatalogTrack("1", "One", "The Supremes"),
      CatalogTrack("2", "Two", "Taylor Swift"),
      CatalogTrack("3", "Three", "Sonic Youth"),
      CatalogTrack("4", "Four", "A Perfect Circle"),
    )
    assertEquals(
      listOf("A Perfect Circle", "Sonic Youth", "The Supremes", "Taylor Swift"),
      catalogArtists(tracks).map { it.name },
    )
    assertEquals(
      listOf("A Perfect Circle", "Sonic Youth", "Taylor Swift", "The Supremes"),
      catalogArtists(tracks, ignoreLeadingArticles = false).map { it.name },
    )
  }

  @Test fun punctuationAndExplicitSourceIdentitiesArePreserved() {
    for (name in listOf("Chas & Dave", "The Good, the Bad, the Ugly", "Dua Lipa x Ang\u00e8le")) {
      assertEquals(listOf(name), artistNames(CatalogTrack("1", "Title", artist = name)))
    }
    val name = "An Act Featuring Another Name"
    val track = CatalogTrack("1", "Title", artist = name, artistCredits = ArtistCredits(
      credits = listOf(ArtistCredit(name = name, source = "music_brainz")),
    ))
    assertEquals(listOf(name), artistNames(track))
  }

  @Test fun homeArtistsRankByLifetimePlaysThenName() {
    val tracks = listOf(
      CatalogTrack("a1", "One", "Alpha", playCount = 4),
      CatalogTrack("a2", "Two", "Alpha", playCount = 3),
      CatalogTrack("b1", "Three", "Beta", playCount = 9),
      CatalogTrack("d1", "Four", "Delta"),
      CatalogTrack("g1", "Five", "Gamma"),
    )
    assertEquals(
      listOf("Beta", "Alpha", "Delta", "Gamma"),
      rankArtistsForHome(
        catalogArtists(tracks), tracks, emptyList(), "", ArtistPlayWindow.AllTime,
      ).map { it.name },
    )
  }

  @Test fun homeArtistsRankByPlaysInsideTheSelectedWindow() {
    val tracks = listOf(
      CatalogTrack("a1", "One", "Alpha", playCount = 4),
      CatalogTrack("b1", "Three", "Beta", playCount = 9),
      CatalogTrack("d1", "Four", "Delta"),
      CatalogTrack("g1", "Five", "Gamma"),
    )
    val now = 1_000_000_000L
    val history = listOf(
      PlayEvent("", "g1", now),
      PlayEvent("", "g1", now - 1_000L),
      PlayEvent("", "d1", now - 2_000L),
      PlayEvent("", "a1", now - 10L * 24L * 60L * 60L * 1000L),
    )
    assertEquals(
      listOf("Gamma", "Delta", "Beta", "Alpha"),
      rankArtistsForHome(
        catalogArtists(tracks), tracks, history, "", ArtistPlayWindow.Week, now,
      ).map { it.name },
    )
    assertEquals(
      listOf("Beta", "Alpha", "Delta", "Gamma"),
      rankArtistsForHome(
        catalogArtists(tracks), tracks, history, "", ArtistPlayWindow.AllTime, now,
      ).map { it.name },
    )
  }

  @Test fun artistSummaryAddsAlbumsOnlyWhenThereIsMoreThanOne() {
    assertEquals("1 song", artistSummary(1, 1))
    assertEquals("5 songs", artistSummary(1, 5))
    assertEquals("2 albums · 5 songs", artistSummary(2, 5))
    assertEquals("2 albums · 1 song", artistSummary(2, 1))
  }

  @Test fun guestTrackOnAnotherArtistsAlbumAppearsOnButDoesNotOwnTheAlbum() {
    val handlebars = CatalogTrack(
      "handlebars", "Handlebars", artist = "JENNIE;Dua Lipa", album = "Ruby", albumArtist = "JENNIE",
      displayArtist = "JENNIE \u00b7 Dua Lipa",
      artistCredits = ArtistCredits(
        rawArtist = "JENNIE;Dua Lipa",
        credits = listOf(
          ArtistCredit(name = "JENNIE", creditedName = "JENNIE", joinPhrase = " \u00b7 ", role = "primary", source = "user_correction"),
          ArtistCredit(name = "Dua Lipa", creditedName = "Dua Lipa", joinPhrase = "", role = "primary", source = "user_correction"),
        ),
        displayCredit = "JENNIE \u00b7 Dua Lipa",
      ),
    )
    val rubyOther = CatalogTrack("ruby-other", "Ruby Track", artist = "JENNIE", album = "Ruby", albumArtist = "JENNIE")
    val owned = CatalogTrack(
      "genesis", "Genesis", artist = "Dua Lipa", album = "Dua Lipa (complete edition)", albumArtist = "Dua Lipa",
    )
    val catalog = listOf(owned, handlebars, rubyOther)
    val collections = artistAlbumCollections("Dua Lipa", catalog)
    assertEquals(listOf("Dua Lipa (complete edition)"), collections.owned.map { it.title })
    assertEquals(1, collections.owned.single().tracks.size)
    val appearance = collections.collaborations.single()
    assertTrue(collections.appearsOn.isEmpty())
    assertEquals("Ruby", appearance.album.title)
    assertEquals(listOf("Handlebars"), appearance.tracks.map { it.title })
    assertEquals(2, appearance.album.tracks.size)
    assertEquals("JENNIE \u00b7 Handlebars", appearanceSummary(appearance))
    assertEquals(listOf("Dua Lipa (complete edition)"), ownedArtistAlbums("Dua Lipa", catalog).map { it.title })
  }

  @Test fun jointCommaAlbumArtistIsOwnedByEveryCollaborator() {
    val iconic = CatalogTrack(
      "iconic", "ICONIC BY MISTAKE", artist = "LE SSERAFIM;ILLit;KATSEYE", album = "ICONIC BY MISTAKE",
      albumArtist = "LE SSERAFIM, ILLit, KATSEYE",
    )
    val catalog = listOf(iconic)
    assertEquals(listOf("collaborator", "collaborator", "collaborator"), performerCredits(iconic).map { it.role })
    for (group in listOf("LE SSERAFIM", "ILLit", "KATSEYE")) {
      assertEquals(listOf("ICONIC BY MISTAKE"), ownedArtistAlbums(group, catalog).map { it.title })
      val collections = artistAlbumCollections(group, catalog)
      assertEquals(listOf("ICONIC BY MISTAKE"), collections.owned.map { it.title })
      assertTrue(collections.collaborations.isEmpty())
      assertTrue(collections.appearsOn.isEmpty())
    }
  }

  @Test fun featuredGuestOnAnotherOwnersAlbumIsAppearsOnNotCollaboration() {
    val ruby = CatalogTrack(
      "ruby", "Handlebars", artist = "JENNIE;feat. Dua Lipa", album = "Ruby", albumArtist = "JENNIE",
    )
    val duplicate = CatalogTrack("ruby-track", "Ruby Track", artist = "JENNIE", album = "Ruby", albumArtist = "JENNIE")
    val collections = artistAlbumCollections("Dua Lipa", listOf(ruby, duplicate))
    assertTrue(collections.owned.isEmpty())
    assertTrue(collections.collaborations.isEmpty())
    assertEquals(listOf("Ruby"), collections.appearsOn.map { it.album.title })
  }

  @Test fun legacyPrimaryRolesMigrateToMainAndEqualCollaborators() {
    val solo = CatalogTrack(
      "solo", "Solo", artist = "LISA",
      artistCredits = ArtistCredits(
        credits = listOf(ArtistCredit(name = "LISA", role = "primary", source = "user_correction")),
      ),
    )
    assertEquals(listOf("main"), performerCredits(solo).map { it.role })

    val legacy = CatalogTrack(
      "legacy", "Joint", artist = "LE SSERAFIM;ILLit;KATSEYE",
      artistCredits = ArtistCredits(
        credits = listOf(
          ArtistCredit(name = "LE SSERAFIM", joinPhrase = " \u00b7 ", role = "primary"),
          ArtistCredit(name = "ILLit", joinPhrase = " \u00b7 ", role = "primary"),
          ArtistCredit(name = "KATSEYE", role = "primary"),
        ),
      ),
    )
    assertEquals(listOf("collaborator", "collaborator", "collaborator"), performerCredits(legacy).map { it.role })
  }

  @Test fun featureBillingDefaultsToCanonicalFeatAndPreferenceChangesOnlyDisplay() {
    CreditDisplayPreferences.applyPreference(null)
    try {
      val track = CatalogTrack("feat", "Song", artist = "JENNIE;ft Doechii", album = "Album")
      assertEquals("JENNIE feat. Doechii", displayArtist(track))
      assertEquals("JENNIE;ft Doechii", track.artist)
      assertEquals(listOf("main", "featured"), performerCredits(track).map { it.role })

      CreditDisplayPreferences.applyPreference("ft.")
      assertEquals("JENNIE ft. Doechii", displayArtist(track))
      assertEquals("JENNIE;ft Doechii", track.artist)
      assertEquals(listOf("main", "featured"), performerCredits(track).map { it.role })
    } finally {
      CreditDisplayPreferences.applyPreference(null)
    }
  }

  @Test fun discAndTrackOrderMatchesTheQueueWithMissingNumbersLast() {
    val tracks = listOf(
      CatalogTrack("last", "A title without a number", discNumber = 1),
      CatalogTrack("disc2", "First on disc two", discNumber = 2, trackNumber = 1),
      CatalogTrack("two", "Second", discNumber = 0, trackNumber = 2),
      CatalogTrack("one", "First", trackNumber = 1),
    )
    assertEquals(listOf("one", "two", "last", "disc2"), albumOrder(tracks).map { it.id })
    assertEquals(1, discNumber(tracks[2]))
  }

  @Test fun evidenceBackedCommaCreditsSplitIntoCollaborators() {
    val oliver = CatalogTrack(
      "ting", "TING TING TING (with Oliver Heldens)", "ITZY, Oliver Heldens",
      "IT'z ME", albumArtist = "ITZY",
    )
    assertEquals(listOf("ITZY", "Oliver Heldens"), artistNames(oliver))
    assertEquals(listOf("ITZY", "Oliver Heldens"), catalogArtists(listOf(oliver)).map { it.name })
    assertEquals("ITZY, Oliver Heldens", displayArtist(oliver))
    assertEquals(listOf("collaborator", "collaborator"), performerCredits(oliver).map { it.role })

    val weapon = CatalogTrack(
      "weapon", "Weapon (With Newnion, FLOOR) (Prod.Czaer)", "ITZY, Czaer",
      "Street Dance Girls Fighter(SGF) Special", albumArtist = "Various Artists",
    )
    assertEquals(listOf("ITZY", "Czaer"), artistNames(weapon))
    assertEquals("ITZY, Czaer", displayArtist(weapon))

    val earth = CatalogTrack(
      "september", "September", "Earth, Wind & Fire",
      "The Best of Earth, Wind & Fire, Vol. 1", albumArtist = "Earth, Wind & Fire",
    )
    assertEquals(listOf("Earth, Wind & Fire"), artistNames(earth))

    val unresolved = CatalogTrack("drop", "DROP TOP", "INJI, Eddie Zuko", "LFG")
    assertEquals(listOf("INJI, Eddie Zuko"), artistNames(unresolved))
    val inji = unresolved.copy(albumArtist = "INJI")
    assertEquals(listOf("INJI", "Eddie Zuko"), artistNames(inji))
  }

  @Test fun musicBrainzNativeNameUsesLatinCreditForArtistPageAndSearch() {
    val ryujin = CatalogTrack(
      id = "run-away", title = "Run Away", artist = "ITZY", album = "BORN TO BE",
      albumArtist = "ITZY",
      artistCredits = ArtistCredits(
        rawArtist = "ITZY",
        credits = listOf(
          ArtistCredit(
            name = "류진", creditedName = "RYUJIN",
            artistMbid = "d9c9d459-f412-425a-9bac-fe7b1312cd74",
            joinPhrase = "", role = "main", source = "music_brainz",
          ),
        ),
        displayCredit = "RYUJIN",
      ),
    )
    assertEquals(listOf("RYUJIN"), artistNames(ryujin))
    val artist = catalogArtists(listOf(ryujin)).single()
    assertEquals("RYUJIN", artist.name)
    assertTrue(catalogArtistMatches(artist, "ryujin"))
    assertTrue(catalogArtistMatches(artist, "류진"))
    assertTrue(trackSearchValues(ryujin).any { catalogSearchMatches(it, "류진") })
    val collaborations = artistAlbumCollections("RYUJIN", listOf(ryujin)).collaborations
    assertEquals(listOf("run-away"), collaborations.flatMap { it.tracks }.map { it.id })

    val lia = ryujin.copy(
      id = "lia-solo", title = "Solo", artistCredits = ArtistCredits(
        rawArtist = "ITZY",
        credits = listOf(
          ArtistCredit(name = "리아", creditedName = "LIA", role = "main", source = "music_brainz"),
        ),
        displayCredit = "LIA",
      ),
    )
    assertEquals(listOf("LIA"), artistNames(lia))
    assertEquals(listOf("LIA"), catalogArtists(listOf(lia)).map { it.name })
  }
}
