package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.os.SystemClock
import androidx.compose.foundation.BorderStroke
import io.github.thangvofastboy.ofa.remote.widget.FleetWidget
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.TextButton
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope

/**
 * How long the All agents screen waits before asking a computer again; it polls only while it is on
 * screen. A computer that keeps failing waits a step longer each time; one that answers is asked
 * at the first step, so a blocked or finished agent shows within about 10 s. The user's Retry starts over.
 */
internal val FLEET_VIEW_STEPS_MS = longArrayOf(10_000, 30_000, 60_000)

/**
 * The servers of `current` to ask now: those [Backoff] finds due and those with no answer yet.
 * The rest keep their answer from `previous`.
 */
internal fun dueServers(current: List<Server>, previous: Map<Pairing, ComputerAgents>, schedule: Backoff<Pairing>, now: Long): List<Server> =
    current.filter { it.key() !in previous || schedule.due(it.key(), now) }

/** A failure after a failure: the computer is still unreachable. An answer, even the same agents, is never quiet. */
internal fun quiet(before: ComputerAgents?, after: ComputerAgents): Boolean =
    after is ComputerAgents.Failed && before is ComputerAgents.Failed

/** The refusals the watcher saved in the fleet snapshot; empty when there is none, or it is unreadable. */
internal fun readSavedRefusals(context: Context): Set<RefusalKey> = try {
    decodeFleet(context.getSharedPreferences(FLEET_PREFS, Context.MODE_PRIVATE).getString(FLEET_KEY, null)).refused.toSet()
} catch (_: ClassCastException) {
    emptySet()
}

/** One computer's answer in a round. */
sealed interface ComputerAgents {
    val server: Server

    data class Listed(override val server: Server, val agents: List<Agent>) : ComputerAgents

    /** No answer, or a refusal; `refused` computers are not asked again while the screen stays open. */
    data class Failed(override val server: Server, val refused: Boolean = false) : ComputerAgents
}

data class FleetAgent(val server: Server, val agent: Agent)

/** The merged view: agents by group, and the computers that did not answer, both in Store order. */
data class AllAgents(
    val groups: List<Pair<AgentGroup, List<FleetAgent>>>,
    val unreachable: List<Server>,
    /** Computers whose token was refused: they must be paired again, not waited for. */
    val refused: List<Server>,
    /** Computers that answered; zero with no unreachable means nothing is paired. */
    val reached: Int,
)

/**
 * Every computer's agents in one list, grouped like the Agents tab (waiting, working, done, idle).
 * Inside a group computers keep their given order and each computer its own order, so rows do not
 * jump between rounds. A failed computer adds an `unreachable` entry and no agents; the others stay.
 */
fun mergeAgents(results: List<ComputerAgents>): AllAgents {
    val agents = results.filterIsInstance<ComputerAgents.Listed>().flatMap { r -> r.agents.map { FleetAgent(r.server, it) } }
    val by = agents.groupBy { entry -> AgentGroup.entries.firstOrNull { it.status == entry.agent.status } ?: AgentGroup.Idle }
    return AllAgents(
        groups = AgentGroup.entries.mapNotNull { group -> by[group]?.let { group to it } },
        unreachable = results.filterIsInstance<ComputerAgents.Failed>().filter { !it.refused }.map { it.server },
        refused = results.filterIsInstance<ComputerAgents.Failed>().filter { it.refused }.map { it.server },
        reached = results.count { it is ComputerAgents.Listed },
    )
}

/**
 * Asks every computer in `servers` that `skip` does not name at once. One that throws (anything but
 * cancellation) becomes [ComputerAgents.Failed]; a 401 marks it refused. A skipped computer
 * comes back as a refused failure without being asked.
 */
