package com.leaktechnologies.eternal.data

import org.junit.Assert.assertEquals
import org.junit.Test

class LyricsPerformerTest {
  @Test fun wordPerformerOverridesLinePerformer() {
    val line = LyricsLine(
      performerIds = listOf("both"),
      words = listOf(
        LyricsWord(text = "Ada ", performerIds = listOf("ada")),
        LyricsWord(text = "and Rio"),
      ),
    )
    assertEquals(listOf("ada"), line.activePerformerIds(0))
    assertEquals(listOf("both"), line.activePerformerIds(1))
    assertEquals(listOf("both"), line.activePerformerIds())
  }

  @Test fun linePerformerIsUsedWithoutWordOverride() {
    val line = LyricsLine(performerIds = listOf("jennie"))
    assertEquals(listOf("jennie"), line.activePerformerIds(0))
  }

  @Test fun performersAreGroupedByAct() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "lsf", name = "LE SSERAFIM", kind = "group"),
        LyricsPerformer(id = "sakura", name = "Sakura", groupId = "lsf"),
        LyricsPerformer(id = "chaewon", name = "Chaewon", groupId = "lsf"),
        LyricsPerformer(id = "illit", name = "ILLIT", kind = "group"),
        LyricsPerformer(id = "yunah", name = "Yunah", groupId = "illit"),
      ),
    )
    val groups = document.performerGroups()
    assertEquals(listOf("lsf", "illit"), groups.map { it.id })
    assertEquals(listOf("Sakura", "Chaewon"), groups[0].performers.map { it.name })
    assertEquals(listOf("Yunah"), groups[1].performers.map { it.name })
  }

  @Test fun harmonySubsetDoesNotExpandToTheWholeGroup() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "lsf", name = "LE SSERAFIM", kind = "group"),
        LyricsPerformer(id = "sakura", name = "Sakura", groupId = "lsf"),
        LyricsPerformer(id = "chaewon", name = "Chaewon", groupId = "lsf"),
      ),
    )
    assertEquals(
      listOf("sakura"),
      document.expandPerformerIds(listOf("sakura")),
    )
    assertEquals(
      listOf("lsf", "sakura", "chaewon"),
      document.expandPerformerIds(listOf("lsf")),
    )
  }

  @Test fun aSoloOrHarmonyMemberKeepsTheActActive() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "aespa", name = "aespa", kind = "group"),
        LyricsPerformer(id = "karina", name = "Karina", groupId = "aespa"),
        LyricsPerformer(id = "giselle", name = "Giselle", groupId = "aespa"),
        LyricsPerformer(id = "winter", name = "Winter", groupId = "aespa"),
        LyricsPerformer(id = "ningning", name = "Ningning", groupId = "aespa"),
      ),
    )
    assertEquals(setOf("aespa"), document.activeGroupIds(listOf("winter")))
    assertEquals(setOf("aespa"), document.activeGroupIds(listOf("ningning", "winter")))
  }

  @Test fun theActiveActAndMemberMoveToTheFrontOfTheLegend() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "lsf", name = "LE SSERAFIM", kind = "group"),
        LyricsPerformer(id = "sakura", name = "Sakura", groupId = "lsf"),
        LyricsPerformer(id = "chaewon", name = "Chaewon", groupId = "lsf"),
        LyricsPerformer(id = "katseye", name = "KATSEYE", kind = "group"),
        LyricsPerformer(id = "yoonchae", name = "Yoonchae", groupId = "katseye"),
        LyricsPerformer(id = "daniela", name = "Daniela", groupId = "katseye"),
      ),
      lines = listOf(
        LyricsLine(performerIds = listOf("sakura", "chaewon")),
        LyricsLine(performerIds = listOf("yoonchae", "daniela")),
      ),
    )
    val ordered = document.orderedPerformerGroups(listOf("yoonchae"))
    assertEquals(listOf("katseye", "lsf"), ordered.map { it.id })
    assertEquals(listOf("Yoonchae", "Daniela"), ordered.first().performers.map { it.name })
  }

  @Test fun theActiveMemberIsFirstWithoutMovingTheOtherAct() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "lsf", name = "LE SSERAFIM", kind = "group"),
        LyricsPerformer(id = "sakura", name = "Sakura", groupId = "lsf"),
        LyricsPerformer(id = "chaewon", name = "Chaewon", groupId = "lsf"),
      ),
      lines = listOf(
        LyricsLine(performerIds = listOf("sakura", "chaewon")),
      ),
    )
    val ordered = document.orderedPerformerGroups(listOf("chaewon"))
    assertEquals(listOf("Chaewon", "Sakura"), ordered.first().performers.map { it.name })
  }

  @Test fun aDuetHidesMembersWhoHaveNoLines() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "aespa", name = "aespa", kind = "group"),
        LyricsPerformer(id = "karina", name = "Karina", groupId = "aespa"),
        LyricsPerformer(id = "giselle", name = "Giselle", groupId = "aespa"),
        LyricsPerformer(id = "winter", name = "Winter", groupId = "aespa"),
        LyricsPerformer(id = "ningning", name = "Ningning", groupId = "aespa"),
      ),
      lines = listOf(
        LyricsLine(performerIds = listOf("winter")),
        LyricsLine(performerIds = listOf("karina")),
      ),
    )
    val ordered = document.orderedPerformerGroups(listOf("winter"))
    assertEquals(listOf("aespa"), ordered.map { it.id })
    assertEquals(listOf("Winter", "Karina"), ordered.single().performers.map { it.name })
    assertEquals(setOf("karina", "winter"), document.performerIdsWithLines())
  }

  @Test fun aGroupLineIncludesItsMembersInTheLegend() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "aespa", name = "aespa", kind = "group"),
        LyricsPerformer(id = "karina", name = "Karina", groupId = "aespa"),
        LyricsPerformer(id = "winter", name = "Winter", groupId = "aespa"),
      ),
      lines = listOf(LyricsLine(performerIds = listOf("aespa"))),
    )
    assertEquals(setOf("aespa", "karina", "winter"), document.performerIdsWithLines())
    assertEquals(
      listOf("Karina", "Winter"),
      document.orderedPerformerGroups(listOf("aespa")).single().performers.map { it.name },
    )
  }

  @Test fun aNeutralLineKeepsOneActActiveWithoutGuessingMembers() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "aespa", name = "aespa", kind = "group"),
        LyricsPerformer(id = "winter", name = "Winter", groupId = "aespa"),
        LyricsPerformer(id = "ningning", name = "Ningning", groupId = "aespa"),
      ),
    )
    assertEquals(setOf("aespa"), document.activeGroupIds(emptyList()))
  }

  @Test fun aNeutralLineDoesNotGuessBetweenSeveralActs() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "lsf", name = "LE SSERAFIM", kind = "group"),
        LyricsPerformer(id = "sakura", name = "Sakura", groupId = "lsf"),
        LyricsPerformer(id = "illit", name = "ILLIT", kind = "group"),
        LyricsPerformer(id = "yunah", name = "Yunah", groupId = "illit"),
      ),
    )
    assertEquals(emptySet<String>(), document.activeGroupIds(emptyList()))
  }

  @Test fun performerRegistryResolvesById() {
    val document = LyricsDocument(
      performers = listOf(
        LyricsPerformer(id = "jennie", name = "Jennie"),
        LyricsPerformer(id = "lisa", name = "Lisa"),
      ),
    )
    assertEquals("Lisa", document.performer("lisa")?.name)
    assertEquals(null, document.performer("missing"))
  }
}
