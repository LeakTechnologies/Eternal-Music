package com.leaktechnologies.eternal.ui.main

import com.leaktechnologies.eternal.data.ArtistCredit
import com.leaktechnologies.eternal.data.CatalogTrack
import com.leaktechnologies.eternal.data.PlayEvent
import com.leaktechnologies.eternal.data.RecentPlayStore
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.text.Normalizer
import java.util.Locale

/** User-selectable display billing; stored roles and raw tags never change. */
internal object CreditDisplayPreferences {
  var featureMarker by mutableStateOf("feat.")
  fun applyPreference(value: String?) {
    featureMarker = if (value?.trim()?.lowercase(Locale.ROOT)?.startsWith("ft") == true) "ft." else "feat."
  }
}

internal fun roleIsFeatured(role: String): Boolean = role.equals("featured", ignoreCase = true)
internal fun roleIsMain(role: String): Boolean =
  role.equals("main", ignoreCase = true) || role.equals("primary", ignoreCase = true)
internal fun roleIsCollaborator(role: String): Boolean = role.equals("collaborator", ignoreCase = true)
internal fun roleIsLead(role: String): Boolean = roleIsMain(role) || roleIsCollaborator(role)
internal fun roleOwnsRelease(role: String): Boolean =
  roleIsLead(role) || role.equals("unspecified", ignoreCase = true)

private fun normalizedRole(role: String): String = when {
  roleIsMain(role) -> "main"
  roleIsCollaborator(role) -> "collaborator"
  roleIsFeatured(role) -> "featured"
  role.equals("remixer", ignoreCase = true) -> "remixer"
  role.isBlank() -> "unspecified"
  else -> role.trim().lowercase(Locale.ROOT)
}

/** Migrate legacy `primary` and keep multiple non-featured credits as equal collaborators. */
internal fun normalizedCreditRoles(credits: List<ArtistCredit>): List<ArtistCredit> {
  val migrated = credits.map { credit -> credit.copy(role = normalizedRole(credit.role)) }
  val leadIndices = migrated.indices.filter { roleIsLead(migrated[it].role) }
  if (leadIndices.isEmpty()) return migrated
  val role = if (leadIndices.size > 1) "collaborator" else "main"
  return migrated.mapIndexed { index, credit ->
    if (index in leadIndices) credit.copy(role = role) else credit
  }
}

internal fun catalogName(value: String): String = value.trim().lowercase(Locale.ROOT)

private val combiningMarks = Regex("\\p{M}+")

/** Search key: `Rose` and `Rosé` resolve to the same term without changing display text. */
internal fun catalogSearchKey(value: String): String =
  arabicSearchFold(
    Normalizer.normalize(value.trim(), Normalizer.Form.NFKC)
  )
    // A stylized S such as `$ana` sorts and searches with `sana`, while the
    // displayed spelling remains untouched.
    .replace('$', 's')

internal fun catalogSearchMatches(value: String, query: String): Boolean =
  catalogSearchKey(value).contains(catalogSearchKey(query))

/** Ordering key only: accented names sort with their unaccented ASCII letter. */
internal fun catalogSortKey(value: String): String = catalogSearchKey(value)

private val leadingArticles = setOf("a", "an", "the")

/**
 * Artist ordering/index key. Display text remains untouched; the optional
 * article rule only moves `The Supremes` into the S section. A lone article or
 * an article followed by a number/symbol is left in place, so `The 1975` stays
 * under T instead of jumping to `#`.
 */
internal fun artistSortKey(
  value: String,
  ignoreLeadingArticles: Boolean = true,
): String {
  val normalized = catalogSortKey(value)
  if (!ignoreLeadingArticles) return normalized
  val trimmed = value.trim()
  val split = trimmed.indexOfFirst { it.isWhitespace() }
  if (split <= 0) return normalized
  if (catalogSortKey(trimmed.substring(0, split)) !in leadingArticles) return normalized
  val remainder = trimmed.substring(split).trimStart()
  if (remainder.isEmpty() || !Character.isLetter(remainder.codePointAt(0))) return normalized
  return catalogSortKey(remainder)
}

