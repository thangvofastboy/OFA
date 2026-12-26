package io.github.thangvofastboy.ofa.remote

import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** How long the grid waits after a scroll stops before asking about the tiles now in view. */
private const val SCROLL_SETTLE_MS = 300L


/**
 * The grid's refusals and the computers whose OFA has no peek route (404), asked no more until the
 * app restarts. Apart from [SubAgentStops]: peek also needs the terminal turned on, so one refusal
 * does not stand for the other.
 */
internal object PeekStops : SecretStops(::peekRefused) {
    private val old = HashSet<String>()
    private val denials = HashMap<String, PeekResult.Denied>()

    @Synchronized
    fun old(server: String): Boolean = server in old

    @Synchronized
    fun markOld(server: String) {
        old += server
    }

    /** The refusal that stopped this secret, so the grid shown again tells the same reason. */
    @Synchronized
    fun denial(server: String, token: String?, secret: String?): PeekResult.Denied? = denials[key(server, token, secret)]

    @Synchronized
    fun deny(server: String, token: String?, secret: String?, denied: PeekResult.Denied) {
        denials[key(server, token, secret)] = denied
    }
}

/**
 * The grid's state, held by Home above the tab switch so a tile tap, the terminal, and Back find
 * the grid as it was: its scroll, its order, the selected tile, the previews read so far.
 */
@Stable
class GridReturn(val state: LazyGridState, view: AgentView) {
    var view by mutableStateOf(view)

    /** A sheet covers the grid or the computer is offline: the poller waits. */
    var paused by mutableStateOf(false)

    /** Back on the terminal returns to the grid. */
    var opened by mutableStateOf(false)

    /** The tile last tapped, outlined when the grid shows again. */
    var selected by mutableStateOf<String?>(null)

    /** Why previews stopped ([PeekResult.Old] or [PeekResult.Denied]); null while they run. */
    var stop by mutableStateOf<PeekResult?>(null)

    val tiles = mutableStateMapOf<String, TilePeek>()
    private var order: List<String> = emptyList()
    private var orderLook: Any? = null
    private var armed = false
    private var stopKey: Any? = null

    /** Keeps [stop] while the computer, pairing and secret stay the same; any change lets previews try again. */
    fun keyStop(key: Any) {
        if (key == stopKey) return
        stopKey = key
        stop = null
    }

    /** Forgets the order, so the grid shown again follows the sort. */
    fun resetOrder() {
        orderLook = null
    }

    /** The grid's tiles in a stable order; a new filter or sort starts it again. */
    fun ordered(look: Any, agents: List<Agent>): List<Agent> {
        if (look != orderLook) {
            order = emptyList()
            orderLook = look
        }
        return stableOrder(order, agents).also { tiles -> order = tiles.map { it.peekKey } }
    }

    /** Marks the next open as a grid tap. */
    fun arm(agent: Agent) {
        armed = true
        selected = agent.peekKey
    }

    /** Whether the open starting now came from a grid tap; the mark is used up either way. */
    fun take(): Boolean = armed.also { armed = false }
}

@Composable
fun rememberGridReturn(): GridReturn {
    val context = LocalContext.current
    val state = rememberLazyGridState()
    return remember { GridReturn(state, TermLook.loadAgentView(context)) }
}

/** Switches the Agents tab to [view] and keeps it. */
internal fun GridReturn.show(context: android.content.Context, view: AgentView) {
    this.view = view
    TermLook.saveAgentView(context, view)
}

/**
 * The listed agents as tiles, each with the bottom of its screen. Only due tiles in view are read
 * ([peekDue]: busy ones every [peekInterval]), at most [PEEK_MAX_PANES] per request and requests at
 * least [PEEK_MIN_GAP_MS] apart, counted from the last reply, while this is on screen and the app
 * in front; an older OFA or a refused secret stops it and the tiles show the status.
 */
