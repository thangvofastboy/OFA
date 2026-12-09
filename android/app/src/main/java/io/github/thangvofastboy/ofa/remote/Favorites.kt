// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: android/core-model/src/main/kotlin/org/sheprd/model/PendingFavorites.kt.
// Changes: keyed by pane id only, one coalescing write per pane, settled against OFA's agent list.
package io.github.thangvofastboy.ofa.remote

/**
 * Star taps sent from this phone that the computer's agent list does not show
 * yet, so the star responds at once and stays put across snapshots sent before
 * the computer applied the change. Taps on one pane go out one at a time; a tap
 * made while one is on its way replaces what the next write sends.
 */
data class PendingFavorites(
    private val entries: Map<String, Entry> = emptyMap(),
    private val nextToken: Long = 1L,
) {
    data class Entry(val favorite: Boolean, val token: Long, val sending: Boolean)

    data class Request(val favorite: Boolean, val token: Long)

    /** Records a tap setting `pane` to `favorite`; the flag is true when no write is running for it yet. */
    fun begin(pane: String, favorite: Boolean): Pair<PendingFavorites, Boolean> {
        val start = entries[pane]?.sending != true
        val entry = Entry(favorite, nextToken, sending = true)
        return copy(entries = entries + (pane to entry), nextToken = nextToken + 1L) to start
    }

    /** What the write loop for `pane` sends next, or null when nothing is left. */
    fun next(pane: String): Request? = entries[pane]?.takeIf { it.sending }?.let { Request(it.favorite, it.token) }

    /**
     * Records the answer to the write of `token`. The flag is true when a newer
     * tap came in meanwhile, so the loop sends again. A refused latest write
     * drops the entry and the computer's state shows again.
     */
    fun done(pane: String, token: Long, accepted: Boolean, matchesServer: Boolean): Pair<PendingFavorites, Boolean> {
        val entry = entries[pane] ?: return this to false
        if (entry.token != token) return this to true
        if (!accepted || matchesServer) return copy(entries = entries - pane) to false
        return copy(entries = entries + (pane to entry.copy(sending = false))) to false
    }

    /** Drops answered taps the computer's list now shows, and those whose pane is gone. */
    fun settle(agents: List<Agent>): PendingFavorites {
        if (entries.isEmpty()) return this
        val server = agents.associate { it.paneId to it.favorite }
        val left = entries.filter { (pane, entry) ->
            val current = server[pane] ?: return@filter false
            entry.sending || current != entry.favorite
        }
        return if (left.size == entries.size) this else copy(entries = left)
    }

    /** The star to show for `pane`: the pending tap if any, else the computer's. */
    fun favorite(pane: String, server: Boolean): Boolean = entries[pane]?.favorite ?: server

    /** `agents` as the phone shows them, pending taps applied. */
    fun applyTo(agents: Agents): Agents =
        if (entries.isEmpty()) agents
        else agents.copy(agents = agents.agents.map { it.copy(favorite = favorite(it.paneId, it.favorite)) })
}

/** Starred agents first, each part keeping its order. */
fun favoritesFirst(agents: List<Agent>): List<Agent> = agents.sortedByDescending { it.favorite }
