package io.github.thangvofastboy.ofa.remote.widget

import io.github.thangvofastboy.ofa.remote.FleetSnapshot
import io.github.thangvofastboy.ofa.remote.Server
import io.github.thangvofastboy.ofa.remote.refusalKey
import java.time.Instant
import java.time.ZoneId

/** What the widget shows for one computer. Counts only: the saved snapshot holds no agent names. */
sealed interface RowState {
    /** `at` is the wall-clock time of the last good poll. */
    data class Counts(val working: Int, val waiting: Int, val done: Int, val at: Long) : RowState

    /** Paired, but no good poll has been saved for it yet. */
    data object NoData : RowState

    /** The computer refused this phone's token: its old counts mean nothing until it is paired again. */
    data object Refused : RowState
}

data class WidgetRow(val origin: String, val label: String, val state: RowState)

/**
 * One row per computer in `servers`, in their order. The snapshot file keeps a removed computer
 * until the next save, so only paired ones are shown. The label is the paired server's own alias, or its
 * host's first DNS label, which is fresher than the alias the snapshot saved.
 */
fun widgetRows(snapshot: FleetSnapshot, servers: List<Server>): List<WidgetRow> {
    val saved = snapshot.computers.associateBy { it.origin }
    return servers.map { server ->
        val entry = saved[server.origin]
        val state = when {
            // The key holds the token's hash, so a computer paired again with a new token is no longer refused.
            server.refusalKey() in snapshot.refused -> RowState.Refused
            entry?.at == null -> RowState.NoData
            else -> RowState.Counts(entry.working, entry.blocked, entry.done, entry.at)
        }
        WidgetRow(server.origin, server.alias ?: shortHost(server.name), state)
    }
}

/** Whether `at` and `now` fall on the same calendar day in `zone`. */
fun sameDay(at: Long, now: Long, zone: ZoneId = ZoneId.systemDefault()): Boolean =
    Instant.ofEpochMilli(at).atZone(zone).toLocalDate() == Instant.ofEpochMilli(now).atZone(zone).toLocalDate()

private val IPV4 = Regex("""\d{1,3}(\.\d{1,3}){3}""")

/**
 * What the widget calls a computer without an alias: the host's first DNS label, so a MagicDNS name
 * does not show the tailnet's name on the home screen. An IP address has no such label and stays whole.
 */
fun shortHost(name: String): String {
    if (':' in name || IPV4.matches(name)) return name
    return name.substringBefore('.').ifEmpty { name }
}
