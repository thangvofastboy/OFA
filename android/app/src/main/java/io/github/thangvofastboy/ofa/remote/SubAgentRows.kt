package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

private const val MAX_FOCUSED = 4
private const val MAX_OTHER = 2
private const val MAX_PANES = 16
private const val ENDED_SHOWN_SEC = 600L
private const val POLL_MS = 5_000L
private const val IDLE_POLL_MS = 30_000L
private const val RETRY_MS = 30_000L
private const val MIN_GAP_MS = 1_000L

private fun listed(jobs: List<ActivityJob>, nowSec: Long): List<ActivityJob> =
    jobs.filter { it.state == "running" || (it.ended != null && nowSec - it.ended <= ENDED_SHOWN_SEC) }

/** Jobs to show: every running one plus those ended in the last 10 minutes, in the computer's order, at most [max]; second is how many more there are. */
internal fun shownSubAgents(jobs: List<ActivityJob>, nowSec: Long, max: Int): Pair<List<ActivityJob>, Int> {
    val kept = listed(jobs, nowSec)
    return kept.take(max) to (kept.size - max).coerceAtLeast(0)
}

/** (running, listed) of the jobs [shownSubAgents] draws from. */
internal fun subAgentsSummary(jobs: List<ActivityJob>, nowSec: Long): Pair<Int, Int> {
    val kept = listed(jobs, nowSec)
    return kept.count { it.state == "running" } to kept.size
}

/** Whether the computer's API reads this agent's pane: it resolves panes on its selected endpoint, which must be local. */
internal fun subAgentsHost(agent: Agent, hosts: List<HostInfo>): Boolean =
    hosts.isEmpty() || agent.hostId == null || hosts.any { it.id == agent.hostId && it.selected && !it.remote }

/** The panes to ask the computer about: the Claude Code agents as listed, the focused one first; only that one unless [all]. */
internal fun subAgentPanes(agents: List<Agent>, hosts: List<HostInfo>, all: Boolean): List<String> =
    agents.filter { it.kind == "claude" && (all || it.focused) && subAgentsHost(it, hosts) }
        .sortedByDescending { it.focused }
        .map { it.paneId }
        .distinct()
        .take(MAX_PANES)

/** This agent's jobs, or null when its pane was not asked for; another host's same-named pane never gets them. */
internal fun subAgentJobs(agent: Agent, hosts: List<HostInfo>, panes: List<String>, jobs: Map<String, List<ActivityJob>>): List<ActivityJob>? =
    if (agent.paneId in panes && subAgentsHost(agent, hosts)) jobs[agent.paneId] else null

/**
 * Failures a retry cannot fix; a 403 (wrong or missing terminal secret) must not be resent, it counts toward the
 * lock-out. A 404 is an OFA without the route and a 409 (frontmost window not local, no focused pane) is often
 * brief, so both retry.
 */
internal fun stopsPolling(failure: Throwable): Boolean =
    failure is ApiError && failure.status in setOf(401, 403)

/** How long [job] ran, or has run by [nowSec], in seconds; null when unknown. */
internal fun subAgentElapsedSec(job: ActivityJob, nowSec: Long): Long? {
    val start = job.started ?: return null
    val end = if (job.state == "running") nowSec else job.ended ?: return null
    return (end - start).coerceAtLeast(0)
}

/**
 * Refused reads, process-wide and outside composition, so leaving the tab or recreating the list never resends a
 * refused request. Keys are never evicted: dropping one would resend a refused secret. Re-pairing or a new secret
 * gives a new key.
 */
internal open class SecretStops(private val refused: (Throwable) -> Boolean = ::stopsPolling) {
    private val servers = HashSet<String>()
    private val gate = Mutex()

    /**
     * Runs [load] one request at a time, process-wide, so a refusal is recorded before another poll can send the
     * same secret. Null, without calling it, when already refused.
     */
    suspend fun <T : Any> guarded(server: String, token: String?, secret: String?, load: suspend () -> T): T? =
        gate.withLock {
            if (stopped(server, token, secret)) return@withLock null
            // A refusal that lands after leaving the screen is still recorded (bounded by the read timeout).
            withContext(NonCancellable) {
                try {
                    load()
                } catch (e: Exception) {
                    if (e !is CancellationException && refused(e)) stop(server, token, secret)
                    throw e
                }
            }
        }

    // Hashes only: the token and secret are never held in clear here.
    protected fun key(server: String, token: String?, secret: String?): String =
        listOf(server, token.hashCode().toString(), secret.hashCode().toString()).joinToString("\u0000")

    @Synchronized
    fun stopped(server: String, token: String?, secret: String?): Boolean = key(server, token, secret) in servers

    @Synchronized
    fun stop(server: String, token: String?, secret: String?) {
        servers += key(server, token, secret)
    }

    @Synchronized
    internal fun clear() = servers.clear()
}

/** The sub-agents' refusals: their route stands behind the secret alone. */
internal object SubAgentStops : SecretStops()

/** Holds the read time too, so an unchanged list still moves a running row's elapsed time on. */
internal class SubAgentsRead(val jobs: Map<String, List<ActivityJob>>, val atSec: Long)

private fun nowSec(): Long = System.currentTimeMillis() / 1_000

/** The list's one reading of every pane's sub-agents, and which summary rows the user opened. */
internal class SubAgentsState {
    var panes by mutableStateOf<List<String>>(emptyList())
    var read by mutableStateOf<SubAgentsRead?>(null)
    val open = mutableStateSetOf<String>()

