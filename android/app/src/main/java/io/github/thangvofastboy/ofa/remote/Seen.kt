package io.github.thangvofastboy.ofa.remote

/** What one computer last showed, so an alert fires on a change, not on every poll. */
internal data class Seen(val blocked: Set<String> = emptySet(), val waiting: Int = 0)

/** What this round raises: agents newly blocked on any computer, and whether some queue grew. */
internal data class Alerts(val newlyBlocked: List<Pair<Server, Agent>>, val moreWaiting: Boolean) {
    /**
     * The newly blocked agents as one line. With more than one computer each
     * names its own, since the alert opens the computers list, not the agent.
     */
    fun blockedLabels(manyComputers: Boolean): String = newlyBlocked.joinToString { (server, agent) ->
        if (manyComputers) "${server.label} · ${agent.label}" else agent.label
    }
}

/**
 * The seen state after this round, kept per computer ([Server.key]) so one computer's poll never
 * re-fires or clears another's. Only a successful poll updates its computer; a failed or skipped
 * one keeps what was seen. Computers no longer paired drop out; a new one starts empty, so what
 * is already blocked on it alerts once.
 */
internal fun Map<Pairing, Seen>.after(servers: List<Server>, results: Map<Server, Poll>): Pair<Map<Pairing, Seen>, Alerts> {
    val done = results.entries.mapNotNull { (server, poll) -> (poll as? Poll.Done)?.let { server.key() to it } }.toMap()
    val newlyBlocked = mutableListOf<Pair<Server, Agent>>()
    var moreWaiting = false
    val seen = servers.mapNotNull { server ->
        val key = server.key()
        val before = this[key] ?: Seen()
        val poll = done[key] ?: return@mapNotNull this[key]?.let { key to it }
        val blocked = poll.agents.agents.filter { it.status == "blocked" }
        blocked.filter { it.paneId !in before.blocked }.mapTo(newlyBlocked) { server to it }
        if (poll.queue.size > before.waiting) moreWaiting = true
        key to Seen(blocked.mapTo(mutableSetOf()) { it.paneId }, poll.queue.size)
    }.toMap()
    return seen to Alerts(newlyBlocked, moreWaiting)
}

/** Proposals waiting across the fleet, counting only computers whose last poll succeeded. */
internal fun Fleet.waiting(): Int = servers.filter { it.error == null && !it.refused }.sumOf { it.queue.size }