internal data class AlbumKey(val title: String, val artist: String, val unknownTrack: String = "") {
  val stableId: String get() = "${title.length}:$title${artist.length}:$artist${unknownTrack.length}:$unknownTrack"
}
internal fun albumKey(track: CatalogTrack): AlbumKey = AlbumKey(
  catalogName(track.album),
  catalogName(track.albumArtist.ifBlank { track.artist }),
  if (track.album.isBlank()) track.id else "",
)
internal fun discNumber(track: CatalogTrack): Int = track.discNumber?.takeIf { it > 0 } ?: 1
internal fun isExplicit(track: CatalogTrack): Boolean {
  val title = catalogName(track.title)
  val artist = catalogName(track.artist)
  val names = (artistNames(track) + displayArtistNames(track) + splitArtistNames(track.artist) + splitArtistNames(track.albumArtist))
    .map(::catalogName).filter { it.isNotBlank() }.distinct()
  val keys = (listOf(artist) + names).map { "$title\u001f$it" }.toSet()
  // "Radio edit"/clean markers are treated as safe when present.
  if (title.contains("radio edit") || title.contains("(clean)") || title.contains("clean version") || title.contains("clean edit")) return false
  if (track.explicit == true) return true
  // Local explicit-content markers until metadata/provenance carries explicit flag.
  val known = setOf(
    "gnarly\u001fkatseye",
    "pinky up\u001fkatseye",
    "unloveu\u001fkatseye",
    "iconic by mistake\u001fkatseye",
    "iconic by mistake\u001fle sserafim",
    "iconic by mistake\u001fillit",
    "saki\u001fle sserafim",
    "saki (feat. aliyah\'s interlude)\u001fle sserafim",
    "spaghetti\u001fle sserafim",
    "spaghetti (feat. j-hope)\u001fle sserafim",
    "no celestial\u001fle sserafim",
    "extral\u001fjennie",
    "kamaz\u001fdj blyatman",
    "frequency\u001fdemi lovato",
    "confetti.\u001fdemi lovato",
    "confetti\u001fdemi lovato",
    // BLACKPINK (trusted manual list)
    "forever young\u001fblackpink",
    "forever young (japanese ver.)\u001fblackpink",
    "see u later\u001fblackpink",
    "see u later (japanese ver.)\u001fblackpink",
    "ddu-du ddu-du (japanese ver.)\u001fblackpink",
    "kill this love (japanese ver.)\u001fblackpink",
    "how you like that\u001fblackpink",
    "how you like that (japanese ver.)\u001fblackpink",
    "pretty savage\u001fblackpink",
    "pretty savage (japanese ver.)\u001fblackpink",
    "typa girl\u001fblackpink",
    "tally\u001fblackpink",
    "hard to love\u001fblackpink",
    // Lisa (trusted manual list)
    "born again\u001flisa",
    "rockstar\u001flisa",
    "new woman\u001flisa",
    "fxck up the world\u001flisa",
    "rapunzel\u001flisa",
    "when i'm with you\u001flisa",
    "lifestyle\u001flisa",
    "fxck up the world (vixi solo version)\u001flisa",
    "rapunzel (kiki solo version)\u001flisa",
    "lalisa\u001flisa",
    "money\u001flisa",
    // Jennie (trusted manual list)
    "like jennie\u001fjennie",
    "start a war\u001fjennie",
    "handlebars\u001fjennie",
    "with the ie (way up)\u001fjennie",
    "mantra\u001fjennie",
    "love hangover\u001fjennie",
    "zen\u001fjennie",
    "damn right\u001fjennie",
    "f.t.s.\u001fjennie",
    "filter\u001fjennie",
    "starlight\u001fjennie",
    "less than a lover\u001fjennie",
    // Dua Lipa (trusted manual list)
    "idgaf\u001fdua lipa",
    "blow your mind (mwah)\u001fdua lipa",
    "blow your mind (mwah) (acoustic)\u001fdua lipa",
    "blow your mind (mwah) (acapella)\u001fdua lipa",
    "pretty please\u001fdua lipa",
    "good in bed\u001fdua lipa",
    "these walls\u001fdua lipa",
    "not my problem\u001fdua lipa",
    "sweetest pie\u001fdua lipa",
    "sweetest pie\u001fmegan thee stallion",
    "potion\u001fdua lipa",
    "potion\u001fcalvin harris",
    "demeanor\u001fpop smoke",
    "talk talk (remix)\u001fcharli xcx",
    // INJI (trusted manual list; only tracks explicitly named/flagged)
    "nice to meet ya\u001finji",
    "nice to meet ya (feat. flyana boss)\u001finji",
    "pepsi cola\u001finji",
    "sexy 4ever\u001finji",
    "sexy 4ever (feat. nile rodgers)\u001finji",
    "rot\u001finji",
    "untz untz\u001finji",
    "u won't!\u001finji",
    "i wanna feel it all\u001finji",
    "bright ideas\u001finji",
    // Roisin Murphy (trusted manual; public catalog index)
    "the house\u001fr?is?n murphy",
    "the house\u001froisin murphy",
    // aespa (version-specific; Dirty Work standard/English/instrumental not marked explicit)
    "dirty work (feat. flo milli)\u001faespa",
    // MEOVV
    "ddi ro ri\u001fmeovv",
    // No Na (public catalog index; only these 4 flagged explicit)
    "seafood diet\u001fno na",
    "island girl\u001fno na",
    "rollerblade\u001fno na",
    "work\u001fno na",
    // Nine Inch Nails (explicit-confirmed; Closer excluded due to Nine Inch Noize non-explicit version)
    "shit mirror\u001fnine inch nails",
    "play the goddamned part\u001fnine inch nails",
    "all time low\u001fnine inch nails",
    "something i can never have\u001fnine inch nails",
    "the only time\u001fnine inch nails",
    "march of the pigs\u001fnine inch nails",
    "closer\u001fnine inch nails",
    "ruiner\u001fnine inch nails",
    "i do not want this\u001fnine inch nails",
    "big man with a gun\u001fnine inch nails",
    "eraser\u001fnine inch nails",
    "reptile\u001fnine inch nails",
    // Buzsquez / DLB (trusted manual)
    "hardcore\u001fbuzsquez",
    "?????\u001fdlb",
    "?????\u001f???",
    "????-??????\u001fdlb",
    "????-??????\u001f???",
    "?????? ? ????????\u001fdlb",
    "?????? ? ????????\u001f???",
    "????\u001fdlb",
    "????\u001f???",
    "??????????????\u001fdlb",
    "??????????????\u001f???",
    "??????\u001fdlb",
    "??????\u001f???",
    "?????\u001fdlb",
    "?????\u001f???",
    "??????????\u001fdlb",
    "??????????\u001f???",
    "??????\u001fdlb",
    "??????\u001f???",
    "?????????????\u001fdlb",
    "?????????????\u001f???",
    "??????????\u001fdlb",
    "??????????\u001f???",
    "??????\u001fdlb",
    "??????\u001f???",
    "??\u001fdlb",
    "??\u001f???",
    "????\u001fdlb",
    "????\u001f???",
    "?????????\u001fdlb",
    "?????????\u001f???",
    "?? ???????? ?????????\u001fdlb",
    "?? ???????? ?????????\u001f???",
    "?????? ????\u001fdlb",
    "?????? ????\u001f???",
    "????-????\u001fdlb",
    "????-????\u001f???",
    "??? ??????\u001fdlb",
    "??? ??????\u001f???",
    "??, ?????!\u001fdlb",
    "??, ?????!\u001f???",
    "????\u001fdlb",
    "????\u001f???",
    "?? ????? ????\u001fdlb",
    "?? ????? ????\u001f???",
    "late night\u001fdlb",
    "late night\u001f???",
    "shibari\u001fdlb",
    "shibari\u001f???",
    "candy\u001fdlb",
    "candy\u001f???",
    "???? ? ??????\u001fdlb",
    "???? ? ??????\u001f???",
    "ciudad de policia\u001fdlb",
    "ciudad de policia\u001f???",
    "phonk bitch\u001fdlb",
    "phonk bitch\u001f???",
    "?????, ?????\u001fdlb",
    "?????, ?????\u001f???",
    "bloodface\u001fdlb",
    "bloodface\u001f???",
    "fuck yall\u001fdlb",
    "fuck yall\u001f???",
    "fuck y'all\u001fdlb",
    "fuck y'all\u001f???",
    "fuck y`all\u001fdlb",
    "fuck y`all\u001f???",
    "50 bucks\u001fdlb",
    "50 bucks\u001f???",
    "tokyo\u001fdlb",
    "tokyo\u001f???",
    "fight night\u001fdlb",
    "fight night\u001f???",
    "molly\u001fdlb",
    "molly\u001f???",
    "?????? - intro\u001fdlb",
    "?????? - intro\u001f???",
    "pina colada\u001fdlb",
    "pina colada\u001f???",
    "moscow\u001fdlb",
    "moscow\u001f???",
    "rave\u001fdlb",
    "rave\u001f???",
    "lets go\u001fdlb",
    "lets go\u001f???",
    "russian underground\u001fdlb",
    "russian underground\u001f???",
    "??? ??????\u001fdlb",
    "??? ??????\u001f???",
    "kamaz\u001fdlb",
    "kamaz\u001f???",
    "welcome to russia\u001fdlb",
    "welcome to russia\u001f???",
    "partizan\u001fdlb",
    "partizan\u001f???",
    "hotbox\u001fdlb",
    "hotbox\u001f???",
    "welcome to russia (azbukka remix)\u001fdlb",
    "welcome to russia (azbukka remix)\u001f???",
  )
  if (keys.any { it in known }) return true
  if (track.explicit == false) return false
  return false
}