    /** The agent's sub-agents, under its row; nothing when hidden, not asked for, or on a host the API cannot read. */
    @Composable
    fun Rows(agent: Agent, hosts: List<HostInfo>) {
        val current = read ?: return
        val jobs = subAgentJobs(agent, hosts, panes, current.jobs) ?: return
        SubAgentRows(
            jobs,
            current.atSec,
            max = if (agent.focused) MAX_FOCUSED else MAX_OTHER,
            expanded = Prefs.shows(AppFeature.SubAgentsExpanded),
            open = agent.paneId in open,
            toggle = { if (!open.remove(agent.paneId)) open.add(agent.paneId) },
        )
    }
}

/** Polls the sub-agents of every listed pane in one request, while the screen is resumed. */
@Composable
internal fun rememberSubAgents(agents: Agents, listed: List<Agent>, actions: DeskActions): SubAgentsState {
    val server = actions.subAgentsServer
    val token = actions.subAgentsToken
    val secret = actions.subAgentsSecret
    val host = agents.hosts.firstOrNull { it.selected }?.id
    val panes = if (Prefs.shows(AppFeature.SubAgents)) {
        subAgentPanes(listed, agents.hosts, Prefs.shows(AppFeature.SubAgentsAll))
    } else {
        emptyList()
    }
    val paneSet = panes.toSet()
    // A new state for another computer, secret or endpoint: what was read and opened is not about its panes.
    val state = remember(server, token, secret, host) { SubAgentsState() }
    state.panes = panes
    val latest by rememberUpdatedState(panes)
    val load by rememberUpdatedState(actions.subAgents)
    val statuses by rememberUpdatedState(
        agents.agents.filter { it.paneId in paneSet && subAgentsHost(it, agents.hosts) }.associate { it.paneId to it.status },
    )
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(server, token, secret, host, paneSet) {
        state.open.retainAll(paneSet)
        if (paneSet.isEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            // A status change only cuts the wait short; a request in flight is left alone.
            val changed = Channel<Unit>(Channel.CONFLATED)
            val watch = launch { snapshotFlow { statuses }.drop(1).collect { changed.trySend(Unit) } }
            try {
                while (true) {
                    // Checked on every resume and restart: a refused secret is never sent again.
                    val jobs = try {
                        SubAgentStops.guarded(server, token, secret) { load(latest, secret) }
                    } catch (c: CancellationException) {
                        throw c
                    } catch (e: Exception) {
                        ensureActive()
                        state.read = null
                        if (stopsPolling(e)) break
                        delay(RETRY_MS)
                        continue
                    }
                    ensureActive()
                    if (jobs == null) {
                        state.read = null
                        break
                    }
                    state.read = SubAgentsRead(jobs, nowSec())
                    val busy = "working" in statuses.values || jobs.values.any { list -> list.any { it.state == "running" } }
                    withTimeoutOrNull(if (busy) POLL_MS else IDLE_POLL_MS) {
                        delay(MIN_GAP_MS)
                        changed.receive()
                    }
                }
            } finally {
                watch.cancel()
            }
        }
    }
    return state
}

/** The rows themselves; when not [expanded], a summary row that opens them. */
@Composable
private fun SubAgentRows(jobs: List<ActivityJob>, atSec: Long, max: Int, expanded: Boolean, open: Boolean, toggle: () -> Unit) {
    val (shown, more) = shownSubAgents(jobs, atSec, max)
    if (shown.isEmpty()) return
    Column(Modifier.padding(start = 28.dp, top = 4.dp, end = 12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        if (!expanded) SummaryRow(subAgentsSummary(jobs, atSec), open, toggle)
        if (expanded || open) {
            shown.forEach { SubAgentRow(it, atSec) }
            if (more > 0) {
                Text(pluralStringResource(R.plurals.sub_agents_more, more, more), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        }
    }
}

@Composable
private fun SummaryRow(counts: Pair<Int, Int>, open: Boolean, toggle: () -> Unit) {
    val (running, listed) = counts
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(
                onClickLabel = stringResource(if (open) R.string.sub_agents_collapse else R.string.sub_agents_expand),
                role = Role.Button,
                onClick = toggle,
            )
            .minimumInteractiveComponentSize(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(if (open) "▾" else "▸", style = MaterialTheme.typography.bodySmall, color = Palette.muted, modifier = Modifier.clearAndSetSemantics {})
        Text("●", style = MaterialTheme.typography.bodySmall, color = if (running > 0) Palette.accent else Palette.muted, modifier = Modifier.clearAndSetSemantics {})
        Text(stringResource(R.string.sub_agents_summary, running, listed), style = MaterialTheme.typography.bodySmall, color = Palette.text, modifier = Modifier.weight(1f))
    }
}

@Composable
private fun SubAgentRow(job: ActivityJob, nowSec: Long) {
    // Same tints as the Dev loop's JobRow; the mark repeats the state for those who cannot tell colours apart.
    val (mark, tint) = when (job.state) {
        "running" -> "●" to Palette.accent
        "done" -> "✓" to Palette.good
        "failed" -> "✗" to Palette.bad
        else -> "■" to Palette.muted
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(mark, style = MaterialTheme.typography.bodySmall, color = tint)
        Text(
            job.label.ifBlank { stringResource(R.string.sub_agents_no_label) },
            style = MaterialTheme.typography.bodySmall,
            color = Palette.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        subAgentElapsedSec(job, nowSec)?.let {
            Text(elapsedText(it * 1_000), style = MaterialTheme.typography.labelSmall, color = Palette.muted, fontFamily = FontFamily.Monospace)
        }
    }
}
