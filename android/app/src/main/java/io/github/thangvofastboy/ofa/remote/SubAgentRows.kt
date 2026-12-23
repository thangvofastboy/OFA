package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

private const val SHOWN_MAX = 4
private const val ENDED_SHOWN_SEC = 600L
private const val POLL_MS = 5_000L
private const val RETRY_MS = 30_000L

/** Jobs to show: every running one plus those ended in the last 10 minutes, in the computer's order, at most 4; second is how many more there are. */
internal fun shownSubAgents(jobs: List<ActivityJob>, nowSec: Long): Pair<List<ActivityJob>, Int> {
    val kept = jobs.filter { it.state == "running" || (it.ended != null && nowSec - it.ended <= ENDED_SHOWN_SEC) }
    return kept.take(SHOWN_MAX) to (kept.size - SHOWN_MAX).coerceAtLeast(0)
}

/** Whether the computer's API reads this agent's pane: it resolves panes on its selected endpoint, which must be local. */
internal fun subAgentsHost(agent: Agent, hosts: List<HostInfo>): Boolean =
    hosts.isEmpty() || agent.hostId == null || hosts.any { it.id == agent.hostId && it.selected && !it.remote }

/**
 * Failures a retry cannot fix; a 403 (wrong or missing terminal secret) must not be resent, it counts toward the
 * lock-out. A 409 (frontmost window not local, no focused pane) comes after the secret gate and is often brief, so it retries.
 */
internal fun stopsPolling(failure: Throwable): Boolean =
    failure is ApiError && failure.status in setOf(401, 403, 404)

/** How long [job] ran, or has run by [nowSec], in seconds; null when unknown. */
internal fun subAgentElapsedSec(job: ActivityJob, nowSec: Long): Long? {
    val start = job.started ?: return null
    val end = if (job.state == "running") nowSec else job.ended ?: return null
    return (end - start).coerceAtLeast(0)
}

/**
 * Refused reads, process-wide and outside composition, so leaving the tab, scrolling the list or
 * recreating the row never resends a refused request. 401/403 stop the server for that device token
 * and secret; 404 stops only that pane. Re-pairing or a new secret gives a new key.
 */
internal object SubAgentStops {
    private const val MAX_PANES = 64
    // Server-wide 401/403 keys are never evicted: dropping one would resend a refused secret.
    private val servers = HashSet<String>()
    private val panes = HashSet<String>()

    // Hashes only: the token and secret are never held in clear here.
    private fun key(server: String, token: String?, secret: String?, pane: String?): String =
        listOfNotNull(server, token.hashCode().toString(), secret.hashCode().toString(), pane).joinToString("\u0000")

    @Synchronized
    fun stopped(server: String, token: String?, secret: String?, pane: String): Boolean =
        key(server, token, secret, null) in servers || key(server, token, secret, pane) in panes

    @Synchronized
    fun stop(failure: Throwable, server: String, token: String?, secret: String?, pane: String) {
        if ((failure as? ApiError)?.status != 404) {
            servers += key(server, token, secret, null)
            return
        }
        if (panes.size >= MAX_PANES) panes.clear()
        panes += key(server, token, secret, pane)
    }

    @Synchronized
    internal fun paneKeys(): Int = panes.size

    @Synchronized
    internal fun clear() {
        servers.clear()
        panes.clear()
    }
}

private class SubAgentsRead(val jobs: List<ActivityJob>, val atSec: Long)

private fun nowSec(): Long = System.currentTimeMillis() / 1_000

/** The focused agent's sub-agents, under its row; nothing when hidden, not focused, or on a host the API cannot read. */
@Composable
fun SubAgentRows(agent: Agent, hosts: List<HostInfo>, server: String, token: String?, secret: String?, load: suspend (Agent, String?) -> List<ActivityJob>) {
    if (!Prefs.shows(AppFeature.SubAgents) || !agent.focused || !subAgentsHost(agent, hosts)) return
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val currentLoad by rememberUpdatedState(load)
    // Holds the read time too, so an unchanged list still moves a running row's elapsed time on.
    var read by remember(agent.paneId, server, token, secret) { mutableStateOf<SubAgentsRead?>(null) }
    LaunchedEffect(agent.paneId, agent.status, server, token, secret) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                // Checked on every resume and restart: a refused secret is never sent again.
                if (SubAgentStops.stopped(server, token, secret, agent.paneId)) {
                    read = null
                    return@repeatOnLifecycle
                }
                val jobs = try {
                    // A refusal that lands after leaving the screen is still recorded (bounded by the read timeout).
                    withContext(NonCancellable) {
                        try {
                            currentLoad(agent, secret)
                        } catch (e: Exception) {
                            if (e !is CancellationException && stopsPolling(e)) SubAgentStops.stop(e, server, token, secret, agent.paneId)
                            throw e
                        }
                    }
                } catch (c: CancellationException) {
                    throw c
                } catch (e: Exception) {
                    read = null
                    if (stopsPolling(e)) return@repeatOnLifecycle
                    delay(RETRY_MS)
                    continue
                }
                read = SubAgentsRead(jobs, nowSec())
                if (agent.status != "working" && jobs.none { it.state == "running" }) return@repeatOnLifecycle
                delay(POLL_MS)
            }
        }
    }
    val current = read ?: return
    val (shown, more) = shownSubAgents(current.jobs, current.atSec)
    if (shown.isEmpty()) return
    Column(Modifier.padding(start = 28.dp, top = 4.dp, end = 12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        shown.forEach { SubAgentRow(it, current.atSec) }
        if (more > 0) {
            Text(pluralStringResource(R.plurals.sub_agents_more, more, more), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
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
