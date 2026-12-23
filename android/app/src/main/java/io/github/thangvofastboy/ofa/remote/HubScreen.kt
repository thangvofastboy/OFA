package io.github.thangvofastboy.ofa.remote

import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Assignment
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Dns
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

enum class HubTab { System, Tasks, Agents, Studio }

private sealed interface HubConfirm {
    data class Approve(val server: Server, val proposal: Proposal) : HubConfirm
    data class Remove(val server: Server) : HubConfirm
}

private data class SecretPrompt(val server: Server, val agent: Agent, val promptText: String)

@Composable
fun HubScreen(
    servers: List<Server>,
    initialTab: HubTab = HubTab.System,
    onOpenComputer: (Server) -> Unit,
    onOpenAgent: (Server, String) -> Unit,
    onOpenChat: (Server, String) -> Unit = onOpenAgent,
    onOpenCleanup: (Server) -> Unit = {},
    onAddComputer: () -> Unit,
    onRemoveComputer: (Server) -> Unit,
    onRenameComputer: (Server, String) -> Unit,
    onWakeFound: (Server, Wake) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    val haze = rememberHazeState()
    val messages = Messages.current()
    var tab by rememberSaveable { mutableIntStateOf(initialTab.ordinal) }
    var retry by remember { mutableIntStateOf(0) }
    var refreshing by remember { mutableStateOf(false) }
    var inspectingOrigin by remember { mutableStateOf<String?>(null) }
    var renaming by remember { mutableStateOf<Server?>(null) }
    var confirm by remember { mutableStateOf<HubConfirm?>(null) }
    var themeOpen by remember { mutableStateOf(false) }
    var settingsOpen by remember { mutableStateOf(false) }
    var secretPrompt by remember { mutableStateOf<SecretPrompt?>(null) }
    var quickDispatchOpen by remember { mutableStateOf(false) }
    var quickDispatchOrigin by remember { mutableStateOf<String?>(null) }
    val secrets = remember { mutableStateMapOf<String, String>() }
    val openChat = rememberChatBubble()

    val currentServers by rememberUpdatedState(servers)
    val keepWake by rememberUpdatedState(onWakeFound)

    val sentTo = stringResource(R.string.sent_to)
    val needsUpdate = stringResource(R.string.needs_update)

    fun say(text: String) {
        scope.launch { snackbar.showSnackbar(text) }
    }

    // Seed initial telemetry from the stale-while-revalidate ApiPool cache for 0ms instant draw.
    var machines by remember {
        mutableStateOf(
            servers.map { s ->
                val c = ApiPool.cached(s.origin)
                MachineTelemetry(
                    server = s,
                    link = if (c != null && (c.health != null || c.agents != null || c.overview != null)) MachineLink.Online else MachineLink.Checking,
                    health = c?.health,
                    overview = c?.overview,
                    agents = c?.agents,
                    queue = c?.queue.orEmpty(),
                    rttMs = c?.rttMs,
                    cpuHistory = c?.cpuHistory?.samples().orEmpty(),
                    ramHistory = c?.ramHistory?.samples().orEmpty(),
                )
            },
        )
    }

    // Keep machines synchronized immediately when servers list changes (add/remove/rename).
    LaunchedEffect(servers) {
        val byOrigin = machines.associateBy { it.server.origin }
        machines = servers.map { s ->
            val prev = byOrigin[s.origin]
            if (prev != null) prev.copy(server = s)
            else {
                val c = ApiPool.cached(s.origin)
                MachineTelemetry(
                    server = s,
                    link = if (c != null && (c.health != null || c.agents != null || c.overview != null)) MachineLink.Online else MachineLink.Checking,
                    health = c?.health,
                    overview = c?.overview,
                    agents = c?.agents,
                    queue = c?.queue.orEmpty(),
                    rttMs = c?.rttMs,
                    cpuHistory = c?.cpuHistory?.samples().orEmpty(),
                    ramHistory = c?.ramHistory?.samples().orEmpty(),
                )
            }
        }
    }

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val refusedKeys = remember { HashSet<Pairing>() }
    val savedRefusals = remember { HashSet<RefusalKey>() }
    val cleared = remember { HashSet<Pairing>() }

    NetworkReconnectEffect { retry++ }

    LaunchedEffect(lifecycle) {
        savedRefusals += readSavedRefusals(context)
        val previous = HashMap<Pairing, MachineTelemetry>()
        val misses = HashMap<Pairing, Int>()
        val schedule = Backoff<Pairing>(MONITOR_STEPS_MS)
        var handled = retry
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            schedule.reset()
            while (true) {
                val seen = retry
                if (seen != handled) {
                    schedule.reset()
                    handled = seen
                }
                cleared.clear()
                val now = SystemClock.elapsedRealtime()
                val due = currentServers.filter { s ->
                    val k = s.key()
                    k !in previous || schedule.due(k, now)
                }
                if (due.isNotEmpty()) {
                    val fetched = coroutineScope {
                        due.map { server ->
                            async {
                                if (server.key() in refusedKeys || server.refusalKey() in savedRefusals) {
                                    return@async MachineTelemetry(server, MachineLink.Refused)
                                }
                                val api = ApiPool.get(server)
                                val telemetry = pollMachine(server, api)
                                if (telemetry.link == MachineLink.Online) {
                                    // Discover wake details once if absent.
                                    if (server.wake == null) {
                                        runCatching { api.wakeDetails() }.getOrNull()?.let { wake ->
                                            keepWake(server, wake)
                                        }
                                    }
                                }
                                telemetry
                            }
                        }.awaitAll()
                    }
                    fetched.forEach { result ->
                        val k = result.server.key()
                        val prev = previous[k]
                        val (nextResult, nextMisses) = reconcileMachinePoll(prev, result, misses[k] ?: 0)
                        misses[k] = nextMisses
                        val quietFail = nextResult.link == MachineLink.Offline && prev?.link == MachineLink.Offline
                        schedule.record(k, now, quietFail)
                        previous[k] = nextResult
                        if (nextResult.link == MachineLink.Refused && k !in cleared) {
                            refusedKeys += k
                        }
                    }
                }
                machines = currentServers.map { s ->
                    previous[s.key()]?.copy(server = s)
                        ?: MachineTelemetry(s, MachineLink.Checking)
                }
                refreshing = false
                val wait = schedule.nextIn(currentServers.map { it.key() }, SystemClock.elapsedRealtime()) ?: MONITOR_STEPS_MS.first()
                if (retry == seen) withTimeoutOrNull(wait) { snapshotFlow { retry }.first { it != seen } }
            }
        }
    }

    val summary = remember(machines) { summarizeFleet(machines) }
    val dispatchHistory = rememberDispatchHistory(context, machines)
    val dispatchedToast = stringResource(R.string.dispatch_sent_toast)
    val avgRtt = remember(machines) {
        val rtts = machines.mapNotNull { m -> m.rttMs.takeIf { m.link == MachineLink.Online } }
        if (rtts.isEmpty()) null else rtts.sum() / rtts.size
    }

    fun triggerRefresh() {
        refreshing = true
        retry++
    }

    fun retryRefusedServer(server: Server) {
        cleared += server.key()
        refusedKeys -= server.key()
        savedRefusals -= server.refusalKey()
        ReachPoll.forget(server.refusalKey())
        triggerRefresh()
    }

    suspend fun sendDecision(server: Server, proposal: Proposal, approve: Boolean) {
        try {
            ApiPool.get(server).decide(proposal.id, approve)
            machines = machines.map { m ->
                if (m.server.origin != server.origin) m
                else m.copy(queue = m.queue.filterNot { it.id == proposal.id })
            }
        } catch (c: CancellationException) {
            throw c
        } catch (e: ApiError) {
            say(if (e.status == 404) needsUpdate else messages.describe(e))
        } catch (e: Exception) {
            say(messages.describe(e))
        }
    }

    suspend fun sendAgentPrompt(server: Server, agent: Agent, text: String, secret: String? = secrets[server.origin]) {
        try {
            val api = ApiPool.get(server)
            api.typeInto(agent.paneId, typing(text, enter = true), secret)
            say(sentTo.format(agent.label))
        } catch (c: CancellationException) {
            throw c
        } catch (e: ApiError) {
            if (e.code == "terminal_secret") {
                secrets.remove(server.origin)
                secretPrompt = SecretPrompt(server, agent, text)
            } else {
                say(if (e.status == 404) needsUpdate else messages.describe(e))
            }
        } catch (e: Exception) {
            say(messages.describe(e))
        }
    }

    val inspectingMachine = remember(inspectingOrigin, machines) {
        inspectingOrigin?.let { origin -> machines.firstOrNull { it.server.origin == origin } }
    }

    Scaffold(
        containerColor = Palette.canvas,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            HubHeader(
                online = summary.online,
                total = summary.total,
                avgRtt = avgRtt,
                canDispatch = summary.online > 0,
                onDispatch = {
                    quickDispatchOrigin = null
                    quickDispatchOpen = true
                },
                onAdd = onAddComputer,
                onRefresh = ::triggerRefresh,
                onTheme = { themeOpen = true },
                onSettings = { settingsOpen = true },
            )
        },
        contentWindowInsets = WindowInsets(0),
    ) { padding ->
        Box(Modifier.padding(padding).consumeWindowInsets(padding).fillMaxSize()) {
            CompositionLocalProvider(LocalBarInset provides GlassBarInset) {
                // The haze source stays full width so the floating tab bar blurs the whole window.
                Box(Modifier.fillMaxSize().hazeSource(haze)) { Readable {
                    when (HubTab.entries.getOrElse(tab) { HubTab.System }) {
                        HubTab.System -> MonitorTab(
                            machines = machines,
                            refreshing = refreshing,
                            onRefresh = ::triggerRefresh,
                            onAddComputer = onAddComputer,
                            onOpenComputer = onOpenComputer,
                            onInspectComputer = { inspectingOrigin = it.server.origin },
                            onOpenCleanup = onOpenCleanup,
                            onRenameComputer = { renaming = it },
                            onRemoveComputer = { confirm = HubConfirm.Remove(it) },
                            onRetryRefused = ::retryRefusedServer,
                            onWoken = ::triggerRefresh,
                            onOpenAgents = { tab = HubTab.Agents.ordinal },
                            onQuickDispatch = { origin ->
                                quickDispatchOrigin = origin
                                quickDispatchOpen = true
                            },
                        )
                        HubTab.Tasks -> TasksTab(
                            machines = machines,
                            secrets = secrets,
                            waitingProposals = summary.waitingProposals,
                            onOpenAgents = { tab = HubTab.Agents.ordinal },
                            onOpenChat = onOpenChat,
                            onSay = ::say,
                            dispatchHistory = dispatchHistory,
                            onOpenAgent = onOpenAgent,
                        )
                        HubTab.Agents -> FleetAgentsTab(
                            machines = machines,
                            onOpenAgent = onOpenAgent,
                            onDecide = { server, proposal, approve ->
                                if (approve) confirm = HubConfirm.Approve(server, proposal)
                                else scope.launch { sendDecision(server, proposal, false) }
                            },
                            onPrompt = { server, agent, text ->
                                scope.launch { sendAgentPrompt(server, agent, text) }
                            },
                            onRetry = ::triggerRefresh,
                            onOpenChat = onOpenChat,
                        )
                        HubTab.Studio -> UiStudioTab(
                            machines = machines,
                            openChat = openChat,
                            openSettings = { settingsOpen = true },
                        )
                    }
                } }
            }
            val attentionCount = summary.blocked + summary.waitingProposals
            GlassTabs(
                items = listOf(
                    Icons.Rounded.Dns to R.string.hub_tab_system,
                    Icons.AutoMirrored.Rounded.Assignment to R.string.hub_tab_tasks,
                    Icons.Rounded.SmartToy to R.string.tab_agents,
                    Icons.Rounded.Tune to R.string.hub_tab_studio,
                ),
                selected = tab,
                haze = haze,
                badges = if (attentionCount > 0) mapOf(HubTab.Agents.ordinal to attentionCount) else emptyMap(),
                hues = HubTab.entries.map { it.hue },
                modifier = Modifier.align(Alignment.BottomCenter),
            ) { tab = it }
        }
    }

    inspectingMachine?.let { m ->
        MachineDetailSheet(
            machine = m,
            onOpenControl = { onOpenComputer(m.server) },
            onOpenCleanup = { onOpenCleanup(m.server) },
            onDismiss = { inspectingOrigin = null },
            onWoken = ::triggerRefresh,
        )
    }

    renaming?.let { server ->
        AliasDialog(server, dismiss = { renaming = null }) { alias ->
            onRenameComputer(server, alias)
            renaming = null
        }
    }

    if (quickDispatchOpen) {
        DispatchSheet(
            payload = DispatchPayload.Custom(),
            machines = machines,
            secrets = secrets,
            linearApi = null,
            preselectedOrigin = quickDispatchOrigin,
            onRecord = dispatchHistory.add,
            onDispatched = { server, paneId, _, _ ->
                say(dispatchedToast.format(server.label))
                if (paneId != null) onOpenChat(server, paneId)
            },
            onDismiss = { quickDispatchOpen = false },
            onError = ::say,
        )
    }

    if (themeOpen) ThemeDialog { themeOpen = false }
    if (settingsOpen) SettingsDialog(openChat) { settingsOpen = false }

    secretPrompt?.let { pending ->
        var key by remember(pending) { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { secretPrompt = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(pending.server.label) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.secret_help), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    OutlinedTextField(
                        key,
                        { key = it },
                        Modifier.fillMaxWidth(),
                        label = { Text(stringResource(R.string.secret)) },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                    )
                }
            },
            dismissButton = { TextButton(onClick = { secretPrompt = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(
                    onClick = {
                        val trimmed = key.trim()
                        secrets[pending.server.origin] = trimmed
                        secretPrompt = null
                        scope.launch { sendAgentPrompt(pending.server, pending.agent, pending.promptText, trimmed) }
                    },
                    enabled = key.isNotBlank(),
                ) { Text(stringResource(R.string.send)) }
            },
        )
    }

    confirm?.let { asked ->
        val (title, body, action) = when (asked) {
            is HubConfirm.Approve -> Triple(R.string.approve_title, asked.proposal.label, R.string.approve)
            is HubConfirm.Remove -> Triple(R.string.remove, "${asked.server.label}\n\n${asked.server.origin}", R.string.remove)
        }
        AlertDialog(
            onDismissRequest = { confirm = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(title)) },
            text = { Text(body) },
            dismissButton = { TextButton(onClick = { confirm = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(
                    onClick = {
                        confirm = null
                        when (asked) {
                            is HubConfirm.Approve -> scope.launch { sendDecision(asked.server, asked.proposal, true) }
                            is HubConfirm.Remove -> onRemoveComputer(asked.server)
                        }
                    },
                    colors = (if (asked is HubConfirm.Approve) Palette.good else Palette.bad).let { fill ->
                        ButtonDefaults.buttonColors(containerColor = fill, contentColor = Palette.theme.on(fill))
                    },
                ) { Text(stringResource(action)) }
            },
        )
    }
}

