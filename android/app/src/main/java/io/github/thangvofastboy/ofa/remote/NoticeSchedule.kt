package io.github.thangvofastboy.ofa.remote

/** How often a computer's overview is asked again for its `approve` setting. */
internal const val OVERVIEW_MS = 15 * 60_000L

/**
 * Whether to ask a computer's overview now (monotonic clock): on first sight, then once
 * [OVERVIEW_MS] have passed since the last try, whether that try worked or not.
 */
internal fun overviewDue(lastTry: Long?, mono: Long): Boolean = lastTry == null || mono - lastTry >= OVERVIEW_MS

/** The id of a computer's "N more" line: stable, and from an item no pane or proposal has. */
internal fun moreId(origin: String): Int = noticeId(NoticeKey(NoticeKind.BLOCKED, origin, "\u0000more"))

/** Origins whose abilities differ between two rounds; a missing entry means `Abilities(null, false)`. */
internal fun changedAbilities(before: Map<String, Abilities>, now: Map<String, Abilities>): Set<String> {
    val none = Abilities(null, false)
    return (before.keys + now.keys).filterTo(mutableSetOf()) { (before[it] ?: none) != (now[it] ?: none) }
}