suspend fun pollAgents(
    servers: List<Server>,
    skip: (Server) -> Boolean = { false },
    fetch: suspend (Server) -> List<Agent>,
): List<ComputerAgents> = coroutineScope {
    servers.map { server ->
        async {
            if (skip(server)) return@async ComputerAgents.Failed(server, refused = true)
            try {
                ComputerAgents.Listed(server, fetch(server))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (failure: ApiError) {
                ComputerAgents.Failed(server, refused = failure.status == 401)
            } catch (_: Exception) {
                ComputerAgents.Failed(server)
            }
        }
    }.awaitAll()
}

/**
 * Agents of every paired computer. Tapping one opens that computer on its terminal; HomeScreen
 * focuses the pane once the terminal answers, after the secret if one is needed.
 */
@Composable
fun AllAgentsScreen(servers: List<Server>, back: () -> Unit, open: (Server, String) -> Unit) {
    var view by remember { mutableStateOf<AllAgents?>(null) }
    // Raised by a Retry tap: polls at once, and forgets the refusals so a refused computer is asked again.
    var retry by remember { mutableIntStateOf(0) }
    val refused = remember { HashSet<Pairing>() }
    // Refusals the user cleared with Retry since the round began; only these are left out of that round's result.
    val cleared = remember { HashSet<Pairing>() }
    val savedRefusals = remember { HashSet<RefusalKey>() }
    val current by rememberUpdatedState(servers)
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val context = LocalContext.current
    // Polls only while the app is in front and this screen is composed.
    LaunchedEffect(lifecycle) {
        val apis = HashMap<Pairing, Api>()
        // Pairings the watcher saw refused survive a reopen of this screen and a restart.
        savedRefusals += readSavedRefusals(context)
        val previous = HashMap<Pairing, ComputerAgents>()
        val schedule = Backoff<Pairing>(FLEET_VIEW_STEPS_MS)
        var handled = retry
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            // Back in front: every computer is asked at once.
            schedule.reset()
            while (true) {
                val seen = retry
                // The user acted: everyone is asked now, at the first step.
                if (seen != handled) {
                    schedule.reset()
                    handled = seen
                }
                cleared.clear()
                val now = SystemClock.elapsedRealtime()
                val asked = pollAgents(dueServers(current, previous, schedule, now), skip = { it.key() in refused || it.refusalKey() in savedRefusals }) { server ->
                    apis.getOrPut(server.key()) { Api(server.origin, server.token) }.agents().agents
                }
                asked.forEach { result ->
                    schedule.record(result.server.key(), now, quiet(previous[result.server.key()], result))
                    previous[result.server.key()] = result
                }
                val results = current.mapNotNull { previous[it.key()] }
                // A Retry tapped mid-round already cleared these; this round's skips must not bring them back.
                refused += results.filterIsInstance<ComputerAgents.Failed>().filter { it.refused }.map { it.server.key() }.filter { it !in cleared }
                view = mergeAgents(results)
                // A Retry tap cuts the wait short.
                val wait = schedule.nextIn(current.map { it.key() }, SystemClock.elapsedRealtime()) ?: FLEET_VIEW_STEPS_MS.first()
                if (retry == seen) withTimeoutOrNull(wait) { snapshotFlow { retry }.first { it != seen } }
            }
        }
    }
    Column(Modifier.fillMaxSize().background(Palette.canvas).safeDrawingPadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = back) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.back), tint = Palette.text) }
            Text(stringResource(R.string.all_agents), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        }
        val shown = view
        LazyColumn(
            Modifier.weight(1f),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (shown == null) item(key = "loading") {
                Row(Modifier.fillMaxWidth().padding(24.dp), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                    val label = stringResource(R.string.fleet_loading)
                    CircularProgressIndicator(Modifier.size(20.dp).semantics { contentDescription = label }, strokeWidth = 2.dp)
                    Spacer(Modifier.size(10.dp))
                    Text(label, color = Palette.muted)
                }
            }
            if (shown != null && shown.groups.isEmpty() && shown.unreachable.isEmpty() && shown.refused.isEmpty()) item { Empty(stringResource(R.string.agents_none)) }
            shown?.refused?.let { gone ->
                items(gone, key = { "r:${it.origin}" }) { server -> UnreachableRow(server, R.string.fleet_refused) { cleared += server.key(); retryRefused(context, server, refused, savedRefusals); retry++ } }
            }
            shown?.unreachable?.let { down ->
                items(down, key = { "x:${it.origin}" }) { server -> UnreachableRow(server, R.string.fleet_unreachable) { retry++ } }
            }
            shown?.groups?.forEach { (group, members) ->
                item(key = "g:${group.name}") {
                    Row(Modifier.padding(start = 6.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Dot(statusColor(group.status))
                        Spacer(Modifier.size(8.dp))
                        Text(
                            "${stringResource(group.title)} · ${members.size}",
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = Palette.muted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                items(members, key = { "${it.server.origin}|${it.agent.paneId}" }) { entry ->
                    FleetRow(entry) { open(entry.server, entry.agent.paneId) }
                }
            }
        }
    }
}

@Composable
private fun UnreachableRow(server: Server, text: Int, retry: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.surfaceContainerLow).border(BorderStroke(1.dp, Palette.bad.copy(alpha = 0.4f)), shape).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.CloudOff, null, Modifier.size(18.dp), tint = Palette.bad)
        Spacer(Modifier.size(10.dp))
        Text(
            stringResource(text, server.label),
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        TextButton(onClick = retry) { Text(stringResource(R.string.fleet_retry)) }
    }
}

/**
 * Forgets that `server`'s token was refused, here and in the saved snapshot, so the next poll asks
 * it again. The watcher still holds its own refusal and writes it back with its next snapshot, so
 * the clear lasts only for this screen session.
 */
private fun retryRefused(context: Context, server: Server, refused: MutableSet<Pairing>, saved: MutableSet<RefusalKey>) {
    refused -= server.key()
    val key = server.refusalKey()
    saved -= key
    ReachPoll.forget(key)
    val prefs = context.getSharedPreferences(FLEET_PREFS, Context.MODE_PRIVATE)
    val snapshot = try {
        decodeFleet(prefs.getString(FLEET_KEY, null))
    } catch (_: ClassCastException) {
        return
    }
    if (key in snapshot.refused) {
        prefs.edit().putString(FLEET_KEY, snapshot.copy(refused = snapshot.refused - key).encode()).apply()
        FleetWidget.refresh(context)
    }
}

@Composable
private fun FleetRow(entry: FleetAgent, open: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.surfaceContainerLow).border(Hairline, shape).clickable(onClick = open).padding(start = 12.dp, top = 8.dp, bottom = 8.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(statusColor(entry.agent.status))
        Spacer(Modifier.size(10.dp))
        Column(Modifier.weight(1f)) {
            Text(entry.agent.label, fontWeight = FontWeight.Medium, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(2.dp))
            Text(
                entry.server.label,
                style = MaterialTheme.typography.labelSmall,
                color = Palette.accent,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            entry.agent.title?.takeIf { it != entry.agent.label }?.let {
                Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, stringResource(R.string.open_terminal), tint = Palette.muted)
    }
}
