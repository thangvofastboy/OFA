package io.github.thangvofastboy.ofa.remote

import java.security.MessageDigest

internal const val WATCH_POLL_MS = 30_000L
internal const val WATCH_MAX_MS = 10 * 60_000L

/** What one poll of a computer gave back. */
sealed interface Poll {
    data class Done(val agents: Agents, val queue: List<Proposal>) : Poll

    /** The computer answered with this HTTP status ([ApiError.status]). */
    data class Rejected(val status: Int) : Poll

    /** No answer: Tailscale off, computer asleep, address not permitted. */
    data object Unreachable : Poll
}

/**
 * One paired computer as the watcher last saw it. `agents`, `queue` and `at` are the last good
 * poll, kept through failures so a reader can show their age; `at` is wall-clock milliseconds.
 * `nextAt` is on the monotonic clock (`SystemClock.elapsedRealtime()`), so a clock change cannot
 * stall polling; it means nothing after a reboot and must never be persisted. `error` is the HTTP
 * status of the last failed poll, null when it was unreachable or the last poll succeeded.
 */
data class ServerState(
    val server: Server,
    val agents: Agents? = null,
    val queue: List<Proposal> = emptyList(),
    val error: Int? = null,
    /** The computer refused this token: asking again only adds to the failures that lock its API for every phone. */
    val refused: Boolean = false,
    val failures: Int = 0,
    val nextAt: Long,
    val at: Long? = null,
)

internal const val MAX_REFUSED = 32

/**
 * Every paired computer, in Store order. `refused` keeps the last [MAX_REFUSED] refused pairings,
 * oldest first, even after their server is removed, so adding the same token back stays refused.
 */
data class Fleet(val servers: List<ServerState> = emptyList(), val refused: List<RefusalKey> = emptyList())

/** A pairing is its origin and token: a rename keeps it, a new token on the same origin is a new one. */
internal typealias Pairing = Pair<String, String>

/** Identity in memory only (state, Api cache): it holds the raw token. */
internal fun Server.key(): Pairing = origin to token

/**
 * A refused pairing as kept and saved: origin and lowercase hex SHA-256 of the token. Its own type,
 * not [Pairing], so a raw token cannot reach [Fleet.refused] or the disk by mistake.
 */
data class RefusalKey(val origin: String, val hash: String)

internal fun Server.refusalKey(): RefusalKey =
    RefusalKey(origin, MessageDigest.getInstance("SHA-256").digest(token.toByteArray()).joinToString("") { "%02x".format(it) })

/**
 * The fleet after this round: `servers` is the Store's current list, `results` the outcomes of the
 * servers polled this round. Removed servers drop out, new ones are due at `mono`, and outcomes for
 * servers no longer paired, or already refused, are ignored. `mono` is the monotonic clock that
 * schedules polls; `wall` is the wall clock, recorded as `at` on success.
 */
fun Fleet.next(
    servers: List<Server>,
    results: Map<Server, Poll>,
    mono: Long,
    wall: Long,
    pollIntervalMs: Long = WATCH_POLL_MS,
): Fleet {
    val known = this.servers.associateBy { it.server.key() }
    val outcomes = results.mapKeys { it.key.key() }
    val states = servers.map { server ->
        val state = known[server.key()]?.copy(server = server)
            ?: if (server.refusalKey() in refused) ServerState(server, error = 401, refused = true, nextAt = mono)
            else ServerState(server, nextAt = mono)
        val outcome = outcomes[server.key()]
        if (outcome == null || state.refused) state else state.after(outcome, mono, wall, pollIntervalMs)
    }
    val newlyRefused = states.filter { it.refused }.map { it.server.refusalKey() }.filter { it !in refused }
    return Fleet(states, (refused + newlyRefused).takeLast(MAX_REFUSED))
}

private fun ServerState.after(outcome: Poll, mono: Long, wall: Long, pollIntervalMs: Long): ServerState {
    val interval = pollIntervalMs.coerceAtLeast(10_000L)
    return when (outcome) {
        is Poll.Done -> copy(agents = outcome.agents, queue = outcome.queue, error = null, failures = 0, nextAt = mono + interval, at = wall)
        is Poll.Rejected -> if (outcome.status == 401) copy(error = 401, refused = true) else failed(outcome.status, mono)
        Poll.Unreachable -> failed(null, mono)
    }
}

// Each failure in a row doubles the wait, up to ten minutes.
private fun ServerState.failed(status: Int?, mono: Long): ServerState {
    val failures = failures + 1
    return copy(error = status, failures = failures, nextAt = mono + (WATCH_POLL_MS shl failures.coerceAtMost(5)).coerceAtMost(WATCH_MAX_MS))
}

/** The servers to poll at monotonic time `mono`; a refused server is never due again. */
fun Fleet.due(mono: Long): List<Server> = servers.filter { !it.refused && it.nextAt <= mono }.map { it.server }

/** The earliest monotonic time a server is due, or null when every server is refused or none is paired. */
fun Fleet.nextDue(): Long? = servers.filter { !it.refused }.minOfOrNull { it.nextAt }
