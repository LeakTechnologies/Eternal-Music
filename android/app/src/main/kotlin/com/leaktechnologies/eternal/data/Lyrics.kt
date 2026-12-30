package com.leaktechnologies.eternal.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class LyricsPerformer(
  val id: String = "",
  val name: String = "",
  val kind: String = "person",
  @SerialName("group_id") val groupId: String? = null,
)

@Serializable
data class LyricsWord(
  @SerialName("start_ms") val startMs: Long = 0,
  @SerialName("end_ms") val endMs: Long? = null,
  val text: String = "",
  @SerialName("performer_ids") val performerIds: List<String> = emptyList(),
)

@Serializable
data class LyricsLine(
  @SerialName("start_ms") val startMs: Long = 0,
  val text: String = "",
  val words: List<LyricsWord> = emptyList(),
  @SerialName("performer_ids") val performerIds: List<String> = emptyList(),
  val role: String? = null,
)

@Serializable
data class LyricsDocument(
  val source: String = "",
  val synced: Boolean = false,
  val instrumental: Boolean = false,
  val plain: String = "",
  val lines: List<LyricsLine> = emptyList(),
  val performers: List<LyricsPerformer> = emptyList(),
  @SerialName("offset_ms") val offsetMs: Long = 0,
  @SerialName("provider_id") val providerId: Long? = null,
  val attribution: String = "",
  @SerialName("duration_ms") val durationMs: Long? = null,
)

@Serializable
data class LyricsReply(
  val status: String = "",
  val document: LyricsDocument? = null,
)

/**
 * Performers active for a line, or for one word when it overrides the line.
 * The legend and the line renderer share this rule so they cannot disagree.
 */
fun LyricsLine.activePerformerIds(activeWordIndex: Int = -1): List<String> {
  if (activeWordIndex in words.indices) {
    val wordIds = words[activeWordIndex].performerIds
    if (wordIds.isNotEmpty()) return wordIds
  }
  return performerIds
}

fun LyricsDocument.performer(id: String): LyricsPerformer? =
  performers.firstOrNull { it.id == id }

data class PerformerGroup(
  val id: String,
  val name: String,
  val performers: List<LyricsPerformer>,
)

/** Every performer with at least one line or word assignment. */
fun LyricsDocument.performerIdsWithLines(): Set<String> {
  val ids = lines.flatMap { line ->
    line.performerIds + line.words.flatMap { it.performerIds }
  }.filter { it.isNotBlank() }
  return expandPerformerIds(ids).toSet()
}

/** Chips grouped by the act performing on a multi-group song. */
fun LyricsDocument.performerGroups(): List<PerformerGroup> {
  val groups = linkedMapOf<String, MutableList<LyricsPerformer>>()
  performers.filter { it.kind == "group" }.forEach { groups[it.id] = mutableListOf() }
  performers.filter { it.kind != "group" }.forEach { performer ->
    val groupId = performer.groupId.orEmpty()
    groups.getOrPut(groupId) { mutableListOf() }.add(performer)
  }
  return groups.map { (id, members) ->
    PerformerGroup(
      id = id,
      name = performers.firstOrNull { it.id == id }?.name
        ?: if (id.isBlank()) "Performers" else id,
      performers = members,
    )
  }
}

/**
 * Legend order with the act and members for the current line first. Performers
 * without a line or word credit are omitted, so a duet does not display the
 * rest of the group as inactive chips.
 */
fun LyricsDocument.orderedPerformerGroups(
  activePerformerIds: Collection<String>,
): List<PerformerGroup> {
  val active = activePerformerIds.toSet()
  val performing = performerIdsWithLines()
  return performerGroups()
    .mapNotNull { group ->
      val members = group.performers.filter { it.id in performing }
      val groupHasLine = group.id in performing
      if (!groupHasLine && members.isEmpty()) null
      else group.copy(performers = members)
    }
    .sortedByDescending { group ->
      group.id in active || group.performers.any { it.id in active }
    }
    .map { group ->
      group.copy(
        performers = group.performers.sortedByDescending { it.id in active },
      )
    }
}

/**
 * Acts to mark active in the legend. A group is active when the group itself or
 * any of its members is singing. On a neutral line with exactly one act, the act
 * stays active as context while its individual member chips remain neutral.
 */
fun LyricsDocument.activeGroupIds(activePerformerIds: Collection<String>): Set<String> {
  val active = activePerformerIds.toSet()
  val groups = performerGroups()
  val result = groups
    .filter { group ->
      group.id.isNotBlank() &&
        (group.id in active || group.performers.any { it.id in active })
    }
    .mapTo(mutableSetOf()) { it.id }
  if (active.isEmpty()) {
    val named = groups.filter { it.id.isNotBlank() }
    if (named.size == 1) result += named.first().id
  }
  return result
}

/**
 * A group-level line highlights the group and every member. A member-level
 * harmony line highlights only the listed members.
 */
fun LyricsDocument.expandPerformerIds(ids: List<String>): List<String> {
  val membersByGroup = performers
    .filter { !it.groupId.isNullOrBlank() && it.kind != "group" }
    .groupBy { it.groupId.orEmpty() }
  return ids.flatMap { id ->
    val members = membersByGroup[id]
    if (members.isNullOrEmpty()) listOf(id) else listOf(id) + members.map { it.id }
  }.distinct()
}
