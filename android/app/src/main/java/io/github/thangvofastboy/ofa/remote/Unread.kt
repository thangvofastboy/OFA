package io.github.thangvofastboy.ofa.remote

internal fun isUnreadDone(agent: Agent, seenDone: Set<String>): Boolean =
    agent.status == "done" && agent.paneId !in seenDone

/** Drops `seenDone` entries for panes that disappeared or resumed working so future finishes highlight again. */
internal fun reconcileSeenDone(agents: List<Agent>, seenDone: Set<String>): Set<String> {
    if (seenDone.isEmpty()) return emptySet()
    val donePanes = agents.asSequence().filter { it.status == "done" }.mapTo(HashSet()) { it.paneId }
    return seenDone.filterTo(LinkedHashSet()) { it in donePanes }
}

/** Count of agents needing attention on the badge: blocked or newly finished (`done` and unread). */
internal fun attentionCount(agents: List<Agent>, seenDone: Set<String>): Int =
    agents.count { it.status == "blocked" || isUnreadDone(it, seenDone) }

