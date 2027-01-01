package com.leaktechnologies.eternal.ui.main

internal data class ArtistActivityPeriod(
  val beginYear: Int?,
  val endYear: Int? = null,
  val present: Boolean = false,
)

internal data class ArtistMember(
  val name: String,
  val aliases: List<String> = emptyList(),
  val musicBrainzId: String? = null,
  val periods: List<ArtistActivityPeriod> = emptyList(),
  val former: Boolean = false,
)

internal data class ArtistRelationGroup(
  val group: String,
  val members: List<ArtistMember>,
  val periods: List<ArtistActivityPeriod> = emptyList(),
  val musicBrainzId: String? = null,
  val profileUrl: String? = null,
  val kind: String = "group",
  val parentGroup: String? = null,
)

internal object ArtistRelations {
  // Curated relations; expand as confirmed/imported from EternalDB.
  private val groups = listOf(
    ArtistRelationGroup(
      "DLB",
      listOf(
        ArtistMember("Buzsquez"),
        ArtistMember("romanov.dlb", aliases = listOf("Egor Romanov")),
        ArtistMember("godblessed_teo"),
        ArtistMember("Lolli"),
      ),
      musicBrainzId = "ba96e898-5d6d-49cd-924e-b785199bfd40",
      profileUrl = "https://m.vk.ru/officialdlb",
    ),
    ArtistRelationGroup(
      "BLACKPINK",
      listOf(
        ArtistMember("Jisoo"), ArtistMember("Jennie"), ArtistMember("Ros\u00e9"), ArtistMember("Lisa"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2016, present = true)),
    ),
    ArtistRelationGroup(
      "aespa",
      listOf(
        ArtistMember("KARINA"), ArtistMember("Giselle"), ArtistMember("WINTER"), ArtistMember("NINGNING"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2020, present = true)),
    ),
    ArtistRelationGroup(
      "ITZY",
      listOf(
        ArtistMember("Yeji"), ArtistMember("Lia"), ArtistMember("Ryujin"),
        ArtistMember("Chaeryeong"), ArtistMember("Yuna"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2019, present = true)),
    ),
    ArtistRelationGroup(
      "LE SSERAFIM",
      listOf(
        ArtistMember("Sakura"), ArtistMember("Kim Chaewon"), ArtistMember("Huh Yunjin"), ArtistMember("Kazuha"), ArtistMember("Hong Eunchae"),
        ArtistMember("Kim Garam", periods = listOf(ArtistActivityPeriod(beginYear = 2022, endYear = 2022)), former = true),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2022, present = true)),
    ),
    ArtistRelationGroup(
      "ILLIT",
      listOf(
        ArtistMember("Yunah"), ArtistMember("Minju"), ArtistMember("Moka"), ArtistMember("Wonhee"), ArtistMember("Iroha"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2024, present = true)),
    ),
    ArtistRelationGroup(
      "KATSEYE",
      listOf(
        ArtistMember("Sophia"), ArtistMember("Manon"), ArtistMember("Daniela"), ArtistMember("Lara"), ArtistMember("Megan"), ArtistMember("Yoonchae"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2024, present = true)),
    ),
    ArtistRelationGroup(
      "KISS OF LIFE",
      listOf(
        ArtistMember("Julie"), ArtistMember("Natty"), ArtistMember("Belle"), ArtistMember("Haneul"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2023, present = true)),
    ),
    ArtistRelationGroup(
      "no na",
      listOf(
        ArtistMember("Christy"), ArtistMember("Esther"), ArtistMember("Baila"), ArtistMember("Shazfa"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2025, present = true)),
    ),
    ArtistRelationGroup(
      "BABYMONSTER",
      listOf(
        ArtistMember("Ruka"), ArtistMember("Pharita"), ArtistMember("Asa"), ArtistMember("Ahyeon"), ArtistMember("Rami"), ArtistMember("Rora"), ArtistMember("Chiquita"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2023, present = true)),
    ),
    ArtistRelationGroup(
      "Ruka & Asa",
      listOf(ArtistMember("Ruka"), ArtistMember("Asa")),
      kind = "subgroup",
      parentGroup = "BABYMONSTER",
    ),
    ArtistRelationGroup(
      "2NE1",
      listOf(
        ArtistMember("CL"), ArtistMember("Bom"), ArtistMember("Dara"), ArtistMember("Minzy"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2009, endYear = 2016), ArtistActivityPeriod(beginYear = 2024, present = true)),
    ),
    ArtistRelationGroup(
      "BTS",
      listOf(
        ArtistMember("RM"), ArtistMember("Jin"), ArtistMember("SUGA"), ArtistMember("j-hope"),
        ArtistMember("Jimin"), ArtistMember("V"), ArtistMember("Jung Kook"),
      ),
      listOf(ArtistActivityPeriod(beginYear = 2013, present = true)),
    ),
  )

  data class RelationLink(val label: String, val artistName: String)

  /** Provider spelling variants that resolve to the same local artist profile. */
  private val providerAliases = mapOf(
    "buszquez" to "Buzsquez",
    "buzsquez" to "Buzsquez",
  )

  fun canonicalName(name: String): String =
    providerAliases[name.trim().lowercase()] ?: name.trim()

  fun memberOf(artist: String): List<String> {
    val key = norm(artist)
    return groups.filter { g -> g.members.any { matches(it, key) } }.map { it.group }
  }

  fun memberOfLinks(artist: String): List<RelationLink> {
    val key = norm(artist)
    return groups.filter { g -> g.kind == "group" && g.members.any { matches(it, key) } }.map { RelationLink(it.group, it.group) }
  }

  fun subgroupOfLinks(artist: String): List<RelationLink> {
    val key = norm(artist)
    return groups.filter { g -> g.kind == "subgroup" && g.members.any { matches(it, key) } }.map { RelationLink(it.group, it.group) }
  }

  fun subgroups(artist: String): List<RelationLink> {
    val key = norm(artist)
    val group = groups.firstOrNull { norm(it.group) == key && it.kind == "group" } ?: return emptyList()
    return groups.filter { it.kind == "subgroup" && norm(it.parentGroup.orEmpty()) == norm(group.group) }
      .map { RelationLink(it.group, it.group) }
  }

  fun membersOf(artist: String): List<String> {
    val key = norm(artist)
    val group = groupFor(key) ?: return emptyList()
    return if (norm(group.group) == key) group.members.map { displayMember(it) }
    else group.members.filterNot { matches(it, key) }.map { displayMember(it) }
  }

  fun memberLinks(artist: String): List<RelationLink> {
    val key = norm(artist)
    val group = groupFor(key) ?: return emptyList()
    // Show member list on the group page only; member pages show "Member of".
    if (norm(group.group) != key) return emptyList()
    return group.members.map { RelationLink(displayMember(it), it.name) }
  }

  fun activeYears(artist: String): String? {
    val key = norm(artist)
    val group = groups.firstOrNull { norm(it.group) == key } ?: return null
    if (group.periods.isEmpty()) return null
    return group.periods.joinToString(", ") { formatPeriod(it) }
  }

  fun musicBrainzUrl(artist: String): String? {
    val key = norm(artist)
    val group = groups.firstOrNull { norm(it.group) == key }
    if (group?.musicBrainzId != null) return "https://musicbrainz.org/artist/${group.musicBrainzId}"
    val member = groups.flatMap { it.members }.firstOrNull { matches(it, key) }
    return member?.musicBrainzId?.let { "https://musicbrainz.org/artist/$it" }
  }

  fun profileUrl(artist: String): String? {
    val key = norm(artist)
    val group = groups.firstOrNull { norm(it.group) == key }
    if (group?.profileUrl != null) return group.profileUrl
    val member = groups.flatMap { it.members }.firstOrNull { matches(it, key) }
    return null
  }

  private fun displayMember(member: ArtistMember): String {
    val base = if (member.aliases.isEmpty()) member.name else "${member.name} (${member.aliases.joinToString(" / ")})"
    val tenure = member.periods.takeIf { it.isNotEmpty() }?.joinToString(", ") { formatPeriod(it) }
    return when {
      member.former && tenure != null -> "$base (former, $tenure)"
      member.former -> "$base (former)"
      tenure != null -> "$base ($tenure)"
      else -> base
    }
  }

  private fun formatPeriod(period: ArtistActivityPeriod): String {
    val start = period.beginYear?.toString() ?: "?"
    val end = when {
      period.present -> "present"
      period.endYear != null -> period.endYear.toString()
      else -> "?"
    }
    return if (end != "present" && start == end) start else "$start\u2013$end"
  }

  private fun matches(member: ArtistMember, key: String): Boolean {
    val normalized = norm(canonicalName(key))
    return norm(member.name) == normalized ||
      member.aliases.any { norm(it) == normalized } ||
      norm(canonicalName(member.name)) == normalized
  }

  private fun groupFor(key: String): ArtistRelationGroup? {
    return groups.firstOrNull { norm(it.group) == key }
      ?: groups.firstOrNull { g -> g.members.any { matches(it, key) } }
  }

  private fun norm(value: String): String = value.trim().lowercase()
}
