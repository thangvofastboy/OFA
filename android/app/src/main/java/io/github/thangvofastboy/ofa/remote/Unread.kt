package io.github.thangvofastboy.ofa.remote

internal fun isUnreadDone(agent: Agent, seenDone: Set<String>): Boolean =
    agent.status == "done" && agent.paneId !in seenDone

/** Drops `seenDone` entries for panes or tabs that disappeared or resumed working so future finishes highlight again. */
internal fun reconcileSeenDone(
    agents: List<Agent>,
    seenDone: Set<String>,
    tabs: List<Tab> = emptyList(),
): Set<String> {
    if (seenDone.isEmpty()) return emptySet()
    val activeDoneKeys = HashSet<String>()
    agents.asSequence().filter { it.status == "done" }.forEach { activeDoneKeys.add(it.paneId) }
    tabs.asSequence().filter { it.status == "done" }.forEach { activeDoneKeys.add("tab:${it.hostId.orEmpty()}:${it.id}") }
    return seenDone.filterTo(LinkedHashSet()) { it in activeDoneKeys }
}

/** Count of agents needing attention on the badge: blocked or newly finished (`done` and unread). */
internal fun attentionCount(agents: List<Agent>, seenDone: Set<String>): Int =
    agents.count { it.status == "blocked" || isUnreadDone(it, seenDone) }