internal fun albumOrder(tracks: List<CatalogTrack>): List<CatalogTrack> = tracks.sortedWith(
  compareBy<CatalogTrack> { discNumber(it) }
    .thenBy { it.trackNumber?.takeIf { number -> number > 0 } ?: Int.MAX_VALUE }
    .thenBy { catalogName(it.title) }.thenBy { it.id }
)
/**
 * Content identity used to recognise a downloaded copy even when the host has
 * rebuilt the catalog and assigned the same recording a new id. The local copy
 * is created from the catalog track, so these fields are identical.
 */
internal fun trackContentKey(track: CatalogTrack): String = listOf(
  catalogName(track.title),
  catalogName(primaryArtistName(track)),
  catalogName(track.album),
  (track.discNumber ?: 0).toString(),
  (track.trackNumber ?: 0).toString(),
  (track.durationMs ?: 0).toString(),
).joinToString("\u001f")

internal data class CatalogAlbum(
  val key: AlbumKey,
  val title: String,
  val artist: String,
  val year: Int?,
  val releaseDate: String?,
  val tracks: List<CatalogTrack>,
)
internal data class CatalogArtist(val key: String, val name: String, val tracks: List<CatalogTrack>)

/**
 * Album credit names for a release header. Joint comma-separated album artists
 * reconcile only when every part matches a performer on the release.
 */
internal fun albumArtistNames(album: CatalogAlbum): List<String> {
  album.tracks.firstOrNull()?.let { first ->
    val structured = albumArtistCredits(first)
      .filter { roleOwnsRelease(it.role) }
      .map { it.name.trim() }
      .filter { it.isNotBlank() }
      .distinctBy(::catalogName)
    if (structured.isNotEmpty()) return structured
  }
  val direct = splitArtistNames(album.artist).filter { it.isNotBlank() }
  if (direct.size > 1) return direct
  return listOf(album.artist.trim().ifBlank { "Unknown artist" })
}

internal fun catalogAlbums(tracks: List<CatalogTrack>): List<CatalogAlbum> = tracks.groupBy(::albumKey).map { (key, group) ->
  val ordered = albumOrder(group)
  val first = ordered.first()
  CatalogAlbum(key, first.album.trim().ifBlank { "Unknown album" },
    displayAlbumArtist(first).ifBlank { "Unknown artist" },
    ordered.firstNotNullOfOrNull { it.year },
    ordered.mapNotNull { it.releaseDate?.takeIf(String::isNotBlank) }.maxOrNull(), ordered)
}.sortedWith(compareBy<CatalogAlbum> { catalogSortKey(it.title) }.thenBy { catalogSortKey(it.artist) }.thenBy { it.key.stableId })

