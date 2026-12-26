package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

/** The computer reads at most this many panes per request (`remote/peek.rs`). */
internal const val PEEK_MAX_PANES = 12

/** A working or blocked agent's preview is read again after this long; requests themselves are at least [PEEK_MIN_GAP_MS] apart. */
internal const val PEEK_BUSY_MS = 4_000L

/** An agent that just went idle or done is read once more this long after, when its last output has settled. */
internal const val PEEK_SETTLE_MS = 1_500L

/** How long to wait after a passing failure (504, no network, a 5xx) before asking again. */
internal const val PEEK_RETRY_MS = 15_000L

/** How long to wait after a 403 the user fixes on the computer (terminal off, secret required on this network). */
internal const val PEEK_GATE_RETRY_MS = 60_000L

/** The least time between two requests, however the tiles in view change. */
internal const val PEEK_MIN_GAP_MS = 1_000L

/** How often the poller looks for a due tile when none was, so a settle read lands close to [PEEK_SETTLE_MS]. */
internal const val PEEK_CHECK_MS = 500L

/** The rows a tile shows: the bottom of what the computer sent. */
internal const val PEEK_SHOWN_ROWS = 8

/** Why a pane has no preview. Only [PEEK_LASTING] wait for a state change; any other value, unknown ones included, is retried like "failed". */
internal const val PEEK_REMOTE_HOST = "remote_host"
internal const val PEEK_FAILED = "failed"
internal val PEEK_LASTING = setOf(PEEK_REMOTE_HOST, "no_socket", "unsupported", "ambiguous")

/** One pane to ask about; [known] is the `rev` of the rows the tile already shows. */
data class PeekAsk(val hostId: String?, val paneId: String, val known: String?)

/** One pane in the computer's reply. `rev` stays a string: it is a u64, past [Long.MAX_VALUE]. */
sealed interface PeekPane {
    data class Rows(val rev: String, val rows: List<String>) : PeekPane
    data class Unchanged(val rev: String) : PeekPane
    data object Deferred : PeekPane
    data class Unavailable(val reason: String) : PeekPane
}

/** How one poll went. */
sealed interface PeekResult {
    /** One pane per ask, in the order asked. */
    data class Ok(val panes: List<PeekPane>) : PeekResult

    /** An OFA without the route (404) or that refuses this app's request (400): stop for the session, tiles show the status only. */
    data object Old : PeekResult

    /** The pairing or the terminal secret was refused (401, 403 `terminal_secret`): stop until the secret changes; never resent. */
    data class Denied(val code: String?, val message: String?) : PeekResult

    /** The terminal is off or needs a secret on this network (another 403): ask again after [PEEK_GATE_RETRY_MS], showing why. */
    data class Gated(val message: String?) : PeekResult

    /** No preview this time (504, no network, another failure): try again later. */
    data object Later : PeekResult
}

fun peekKey(hostId: String?, paneId: String): String = "${hostId.orEmpty()}:$paneId"

val Agent.peekKey: String get() = peekKey(hostId, paneId)

internal fun peekBody(asks: List<PeekAsk>): JSONObject {
    val panes = JSONArray()
    asks.forEach { ask ->
        val pane = JSONObject().put("pane_id", ask.paneId)
        ask.hostId?.let { pane.put("host_id", it) }
        ask.known?.let { pane.put("known", it) }
        panes.put(pane)
    }
    return JSONObject().put("panes", panes)
}

/** One pane of the reply; anything this app cannot read is no preview, never an error. */
internal fun JSONObject.toPeekPane(): PeekPane {
    if (optBoolean("deferred")) return PeekPane.Deferred
    if (has("unavailable")) return PeekPane.Unavailable(optString("unavailable").ifEmpty { PEEK_FAILED })
    val rev = opt("rev") as? String ?: return PeekPane.Unavailable(PEEK_FAILED)
    if (optBoolean("unchanged")) return PeekPane.Unchanged(rev)
    val rows = optJSONArray("rows") ?: return PeekPane.Unavailable(PEEK_FAILED)
    return PeekPane.Rows(rev, (0 until rows.length()).map { rows.optString(it) })
}

/**
 * The reply's panes matched to [asked] by position, as the computer keeps the order; one whose
 * `pane_id` differs or that is missing is [PeekPane.Deferred], asked again next time.
 */