@Composable
internal fun AgentGrid(
    agents: Agents,
    listed: List<Agent>,
    look: Any,
    grid: GridReturn,
    actions: DeskActions,
    header: LazyGridScope.() -> Unit,
) {
    val tiles = remember(listed, look) { grid.ordered(look, listed) }
    LaunchedEffect(tiles) {
        val keep = tiles.mapTo(HashSet()) { it.peekKey }
        grid.tiles.keys.retainAll(keep)
    }
    // Kept for Back from a tile's terminal; any other way back follows the sort again.
    DisposableEffect(grid) { onDispose { if (!grid.opened) grid.resetOrder() } }
    PeekPoller(agents, tiles, grid, actions)
    val showHost = agents.hosts.size > 1
    val workspaceName = remember(agents) { agents.workspaces.associate { (it.hostId to it.id) to it.label } }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(160.dp),
        state = grid.state,
        modifier = Modifier.fillMaxSize(),
        contentPadding = readablePadding(horizontal = 12.dp, top = 12.dp, bottom = 12.dp + bottomClearance()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        header()
        grid.stop?.let { stop ->
            item(key = GridHeader.Stop, span = { GridItemSpan(maxLineSpan) }) {
                Text(stopText(stop), style = MaterialTheme.typography.labelMedium, color = Palette.muted, modifier = Modifier.padding(start = 6.dp))
            }
        }
        items(tiles, key = { it.peekKey }) { agent ->
            val place = listOfNotNull(workspaceName[agent.hostId to agent.workspaceId], agent.hostLabel.takeIf { showHost }).joinToString(" · ")
            AgentTile(
                agent = agent,
                title = chipLabel(agent, agents.tabs),
                place = place,
                peek = grid.tiles[agent.peekKey],
                remote = peekRemote(agent, agents.hosts),
                stopped = grid.stop != null,
                selected = grid.selected == agent.peekKey,
            ) {
                grid.arm(agent)
                actions.openAgent(agent)
            }
        }
    }
}

/** The grid's rows above the tiles; tiles are keyed by their pane, these by this. */
internal enum class GridHeader { Top, Controls, Empty, Stop }

@Composable
private fun stopText(stop: PeekResult): String = when (stop) {
    is PeekResult.Denied ->
        if (stop.code == null || stop.code == "terminal_secret") stringResource(R.string.peek_needs_secret) else stop.message ?: stringResource(R.string.peek_needs_secret)
    is PeekResult.Gated -> stop.message ?: stringResource(R.string.peek_unavailable)
    else -> stringResource(R.string.peek_old_ofa)
}