/** An album owned by another artist that still credits this artist on at least one track. */
internal data class ArtistAlbumAppearance(
  val album: CatalogAlbum,
  val tracks: List<CatalogTrack>,
)

internal data class ArtistAlbumCollections(
  val owned: List<CatalogAlbum>,
  val collaborations: List<ArtistAlbumAppearance>,
  val appearsOn: List<ArtistAlbumAppearance>,
)

/** Album-level owners, independent of who guests on an individual track. */
internal fun albumOwnerNames(album: CatalogAlbum): List<String> {
  val first = album.tracks.firstOrNull() ?: return splitArtistNames(album.artist)
  val owners = albumArtistCredits(first)
    .filter { roleOwnsRelease(it.role) }
    .map { it.name.trim() }
    .filter { it.isNotBlank() }
    .distinctBy(::catalogName)
  if (owners.isNotEmpty()) return owners
  return splitArtistNames(first.albumArtist.ifBlank { first.artist })
}

internal fun albumBelongsToArtist(album: CatalogAlbum, artist: String): Boolean {
  val key = catalogName(artist)
  return key.isNotBlank() && albumOwnerNames(album).any { catalogName(it) == key }
}

/** Albums actually owned by the artist, for artist cards and counts. */
internal fun ownedArtistAlbums(artist: String, tracks: List<CatalogTrack>): List<CatalogAlbum> =
  catalogAlbums(tracks).filter { albumBelongsToArtist(it, artist) }

/**
 * Split an artist's catalog albums from albums by other owners where the artist
 * is a track collaborator (not featured) or a featured guest. `tracks` should
 * be the full catalog where available so an appearance carries the complete
 * album when opened.
 */
internal fun artistAlbumCollections(artist: String, tracks: List<CatalogTrack>): ArtistAlbumCollections {
  val key = catalogName(artist)
  if (key.isBlank()) return ArtistAlbumCollections(emptyList(), emptyList(), emptyList())
  val albums = catalogAlbums(tracks)
  val owned = albums.filter { albumBelongsToArtist(it, artist) }
  val collaborations = mutableListOf<ArtistAlbumAppearance>()
  val appearsOn = mutableListOf<ArtistAlbumAppearance>()
  for (album in albums) {
    if (albumBelongsToArtist(album, artist)) continue
    val credited = album.tracks.filter { track ->
      performerCredits(track).any { catalogName(it.name) == key }
    }
    if (credited.isEmpty()) continue
    val nonFeatured = album.tracks.any { track ->
      performerCredits(track).any { catalogName(it.name) == key && !roleIsFeatured(it.role) }
    }
    val appearance = ArtistAlbumAppearance(album, credited)
    if (nonFeatured) collaborations += appearance else appearsOn += appearance
  }
  val order = compareBy<ArtistAlbumAppearance>(
    { catalogSortKey(it.album.title) },
    { catalogSortKey(it.album.artist) },
    { it.album.key.stableId },
  )
  return ArtistAlbumCollections(owned, collaborations.sortedWith(order), appearsOn.sortedWith(order))
}

/** Structured album-artist credits, reconciling comma-separated joint billing. */
internal fun albumArtistCredits(track: CatalogTrack): List<ArtistCredit> {
  val stored = normalizedCreditRoles(track.albumArtistCredits.credits)
  if (stored.isNotEmpty()) return stored.map(::canonicalArtistCredit)
  val raw = track.albumArtist.trim()
  if (raw.isEmpty()) return performerCredits(track).map(::canonicalArtistCredit)
  val direct = performerCreditsForRaw(raw, "").map(::canonicalArtistCredit)
  val directOwners = direct.filter { roleOwnsRelease(it.role) }
  if (directOwners.size != 1) return direct
  val performers = performerCredits(track).filter { roleOwnsRelease(it.role) }
  if (performers.size <= 1) return direct
  val combined = raw.lowercase(Locale.ROOT)
  if (!performers.all { combined.contains(catalogName(it.name)) }) return direct
  val last = performers.lastIndex
  return performers.mapIndexed { index, credit ->
    credit.copy(
      role = "collaborator",
      joinPhrase = if (index == last) "" else LOCAL_CREDIT_JOIN,
    )
  }
}

/** Presentation subtitle for an appearance row: owner and credited track titles. */
internal fun appearanceSummary(appearance: ArtistAlbumAppearance): String {
  val owner = appearance.album.artist.trim().ifBlank { "Unknown artist" }
  val titles = appearance.tracks.map { it.title.trim() }
    .filter { it.isNotEmpty() }
    .distinctBy(::catalogName)
  return if (titles.isEmpty()) owner else "$owner \u00b7 ${titles.joinToString(", ")}"
}
// Several tagging tools store multiple performers as one
// semicolon-separated value. A semicolon is the only unconditional delimiter:
// commas are part of many legitimate names.
internal fun splitArtistNames(value: String): List<String> =
  value.split(';').map(String::trim).filter { it.isNotBlank() }.distinctBy(::catalogName)


private fun normalizeAffiliationIdentity(name: String): String {
  val trimmed = name.trim()
  val idx = trimmed.lastIndexOf(" of ")
  if (idx <= 0) return trimmed
  val left = trimmed.substring(0, idx).trim()
  val right = trimmed.substring(idx + 4).trim()
  val words = right.split(Regex("\\s+")).filter { it.isNotBlank() }
  if (left.isEmpty() || right.isEmpty() || words.size > 4 || right.contains(';') || right.contains('&') || right.contains(',')) return trimmed
  return left
}