internal fun JSONObject.toPeekPanes(asked: List<PeekAsk>): List<PeekPane> {
    val panes = optJSONArray("panes")
    return asked.mapIndexed { index, ask ->
        val pane = panes?.optJSONObject(index)
        if (pane == null || pane.optString("pane_id") != ask.paneId) PeekPane.Deferred else pane.toPeekPane()
    }
}

/**
 * A failed poll: 404 or 400 stop for the session; 401 or a refused secret until the secret changes (a resend would
 * count toward the lockout); another 403 is asked again much later; anything else is passing.
 */
internal fun peekFailure(failure: Throwable): PeekResult = when {
    failure !is ApiError -> PeekResult.Later
    failure.status == 404 || failure.status == 400 -> PeekResult.Old
    failure.status == 401 || (failure.status == 403 && failure.code == "terminal_secret") -> PeekResult.Denied(failure.code, failure.message)
    failure.status == 403 -> PeekResult.Gated(failure.message)
    else -> PeekResult.Later
}

/** Whether [failure] is one [PeekStops] records, so the same secret is never sent again. */
internal fun peekRefused(failure: Throwable): Boolean = peekFailure(failure) is PeekResult.Denied

/**
 * What a tile knows: the last rows and their [rev], or why it has none, and when and in which
 * state its agent was last asked about.
 */
data class TilePeek(
    val rev: String? = null,
    val rows: List<String> = emptyList(),
    val reason: String? = null,
    val askedAt: Long? = null,
    val seq: Long? = null,
    val status: String? = null,
    /** When to ask again whatever else holds: a settle read, a deferred or failed one. */
    val retryAt: Long? = null,
)

private fun busy(status: String) = status == "working" || status == "blocked"

/** A host whose daemon is reached over SSH or WSL: the computer has no preview for it. */
internal fun peekRemote(agent: Agent, hosts: List<HostInfo>): Boolean =
    agent.hostId != null && hosts.any { it.id == agent.hostId && it.remote }

/**
 * Whether [agent]'s preview is due (plan §5.1): on first sight and on every state change; a working
 * or blocked agent every [busyMs]; an idle or done one never again until its state changes, except
 * one settle read [PEEK_SETTLE_MS] after it went idle or done; a retried failure at its time; a pane
 * with a [PEEK_LASTING] reason only after a state change.
 */
internal fun peekDue(agent: Agent, tile: TilePeek?, now: Long, busyMs: Long): Boolean {
    val askedAt = tile?.askedAt ?: return true
    if (agent.stateSeq != tile.seq || agent.status != tile.status) return true
    tile.retryAt?.let { return now >= it }
    if (tile.reason != null) return false
    return busy(agent.status) && now - askedAt >= busyMs
}

/**
 * The panes to ask about, from the [visible] tiles in order: due, not on a remote host, at most
 * [PEEK_MAX_PANES], then busy ones nearly due. Those left over stay due and come first next time,
 * as the asked ones are not. `known` is sent only while the tile still has the rows of that rev.
 */
internal fun peekAsks(visible: List<Agent>, tiles: Map<String, TilePeek>, hosts: List<HostInfo>, now: Long, busyMs: Long): List<PeekAsk> {
    val local = visible.distinctBy { it.peekKey }.filter { !peekRemote(it, hosts) }
    val due = local.filter { peekDue(it, tiles[it.peekKey], now, busyMs) }
    if (due.isEmpty()) return emptyList()
    // Busy tiles due within half an interval ride along, so tiles that came into view apart share one request.
    val early = (local - due.toSet()).filter { agent ->
        val tile = tiles[agent.peekKey]
        busy(agent.status) && tile?.retryAt == null && tile?.reason == null && peekDue(agent, tile, now + busyMs / 2, busyMs)
    }
    return (due + early).take(PEEK_MAX_PANES).map { agent ->
        val tile = tiles[agent.peekKey]
        PeekAsk(agent.hostId, agent.paneId, tile?.rev?.takeIf { tile.rows.isNotEmpty() })
    }
}

/** How long until another request may go out, at least [PEEK_MIN_GAP_MS] after the last; 0 when it may now. */
internal fun peekGapLeft(lastSent: Long?, now: Long): Long = lastSent?.let { (it + PEEK_MIN_GAP_MS - now).coerceAtLeast(0) } ?: 0