/** Reads the due tiles in view while the grid is on screen and the app resumed; see [AgentGrid]. */
@Composable
private fun PeekPoller(agents: Agents, tiles: List<Agent>, grid: GridReturn, actions: DeskActions) {
    val server = actions.subAgentsServer
    val token = actions.subAgentsToken
    val secret = actions.subAgentsSecret
    val latest by rememberUpdatedState(tiles)
    val hosts by rememberUpdatedState(agents.hosts)
    val load by rememberUpdatedState(actions.peek)
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(server, token, secret) {
        grid.keyStop(listOf(server, token.hashCode(), secret.hashCode()))
        var lastSent: Long? = null
        // Wakes the wait early when other tiles come into view or a shown agent changes state.
        fun wake() = grid.state.layoutInfo.visibleItemsInfo.mapNotNull { it.key as? String }.let { keys ->
            latest.filter { it.peekKey in keys }.map { Triple(it.peekKey, it.status, it.stateSeq) }
        }
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                if (PeekStops.old(server)) {
                    grid.stop = PeekResult.Old
                    break
                }
                if (grid.paused || grid.state.isScrollInProgress) {
                    snapshotFlow { grid.paused || grid.state.isScrollInProgress }.first { !it }
                    delay(SCROLL_SETTLE_MS)
                }
                val now = SystemClock.elapsedRealtime()
                val inView = grid.state.layoutInfo.visibleItemsInfo.mapNotNullTo(HashSet()) { it.key as? String }
                val visible = latest.filter { it.peekKey in inView }
                val interval = peekInterval(Prefs.chatPollMode)
                val gapLeft = peekGapLeft(lastSent, now)
                val asks = if (gapLeft > 0) emptyList() else peekAsks(visible, grid.tiles, hosts, now, interval)
                if (grid.paused || asks.isEmpty()) {
                    val wait = peekWaitMs(gapLeft, peekNextDue(visible, grid.tiles, hosts, now, interval), now)
                    withTimeoutOrNull(wait) { snapshotFlow { wake() }.drop(1).first() }
                    continue
                }
                val fetch = load ?: break
                // A refused secret is recorded before another poll can send it, and never resent.
                val result = try {
                    PeekStops.guarded(server, token, secret) { fetch(asks, secret) }?.let { PeekResult.Ok(it) }
                        ?: PeekStops.denial(server, token, secret) ?: PeekResult.Denied(null, null)
                } catch (c: CancellationException) {
                    throw c
                } catch (e: Exception) {
                    peekFailure(e)
                } finally {
                    // The gap counts from the reply, so a slow computer is not asked again at once.
                    lastSent = SystemClock.elapsedRealtime()
                }
                ensureActive()
                when (result) {
                    is PeekResult.Ok -> {
                        if (grid.stop is PeekResult.Gated) grid.stop = null
                        val done = SystemClock.elapsedRealtime()
                        // The list as it is now: an agent gone while the request ran gets no tile back.
                        val current = latest.associateBy { it.peekKey }
                        asks.zip(result.panes).forEach { (ask, pane) ->
                            val key = peekKey(ask.hostId, ask.paneId)
                            val agent = current[key] ?: return@forEach
                            grid.tiles[key] = applyPeek(grid.tiles[key], agent, pane, done, interval)
                        }
                    }
                    PeekResult.Old -> {
                        PeekStops.markOld(server)
                        grid.stop = result
                        break
                    }
                    is PeekResult.Denied -> {
                        if (result.code != null) PeekStops.deny(server, token, secret, result)
                        grid.stop = result
                        break
                    }
                    is PeekResult.Gated -> {
                        grid.stop = result
                        delay(PEEK_GATE_RETRY_MS)
                    }
                    PeekResult.Later -> delay(PEEK_RETRY_MS)
                }
            }
        }
    }
}

/** One agent: its status, name and place, and the last rows of its screen or why there are none. */
@Composable
private fun AgentTile(
    agent: Agent,
    title: String,
    place: String,
    peek: TilePeek?,
    remote: Boolean,
    stopped: Boolean,
    selected: Boolean,
    open: () -> Unit,
) {
    val shape = RoundedCornerShape(14.dp)
    val edge = when {
        agent.status == "blocked" -> Palette.bad
        selected -> Palette.accent
        else -> Palette.line
    }
    Column(
        Modifier
            .clip(shape)
            .background(Palette.card)
            .border(if (agent.status == "blocked" || selected) 1.5.dp else 1.dp, edge, shape)
            .clickable(onClick = open)
            .padding(10.dp),
    ) {
        Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
            Dot(statusColor(agent.status))
            Spacer(Modifier.size(6.dp))
            Text(title, style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (place.isNotEmpty()) {
            Text(place, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Spacer(Modifier.size(6.dp))
        val rows = peek?.rows.orEmpty().takeLast(PEEK_SHOWN_ROWS)
        Column(Modifier.fillMaxWidth().height((PEEK_SHOWN_ROWS * 11).dp)) {
            if (rows.isNotEmpty() && !remote) {
                rows.forEach { row ->
                    Text(row, fontFamily = FontFamily.Monospace, fontSize = 9.sp, lineHeight = 11.sp, maxLines = 1, softWrap = false, overflow = TextOverflow.Clip, color = Palette.text)
                }
            } else {
                val note = when {
                    remote || peek?.reason == PEEK_REMOTE_HOST -> stringResource(R.string.peek_remote_host)
                    stopped -> null
                    peek?.reason != null -> stringResource(R.string.peek_unavailable)
                    else -> stringResource(R.string.peek_waiting)
                }
                note?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 2) }
            }
        }
    }
}