private fun hasNonLatinLetter(value: String): Boolean {
  var offset = 0
  while (offset < value.length) {
    val codePoint = value.codePointAt(offset)
    if (Character.isLetter(codePoint)) {
      val script = Character.UnicodeScript.of(codePoint)
      if (script != Character.UnicodeScript.LATIN &&
        script != Character.UnicodeScript.COMMON &&
        script != Character.UnicodeScript.INHERITED
      ) return true
    }
    offset += Character.charCount(codePoint)
  }
  return false
}

private fun isLatinName(value: String): Boolean {
  var hasLatin = false
  var offset = 0
  while (offset < value.length) {
    val codePoint = value.codePointAt(offset)
    if (Character.isLetter(codePoint)) {
      if (Character.UnicodeScript.of(codePoint) != Character.UnicodeScript.LATIN) return false
      hasLatin = true
    }
    offset += Character.charCount(codePoint)
  }
  return hasLatin
}

/**
 * Artist pages and sorting use a Latin printed credit when MusicBrainz stores
 * the identity in another script (for example 류진 / RYUJIN or 리아 / LIA).
 * The native name stays available for search through the raw credit list.
 */
internal fun artistCreditDisplayName(credit: ArtistCredit): String {
  val identity = credit.name.trim()
  val credited = credit.creditedName.trim()
  if (identity.isNotEmpty() && credited.isNotEmpty() &&
    hasNonLatinLetter(identity) && isLatinName(credited)
  ) return credited
  return identity.ifEmpty { credited }
}

private fun canonicalArtistCredit(credit: ArtistCredit): ArtistCredit {
  val display = artistCreditDisplayName(credit)
  return if (display == credit.name) credit else credit.copy(name = display)
}

private fun splitCommaParts(value: String): List<String> =
  value.split(',').map(String::trim).filter { it.isNotEmpty() }

private fun titleParentheticals(title: String): List<String> {
  val result = mutableListOf<String>()
  var index = 0
  while (index < title.length) {
    val open = title[index]
    if (open == '(' || open == '[') {
      val close = if (open == '(') ')' else ']'
      val end = title.indexOf(close, index + 1)
      if (end > index) {
        val inner = title.substring(index + 1, end).trim()
        if (inner.isNotEmpty()) result += inner
        index = end + 1
        continue
      }
    }
    index++
  }
  return result
}

private fun commaCreditHasEvidence(
  parts: List<String>,
  title: String,
  albumArtist: String,
): Boolean {
  val album = albumArtist.trim()
  if (album.isNotEmpty() && parts.any { catalogName(it) == catalogName(album) }) return true
  for (inner in titleParentheticals(title)) {
    val lower = inner.trim().lowercase(Locale.ROOT)
    for (marker in listOf("with ", "prod.", "prod ", "produced by ")) {
      if (!lower.startsWith(marker)) continue
      val phrase = lower.removePrefix(marker).trim()
      if (phrase.isNotEmpty() && parts.drop(1).any { titleContainsCreditName(phrase, it) }) return true
    }
  }
  return false
}

private fun expandCommaCollaborations(
  credits: List<ArtistCredit>,
  title: String,
  albumArtist: String,
): List<ArtistCredit> {
  val expanded = mutableListOf<ArtistCredit>()
  var changed = false
  for (credit in credits) {
    if (credit.source != "local_tags" || ',' !in credit.name) {
      expanded += credit
      continue
    }
    val parts = splitCommaParts(credit.name)
    if (parts.size < 2 || !commaCreditHasEvidence(parts, title, albumArtist)) {
      expanded += credit
      continue
    }
    changed = true
    parts.forEachIndexed { index, part ->
      expanded += credit.copy(
        name = part,
        creditedName = part,
        joinPhrase = if (index == parts.lastIndex) credit.joinPhrase else ", ",
      )
    }
  }
  return if (changed) normalizedCreditRoles(expanded) else expanded
}
private val leadingFeaturedRegex = Regex(
  "^(feat\\.?|ft\\.?|featuring)\\s+(.+)$",
  RegexOption.IGNORE_CASE,
)
private val inlineFeaturedRegex = Regex(
  "^(.+?)\\s+(feat\\.?|ft\\.?|featuring)\\s+(.+)$",
  RegexOption.IGNORE_CASE,
)
private val titleFeaturedMarker = Regex(
  "\\((?:feat\\.?|ft\\.?|featuring)\\s+([^)]+)\\)|\\[(?:feat\\.?|ft\\.?|featuring)\\s+([^\\]]+)\\]",
  RegexOption.IGNORE_CASE,
)
private const val LOCAL_CREDIT_JOIN = " \u00b7 "

/** A stored credit label is presentation text: never expose the local `;` separator. */
internal fun displayCreditText(value: String): String =
  if (';' in value) splitArtistNames(value).joinToString(LOCAL_CREDIT_JOIN) else value

/**
 * Normalize a stored join phrase for presentation. Resolver/user-correction
 * entries may carry `;` as their join; that is the shared model's separator,
 * not a glyph the interface may show.
 */