@Composable
private fun HubHeader(
    online: Int,
    total: Int,
    avgRtt: Long?,
    canDispatch: Boolean,
    onDispatch: () -> Unit,
    onAdd: () -> Unit,
    onRefresh: () -> Unit,
    onTheme: () -> Unit,
    onSettings: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(Palette.canvas)
            .windowInsetsPadding(WindowInsets.statusBars)
            .height(54.dp)
            .padding(start = 14.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                stringResource(R.string.hub_title),
                style = MaterialTheme.typography.titleMedium,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
                letterSpacing = 0.8.sp,
                color = Palette.text,
                maxLines = 1,
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier
                        .size(7.dp)
                        .clip(CircleShape)
                        .background(if (online > 0) Palette.good else Palette.muted),
                )
                Spacer(Modifier.width(6.dp))
                val statusLine = if (total == 0) {
                    stringResource(R.string.hub_no_nodes)
                } else {
                    listOfNotNull(
                        "$online/$total ${stringResource(R.string.hub_nodes_online)}",
                        avgRtt?.let { "${it}ms" },
                    ).joinToString(" · ")
                }
                Text(
                    statusLine,
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    color = Palette.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (canDispatch) {
            IconButton(onClick = onDispatch, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.RocketLaunch, stringResource(R.string.dispatch_quick_action), Modifier.size(20.dp), tint = FeatureHue.Tasks.color)
            }
        }
        IconButton(onClick = onAdd, modifier = Modifier.size(48.dp)) {
            Icon(Icons.Rounded.Add, stringResource(R.string.add_server), Modifier.size(21.dp), tint = Palette.accent)
        }
        IconButton(onClick = onRefresh, modifier = Modifier.size(48.dp)) {
            Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh), Modifier.size(20.dp), tint = Palette.muted)
        }
        IconButton(onClick = onTheme, modifier = Modifier.size(48.dp)) {
            Icon(Icons.Rounded.Palette, stringResource(R.string.theme), Modifier.size(20.dp), tint = Palette.muted)
        }
        IconButton(onClick = onSettings, modifier = Modifier.size(48.dp)) {
            Icon(Icons.Rounded.Settings, stringResource(R.string.settings), Modifier.size(20.dp), tint = Palette.muted)
        }
    }
}