/** The longest wait when no tile in view will come due by itself; a scroll or a state change still wakes it. */
internal const val PEEK_IDLE_WAIT_MS = 30_000L

/** How long a deferred pane waits: the computer was out of time, so asking at once would only load it more. */
internal fun peekDeferMs(busyMs: Long): Long = maxOf(busyMs / 2, 2 * PEEK_MIN_GAP_MS)

/**
 * When the first of the [visible] tiles comes due by itself, or null when none will until its state
 * changes or it scrolls into view: a tile not asked yet now, a retry at its time, a busy one an
 * interval after it was asked.
 */
internal fun peekNextDue(visible: List<Agent>, tiles: Map<String, TilePeek>, hosts: List<HostInfo>, now: Long, busyMs: Long): Long? =
    visible.filter { !peekRemote(it, hosts) }.mapNotNull { agent ->
        val tile = tiles[agent.peekKey]
        val askedAt = tile?.askedAt
        when {
            askedAt == null -> now
            agent.stateSeq != tile.seq || agent.status != tile.status -> now
            tile.retryAt != null -> tile.retryAt
            tile.reason != null -> null
            busy(agent.status) -> askedAt + busyMs
            else -> null
        }
    }.minOrNull()

/**
 * How long to wait when nothing was asked: the rest of the gap while one runs, however short; else
 * until [nextDue], at least [PEEK_CHECK_MS], at most [PEEK_IDLE_WAIT_MS].
 */
internal fun peekWaitMs(gapLeft: Long, nextDue: Long?, now: Long): Long = when {
    gapLeft > 0 -> gapLeft
    nextDue == null -> PEEK_IDLE_WAIT_MS
    else -> (nextDue - now).coerceIn(PEEK_CHECK_MS, PEEK_IDLE_WAIT_MS)
}

/** [old] after the computer answered [pane] about [agent] at [now]. */
internal fun applyPeek(old: TilePeek?, agent: Agent, pane: PeekPane, now: Long, busyMs: Long): TilePeek {
    val changed = old?.askedAt != null && (old.status != agent.status || old.seq != agent.stateSeq)
    val settle = changed && !busy(agent.status)
    val stamped = (old ?: TilePeek()).copy(askedAt = now, seq = agent.stateSeq, status = agent.status, retryAt = if (settle) now + PEEK_SETTLE_MS else null)
    return when (pane) {
        is PeekPane.Rows -> stamped.copy(rev = pane.rev, rows = pane.rows, reason = null)
        is PeekPane.Unchanged -> stamped.copy(rev = pane.rev, reason = null)
        PeekPane.Deferred -> stamped.copy(retryAt = now + peekDeferMs(busyMs))
        is PeekPane.Unavailable ->
            if (pane.reason in PEEK_LASTING) {
                stamped.copy(rev = null, rows = emptyList(), reason = pane.reason)
            } else {
                stamped.copy(reason = pane.reason, retryAt = now + busyMs)
            }
    }
}

/**
 * The grid's order while it stays on screen: [previous] keys first as they were, gone ones left
 * out, new ones after, so a status change never moves a tile under the user's thumb.
 */
internal fun stableOrder(previous: List<String>, agents: List<Agent>): List<Agent> {
    val unique = agents.distinctBy { it.peekKey }
    val by = unique.associateBy { it.peekKey }
    val known = previous.toSet()
    return previous.mapNotNull { by[it] } + unique.filter { it.peekKey !in known }
}

/** The gap between polls: never under [PEEK_BUSY_MS], longer on the battery-saving poll setting. */
internal fun peekInterval(mode: ChatPollMode): Long = maxOf(PEEK_BUSY_MS, mode.idleMs)

/** Whether Back on the terminal returns to the grid, set once focus succeeded: only after a grid tap, never side by side. */
internal fun gridOpened(fromGrid: Boolean, wide: Boolean): Boolean = fromGrid && !wide

/** The return survives only while the terminal stays in front; any other tab drops it. */
internal fun gridKeepsReturn(opened: Boolean, tab: Int): Boolean = opened && tab == TERMINAL_TAB

/** Zen's own Back comes first; side by side the grid is already in view. */
internal fun gridBackEnabled(opened: Boolean, zen: Boolean, wide: Boolean, tab: Int): Boolean =
    opened && !zen && !wide && tab == TERMINAL_TAB