internal fun displayCreditJoin(joinPhrase: String): String {
  val separated = if (';' in joinPhrase) {
    val words = joinPhrase.split(';').map(String::trim).filter { it.isNotEmpty() }
    if (words.isEmpty()) LOCAL_CREDIT_JOIN else words.joinToString(LOCAL_CREDIT_JOIN)
  } else joinPhrase
  val trimmed = separated.trim().lowercase(Locale.ROOT)
  if (trimmed in FEATURE_JOIN_FORMS) return " ${CreditDisplayPreferences.featureMarker} "
  return separated
}

private val FEATURE_JOIN_FORMS = setOf("feat", "feat.", "ft", "ft.", "featuring")

/** Canonical parsed joins always use feat.; the display preference rewrites them. */
private fun featureJoin(marker: String): String = " feat. "

private fun featuredPhraseFromTitle(title: String): String? {
  val match = titleFeaturedMarker.find(title) ?: return null
  return (match.groupValues[1].ifBlank { match.groupValues[2] }).trim().ifBlank { null }
}

private fun titleContainsCreditName(featured: String, name: String): Boolean {
  val haystack = featured.lowercase(Locale.ROOT)
  val needle = name.trim().lowercase(Locale.ROOT)
  if (needle.isEmpty()) return false
  var offset = 0
  while (offset < haystack.length) {
    val found = haystack.indexOf(needle, offset)
    if (found < 0) return false
    val before = haystack.getOrNull(found - 1)
    val after = haystack.getOrNull(found + needle.length)
    val boundary = { value: Char? -> value == null || !value.isLetterOrDigit() }
    if (boundary(before) && boundary(after)) return true
    offset = found + needle.length
  }
  return false
}

/**
 * Use an explicit `(feat. ...)` title suffix only as evidence for trailing
 * artist-credit roles. The title string and raw artist tag stay untouched;
 * matching trailing credits become Featured and render as `feat.` / `&`
 * instead of flat joins.
 */
private fun inferTitleFeaturedCredits(credits: List<ArtistCredit>, title: String): List<ArtistCredit> {
  if (credits.size < 2) return credits
  val featured = featuredPhraseFromTitle(title) ?: return credits
  var changed = false
  val marked = credits.mapIndexed { index, credit ->
    if (index > 0 && (
        titleContainsCreditName(featured, credit.creditedName.ifBlank { credit.name }) ||
          titleContainsCreditName(featured, credit.name)
        )
    ) {
      changed = true
      credit.copy(role = "featured")
    } else {
      credit
    }
  }
  if (!changed) return credits
  val joined = marked.mapIndexed { index, credit ->
    val next = marked.getOrNull(index + 1)
    val currentFeatured = roleIsFeatured(credit.role)
    val nextFeatured = next?.let { roleIsFeatured(it.role) } == true
    val join = when {
      index == marked.lastIndex -> ""
      currentFeatured && nextFeatured -> if (index + 1 == marked.lastIndex) " & " else ", "
      nextFeatured -> " feat. "
      currentFeatured -> " feat. "
      else -> credit.joinPhrase
    }
    credit.copy(joinPhrase = join)
  }
  return normalizedCreditRoles(joined)
}

private fun performerCreditsForRaw(
  raw: String,
  title: String,
  albumArtist: String = "",
): List<ArtistCredit> {
  if (raw.trim().isEmpty()) return emptyList()
  val parts = splitArtistNames(raw)
  val recovered = mutableListOf<ArtistCredit>()
  for (part in parts) {
    val trimmed = part.trim()
    val leading = leadingFeaturedRegex.matchEntire(trimmed)
    if (leading != null) {
      val marker = leading.groupValues[1]
      val nameRaw = leading.groupValues[2].trim()
      val name = normalizeAffiliationIdentity(nameRaw)
      if (recovered.isNotEmpty()) {
        val previous = recovered[recovered.lastIndex]
        recovered[recovered.lastIndex] = previous.copy(joinPhrase = featureJoin(marker))
      }
      recovered += ArtistCredit(name = name, creditedName = nameRaw, joinPhrase = "", role = "featured")
      continue
    }
    val inline = inlineFeaturedRegex.matchEntire(trimmed)
    if (inline != null) {
      val lead = inline.groupValues[1].trim()
      val marker = inline.groupValues[2]
      val guestRaw = inline.groupValues[3].trim()
      val guestIdentity = normalizeAffiliationIdentity(guestRaw)
      recovered += ArtistCredit(name = lead, joinPhrase = featureJoin(marker), role = "main")
      recovered += ArtistCredit(name = guestIdentity, creditedName = guestRaw, joinPhrase = "", role = "featured")
    } else {
      recovered += ArtistCredit(name = trimmed, joinPhrase = "", role = "main")
    }
  }
  val seen = HashSet<String>()
  val deduped = normalizedCreditRoles(recovered.filter { seen.add(catalogName(it.name)) })
  val normalised = deduped.mapIndexed { index, credit ->
    val currentFeatured = roleIsFeatured(credit.role)
    val next = deduped.getOrNull(index + 1)
    val nextFeatured = next?.let { roleIsFeatured(it.role) } == true
    val join = when {
      index == deduped.lastIndex -> ""
      nextFeatured && !currentFeatured -> " feat. "
      currentFeatured && nextFeatured -> if (index + 2 == deduped.size) " & " else ", "
      else -> LOCAL_CREDIT_JOIN
    }
    credit.copy(joinPhrase = join)
  }
  val titled = inferTitleFeaturedCredits(normalised, title)
  return expandCommaCollaborations(titled, title, albumArtist).map(::canonicalArtistCredit)
}

/** Recover explicit local credits from catalogs predating structured roles. */
internal fun performerCredits(track: CatalogTrack): List<ArtistCredit> {
  val stored = normalizedCreditRoles(track.artistCredits.credits)
  val base = if (stored.size > 1) {
    if (stored.all { it.source == "local_tags" }) {
      inferTitleFeaturedCredits(stored, track.title)
    } else {
      stored
    }
  } else {
    val single = stored.singleOrNull()
    if (single != null && single.source != "local_tags") {
      stored
    } else {
      val raw = single?.name?.takeIf { it.isNotBlank() }
        ?: track.artist.ifBlank { track.albumArtist }
      val trimmedRaw = raw.trim()
      if (single != null && splitArtistNames(raw).size == 1 &&
        inlineFeaturedRegex.matchEntire(trimmedRaw) == null &&
        leadingFeaturedRegex.matchEntire(trimmedRaw) == null
      ) stored else performerCreditsForRaw(raw, track.title, track.albumArtist)
    }
  }
  return expandCommaCollaborations(base, track.title, track.albumArtist)
    .map(::canonicalArtistCredit)
}

// The artist index is about primary performers. Featured credits remain in
// `displayArtistNames` below so player and album credits never lose them.
internal fun artistNames(track: CatalogTrack): List<String> {
  val credits = performerCredits(track)
  val primary = credits.filter { !it.role.equals("featured", ignoreCase = true) }
  val chosen = primary.ifEmpty { credits }
  return chosen.map { it.name }
    .filter { it.isNotBlank() }.distinctBy(::catalogName)
    .ifEmpty { listOf("") }
}

/** Every written credit, including featured performers, for display surfaces. */
internal fun displayArtistNames(track: CatalogTrack): List<String> =
  performerCredits(track).map { it.name }
    .filter { it.isNotBlank() }.distinctBy(::catalogName)
    .ifEmpty { listOf("") }

/** Every credited artist/group in presentation form, one chip per identity. */
internal fun trackPerformerChipNames(track: CatalogTrack): List<String> =
  performerCredits(track)
    .map { displayCreditText(it.creditedName.ifBlank { it.name }) }
    .map(String::trim)
    .filter { it.isNotBlank() }
    .distinctBy(::catalogName)
    .ifEmpty { listOf(displayCreditText(displayArtist(track)).ifBlank { "Unknown artist" }) }

/** MusicBrainz performer strings normalized to unique display chips. */
internal fun creditPerformerChipNames(performers: List<String>): List<String> =
  performers
    .flatMap { performer ->
      if (';' in performer) splitArtistNames(performer) else listOf(performer.trim())
    }
    .map(::displayCreditText)
    .map(String::trim)
    .filter { it.isNotBlank() }
    .distinctBy(::catalogName)

internal data class ArtistCreditSegment(val text: String, val artist: String? = null)

/**
 * One ordered credit line with its original join words. A collaborator is its
 * own clickable segment; `feat.`, `×`, `&` and comma separators remain text
 * between those segments.
 */
internal fun displayCreditSegments(track: CatalogTrack): List<ArtistCreditSegment> {
  val credits = performerCredits(track)
  val segments = mutableListOf<ArtistCreditSegment>()
  credits.forEachIndexed { index, credit ->
    segments += ArtistCreditSegment(
      displayCreditText(credit.creditedName.ifBlank { credit.name }),
      credit.name,
    )
    if (index < credits.lastIndex) {
      segments += ArtistCreditSegment(
        displayCreditJoin(credit.joinPhrase).ifBlank { LOCAL_CREDIT_JOIN },
      )
    }
  }
  return segments.ifEmpty { listOf(ArtistCreditSegment("Unknown artist")) }
}
internal fun artistCredits(track: CatalogTrack): List<String> =
  (performerCredits(track).map { it.name } + albumArtistCredits(track).map { it.name })
    .filter { it.isNotBlank() }
    .distinctBy(::catalogName).ifEmpty { listOf("") }
internal fun displayArtist(track: CatalogTrack): String {
  val structured = performerCredits(track).joinToString("") { credit ->
    displayCreditText(credit.creditedName.ifBlank { credit.name }) +
      displayCreditJoin(credit.joinPhrase)
  }.trim()
  val candidate = structured.ifBlank { track.displayArtist }
    .ifBlank { track.artist }
    .ifBlank { track.albumArtist }
  // A semicolon is the shared model's local separator, never display text.
  val names = splitArtistNames(candidate)
  return if (';' in candidate) names.joinToString(LOCAL_CREDIT_JOIN) else candidate
}
internal fun primaryArtistName(track: CatalogTrack): String =
  performerCredits(track).firstOrNull()?.name?.takeIf { it.isNotBlank() }
    ?: track.artist.ifBlank { track.albumArtist }
internal fun displayAlbumArtist(track: CatalogTrack): String {
  val structured = albumArtistCredits(track).joinToString("") { credit ->
    displayCreditText(credit.creditedName.ifBlank { credit.name }) +
      displayCreditJoin(credit.joinPhrase)
  }.trim()
  val candidate = structured.ifBlank { track.displayAlbumArtist }
    .ifBlank { track.albumArtist }
    .ifBlank { displayArtist(track) }
  val names = splitArtistNames(candidate)
  return if (';' in candidate) names.joinToString(LOCAL_CREDIT_JOIN) else candidate
}
internal fun catalogArtists(
  tracks: List<CatalogTrack>,
  ignoreLeadingArticles: Boolean = true,
): List<CatalogArtist> = tracks
  .flatMap { track -> artistNames(track).map { it to track } }
  .groupBy { catalogName(it.first) }.map { (key, entries) ->
    CatalogArtist(key, entries.first().first.ifBlank { "Unknown artist" }, entries.map { it.second })
  }.sortedWith(
    compareBy<CatalogArtist> { artistSortKey(it.name, ignoreLeadingArticles) }
      .thenBy { it.key },
  )

/** Match an artist card by its display name or any written credit alias. */
internal fun catalogArtistMatches(artist: CatalogArtist, query: String): Boolean {
  if (catalogSearchMatches(artist.name, query)) return true
  val term = query.trim()
  if (term.isEmpty()) return true
  return artist.tracks.any { track ->
    track.artistCredits.credits.any { credit ->
      catalogSearchMatches(credit.name, term) ||
        (credit.creditedName.isNotBlank() && catalogSearchMatches(credit.creditedName, term))
    } ||
      performerCredits(track).any { credit ->
        catalogSearchMatches(credit.name, term) ||
          (credit.creditedName.isNotBlank() && catalogSearchMatches(credit.creditedName, term))
      }
  }
}

/** The time windows available for the Home artist ranking. */
enum class ArtistPlayWindow(val key: String, val label: String, val days: Long?) {
  Week("week", "7 days", 7),
  Month("month", "1 month", 30),
  Quarter("quarter", "3 months", 90),
  HalfYear("half_year", "6 months", 180),
  Year("year", "1 year", 365),
  AllTime("all_time", "All time", null);

  companion object {
    fun fromKey(value: String?): ArtistPlayWindow =
      entries.firstOrNull { it.key == value } ?: Month
  }
}

/**
 * Rank artists for Home. Recent windows use local play events; all-time uses the
 * host's lifetime play count. Zero-play artists fall back to lifetime plays and
 * then alphabetical order, so a new phone does not show an empty ranking.
 */
internal fun rankArtistsForHome(
  artists: List<CatalogArtist>,
  tracks: List<CatalogTrack>,
  playHistory: List<PlayEvent>,
  host: String,
  window: ArtistPlayWindow,
  now: Long = System.currentTimeMillis(),
  ignoreLeadingArticles: Boolean = true,
): List<CatalogArtist> {
  val lifetime = artists.associate { artist ->
    artist.key to artist.tracks.sumOf { it.playCount ?: 0 }
  }
  if (window == ArtistPlayWindow.AllTime) {
    return artists.sortedWith(
      compareByDescending<CatalogArtist> { lifetime[it.key] ?: 0 }
        .thenBy { artistSortKey(it.name, ignoreLeadingArticles) },
    )
  }
  val byId = tracks.associateBy { it.id }
  val cutoff = now - (window.days ?: 0L) * 24L * 60L * 60L * 1000L
  val recent = HashMap<String, Int>()
  for (event in playHistory) {
    if (event.playedAt < cutoff) continue
    if (event.host != host && event.host != RecentPlayStore.LOCAL_HOST) continue
    val track = byId[event.trackId] ?: continue
    for (name in artistNames(track)) {
      val key = catalogName(name)
      recent[key] = (recent[key] ?: 0) + 1
    }
  }
  return artists.sortedWith(
    compareByDescending<CatalogArtist> { recent[it.key] ?: 0 }
      .thenByDescending { lifetime[it.key] ?: 0 }
      .thenBy { artistSortKey(it.name, ignoreLeadingArticles) },
  )
}
internal fun songCount(count: Int): String = if (count == 1) "1 song" else "$count songs"
internal fun albumCount(count: Int): String = if (count == 1) "1 album" else "$count albums"

/**
 * One album-header formatter for phone and TV. A presentation change here must
 * apply to both surfaces rather than being copied into either screen.
 */
internal fun albumDetailMetadata(
  songTotal: Int,
  discTotal: Int,
  durationMs: Long?,
  year: Int?,
): String {
  val parts = mutableListOf(songCount(songTotal))
  if (discTotal > 1) parts.add("$discTotal discs")
  durationMs?.takeIf { it > 0 }?.let { parts.add(collectionDuration(it)) }
  year?.let { parts.add(it.toString()) }
  return parts.joinToString(" \u00b7 ")
}

internal fun albumDetailMetadata(tracks: List<CatalogTrack>, year: Int?): String =
  albumDetailMetadata(
    songTotal = tracks.size,
    discTotal = tracks.groupBy(::discNumber).size,
    durationMs = albumDurationMs(tracks),
    year = year,
  )

internal fun albumDurationMs(tracks: List<CatalogTrack>): Long? =
  if (tracks.isEmpty() || tracks.any { it.durationMs == null || it.durationMs <= 0 }) {
    null
  } else {
    tracks.sumOf { it.durationMs ?: 0 }
  }

internal fun collectionDuration(ms: Long): String {
  val totalSeconds = (ms / 1000).coerceAtLeast(0)
  val hours = totalSeconds / 3600
  val minutes = (totalSeconds % 3600) / 60
  val seconds = totalSeconds % 60
  return if (hours > 0) {
    "$hours:${minutes.toString().padStart(2, '0')}:${seconds.toString().padStart(2, '0')}"
  } else {
    "$minutes:${seconds.toString().padStart(2, '0')}"
  }
}

/** The artist card keeps one line: show albums only when there is more than one. */
internal fun artistSummary(albums: Int, songs: Int): String =
  if (albums > 1) "${albumCount(albums)} \u00b7 ${songCount(songs)}"
  else songCount(songs)
