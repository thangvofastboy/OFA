package io.github.thangvofastboy.ofa.remote

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import androidx.activity.compose.BackHandler
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.Workspaces
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.rememberDrawerState
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.ChatBubble
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Difference
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.foundation.layout.statusBarsPadding
import dev.chrisbanes.haze.rememberHazeState
import dev.chrisbanes.haze.hazeSource
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.buffer
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

enum class SignOut { Expired, Forgotten }

private const val RECONNECT_MS = 1_000L
private const val RETRY_MS = 3_000L
private const val QUIET_RETRY_MS = 400L
private const val POLL_MS = 4_000L
private const val LIVE_BUFFER = 32
private const val TERMINAL_POLL_MS = 700L
const val TERMINAL_TAB = 3
const val AGENTS_TAB = 2
const val CHAT_TAB = 4
private const val NEW_TAB_SETTLE_MS = 1_500L
// The most a scroll moves, which the server caps too: "to the bottom" for any history.
private const val MAX_SCROLL = 5_000
internal val TERMINAL_CODES = setOf("terminal_disabled", "terminal_network", "terminal_secret", "refused")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    server: Server,
    back: () -> Unit,
    signedOut: (SignOut) -> Unit,
    startTab: Int = 0,
    focusPane: String? = null,
    launch: Int = 0,
    startCleanup: Boolean = false,
    startDevLoop: DevLoopSection? = null,
    /** Keeps the wake details this computer gives, when the phone had none or they changed. */
    wakeFound: (Wake) -> Unit = {},
    /** Reads and keeps the terminal's view options on the phone; the chat bubble's small window does neither. */
    keepView: Boolean = true,
    /** The paired computers the header can switch between; empty (the chat bubble) hides the switcher. */
    computers: List<Server> = emptyList(),
    /** Opens another computer, on the tab the user is on. */
    switchTo: (Server, Int) -> Unit = { _, _ -> },
) {
    val api = remember(server) { ApiPool.get(server) }
    val cached = remember(server.origin) { ApiPool.cached(server.origin) }
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    val messages = Messages.current()
    var overview by remember { mutableStateOf(cached?.overview) }
    var queue by remember { mutableStateOf(cached?.queue.orEmpty()) }
    var liveAgents by remember { mutableStateOf(cached?.agents ?: Agents(emptyList(), emptyList())) }
    var liveHealth by remember { mutableStateOf(cached?.health?.let { HealthReading(it, stale = false, history = HealthHistory().append(it)) }) }
    var pendingFavorites by remember { mutableStateOf(PendingFavorites()) }
    // What every list shows: the computer's agents with stars still on their way applied.
    val agents = remember(liveAgents, pendingFavorites) { pendingFavorites.applyTo(liveAgents) }
    fun received(next: Agents) {
        liveAgents = next
        pendingFavorites = pendingFavorites.settle(next.agents)
    }
    var offline by remember { mutableStateOf<String?>(null) }
    // Bumped by "Retry connection": restarts the feed now instead of after its wait.
    var reconnect by remember { mutableIntStateOf(0) }
    var screen by remember { mutableStateOf<Screen?>(null) }
    var terminalRefused by remember { mutableStateOf<ApiError?>(null) }
    // Set when OFA has no live feed (an older build): the one-shot calls poll instead.
    var legacy by remember { mutableStateOf(false) }
    var tab by rememberSaveable { mutableIntStateOf(startTab) }
    var seenDone by remember { mutableStateOf<Set<String>>(emptySet()) }
    var confirm by remember { mutableStateOf<Confirm?>(null) }
    var menu by remember { mutableStateOf(false) }
    var actionsOpen by remember { mutableStateOf(false) }
    var keysOpen by remember { mutableStateOf(false) }
    // The terminal's inputs, one request at a time; here, not in its tab, so a
    // send still going when the tab is left keeps its place in line.
    val inputs = remember { Mutex() }
    val capture = remember { TermCapture() }
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val haze = rememberHazeState()
    val context = LocalContext.current
    val keyStore = remember { KeyStore(context) }
    var keys by remember { mutableStateOf(keyStore.load()) }
    var switcherOpen by remember { mutableStateOf(false) }
    var themeOpen by remember { mutableStateOf(false) }
    var settingsOpen by remember { mutableStateOf(false) }
    var dispatchOpen by remember { mutableStateOf(false) }
    val dispatchHistory = rememberDispatchHistory(context, emptyList())
    val dispatchedToast = stringResource(R.string.dispatch_sent_toast)
    val openChat = rememberChatBubble()
    var browserOpen by rememberSaveable { mutableStateOf(false) }
    var changesOpen by rememberSaveable { mutableStateOf(false) }
    var cleanupOpen by rememberSaveable { mutableStateOf(startCleanup) }
    var devLoopSection by rememberSaveable { mutableStateOf(startDevLoop) }
    // A pane to focus once the terminal answers (after the secret, if one is needed).
    var pendingFocus by remember { mutableStateOf(focusPane) }
    // Browser and Changes take the screen from the clean up, however they were opened.
    LaunchedEffect(browserOpen, changesOpen) {
        if (browserOpen || changesOpen) {
            cleanupOpen = false
            devLoopSection = null
        }
    }
    LaunchedEffect(cleanupOpen) { if (cleanupOpen) devLoopSection = null }
    // A widget or Hub link to this computer while it is open: switch to its tab or Clean up, keeping drafts and the terminal.
    LaunchedEffect(launch) {
        if (launch == 0) return@LaunchedEffect
        tab = startTab
        pendingFocus = focusPane
        browserOpen = false
        changesOpen = false
        cleanupOpen = startCleanup
        devLoopSection = startDevLoop
    }
    var refreshing by remember { mutableStateOf(false) }
    // How the terminal is shown; the header's Action menu sets them.
    var view by rememberSaveable(stateSaver = TermOptionsSaver) { mutableStateOf(if (keepView) TermLook.load(context) else TermOptions()) }
    // Keyed on the stored fields only: Freeze and Find toggles write nothing.
    val kept = view.copy(freeze = false, find = false)
    LaunchedEffect(kept) { if (keepView) TermLook.save(context, kept) }
    val shown = view.shown()
    // The terminal secret lives for this screen only, never on disk.
    val secret = remember { mutableStateOf<String?>(null) }
    val tailscale = remember(server) { onTailnet(server.host()) }
    // A computer paired before OFA gave out wake details hands them over once it is reached.
    val keepWake by rememberUpdatedState(wakeFound)
    // This screen's own copy: the route keeps the server it was opened with, which the save does not replace.
    var wake by remember(server) { mutableStateOf(server.wake) }
    LaunchedEffect(api) {
        val answer = reach { api.wakeDetails() }
        if (answer is Reach.Up && answer.wake != null && answer.wake != wake) {
            wake = answer.wake
            keepWake(answer.wake)
        }
    }
    // The feed outlives recompositions; it must call the latest callback.
    val onSignedOut by rememberUpdatedState(signedOut)
    val notAnswering = stringResource(R.string.not_answering)
    val needsUpdate = stringResource(R.string.needs_update)
    val refreshed = stringResource(R.string.usage_refreshing)
    val sentTo = stringResource(R.string.sent_to)

    fun say(text: String?) {
        text?.let { scope.launch { snackbar.showSnackbar(it) } }
    }

    // Prompts typed while the computer could not be reached; they are sent only when the user taps.
    // Its queue is the one every screen of this computer shares, so the bubble and the app never diverge.
    val outbox = remember(server.origin) { Outbox(context, server.origin, ::say) }
    LaunchedEffect(outbox) { outbox.prune() }

    /** Runs `call`; a 401 means OFA dropped this phone, so it pairs again. */
    suspend fun guarded(call: suspend () -> Unit) {
        try {
            call()
        } catch (failure: CancellationException) {
            throw failure
        } catch (failure: Exception) {
            when {
                failure is ApiError && failure.status == 401 -> onSignedOut(SignOut.Expired)
                // A route this OFA does not have yet: it needs the newer build.
                failure is ApiError && failure.status == 404 -> say(needsUpdate)
                else -> say(messages.describe(failure))
            }
        }
    }

    // One live feed while this screen is shown: it sends state as it changes, and
    // the terminal only while its tab is open. Its key restarts it on a change.
    val wide = rememberWide()
    val wantTerminal = terminalShown(tab, wide)
    val wantHealth = Prefs.showHealth
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(api, wantTerminal, wantHealth, shown.paneOnly, secret.value, legacy, reconnect) {
        if (legacy) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            // One dropped connection (the phone waking, Tailscale re-routing) is
            // retried quietly; only a second failure in a row is shown.
            var failures = 0
            while (true) {
                var wait = RECONNECT_MS
                try {
                    // Buffered, never conflated: the computer sends the agents and the
                    // queue only when they change, so a dropped one would stay stale.
                    // A full buffer pauses the socket's reader instead. An old
                    // terminal frame costs nothing: rendering keys on the newest.
                    api.live(wantTerminal, shown.paneOnly, secret.value, health = wantHealth).buffer(LIVE_BUFFER).collect { event ->
                        failures = 0
                        if (event !is Live.Unavailable) offline = null
                        when (event) {
                            is Live.Summary -> {
                                overview = event.overview
                                ApiPool.update(origin = server.origin, overview = event.overview)
                            }
                            is Live.Queue -> {
                                queue = event.items
                                ApiPool.update(origin = server.origin, queue = event.items)
                            }
                            is Live.AgentList -> {
                                received(event.agents)
                                seenDone = reconcileSeenDone(event.agents.agents, seenDone)
                                ApiPool.update(origin = server.origin, agents = event.agents)
                            }
                            is Live.HealthUpdate -> {
                                val nextHistory = (liveHealth?.history ?: HealthHistory()).append(event.health)
                                liveHealth = HealthReading(event.health, stale = false, history = nextHistory)
                                ApiPool.update(origin = server.origin, health = event.health)
                            }
                            is Live.Terminal -> {
                                screen = event.screen
                                terminalRefused = null
                            }
                            is Live.TerminalRefused -> {
                                terminalRefused = event.error
                                // A wrong key is forgotten so the form asks again.
                                if (event.error.code == "terminal_secret") secret.value = null
                            }
                            Live.Unavailable -> offline = notAnswering
                        }
                    }
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: ApiError) {
                    if (failure.status == 401) return@repeatOnLifecycle onSignedOut(SignOut.Expired)
                    // OFA answers 404 for a route it does not have: an older build, so poll instead.
                    if (failure.status == 404) {
                        legacy = true
                        return@repeatOnLifecycle
                    }
                    offline = messages.describe(failure)
                    wait = RETRY_MS
                } catch (failure: Exception) {
                    failures += 1
                    if (failures > 1) offline = messages.describe(failure)
                    wait = if (failures > 1) RETRY_MS else QUIET_RETRY_MS
                }
                // A feed that ends on purpose (OFA ends them after a few minutes) reconnects at once.
                delay(wait)
            }
        }
    }

    LaunchedEffect(api, legacy, wantTerminal, shown.paneOnly, secret.value, reconnect) {
        if (!legacy) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var known: String? = null
            while (true) {
                try {
                    coroutineScope {
                        val nextOverview = async { api.overview() }
                        val nextQueue = async { api.queue() }
                        val nextAgents = async { api.agents() }
                        overview = nextOverview.await()
                        queue = nextQueue.await()
                        received(nextAgents.await())
                    }
                    if (wantTerminal) {
                        api.screen(known, shown.paneOnly, secret.value)?.let {
                            known = it.revision
                            screen = it
                        }
                        terminalRefused = null
                    }
                    offline = null
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: ApiError) {
                    if (failure.status == 401) return@repeatOnLifecycle onSignedOut(SignOut.Expired)
                    if (failure.code in TERMINAL_CODES) {
                        terminalRefused = failure
                        if (failure.code == "terminal_secret") secret.value = null
                    } else {
                        offline = messages.describe(failure)
                    }
                } catch (failure: Exception) {
                    offline = messages.describe(failure)
                }
                delay(if (wantTerminal) TERMINAL_POLL_MS else POLL_MS)
            }
        }
    }

    val terminalReady = (screen != null || tab == CHAT_TAB) && terminalRefused == null
    LaunchedEffect(pendingFocus, terminalReady) {
        val pane = pendingFocus ?: return@LaunchedEffect
        if (!terminalReady) return@LaunchedEffect
        pendingFocus = null
        guarded { api.focus(pane, secret.value) }
    }

    // Rotating from side by side to one pane leaves the Agents tab: keep the terminal the user opened in view.
    var wasWide by remember { mutableStateOf(wide) }
    LaunchedEffect(wide) {
        if (wasWide && !wide && tab == AGENTS_TAB) tab = TERMINAL_TAB
        wasWide = wide
    }

    val zen = shown.zen && wantTerminal
    // Back leaves Zen first, rather than the computer.
    BackHandler(enabled = zen) { view = view.copy(zen = false, focus = false) }

    // The terminal in front, with no Browser or Changes left over it.
    fun showTerminal() {
        browserOpen = false
        changesOpen = false
        cleanupOpen = false
        devLoopSection = null
        // Side by side, the terminal is already in view unless the user is on Overview/Workspaces.
        if (!wide || tab != AGENTS_TAB) tab = TERMINAL_TAB
    }

    // One tab per tap: a second tap while the first is on its way does nothing.
    var tabPending by remember { mutableStateOf(false) }
    var newTabOpen by remember { mutableStateOf(false) }
    val tabOpened = stringResource(R.string.new_tab_done)
    val tabOpenedNamed = stringResource(R.string.new_tab_done_named)
    val openNewTab = { if (!tabPending) newTabOpen = true }
    fun createNewTab(name: String?) {
        if (tabPending) return
        tabPending = true
        scope.launch {
            try {
                guarded {
                    api.createTab(name, secret.value)
                    showTerminal()
                    say(if (name != null) tabOpenedNamed.format(name) else tabOpened)
                }
            } finally {
                tabPending = false
            }
        }
    }

    val desk = DeskActions(
        openAgent = { agent ->
            if (agent.status == "done") seenDone = seenDone + agent.paneId
            scope.launch {
                guarded {
                    api.focus(agent.paneId, secret.value, agent.hostId)
                    showTerminal()
                }
            }
        },
        focusWorkspace = { workspace ->
            workspace.id?.let { id -> scope.launch { guarded { api.focusWorkspace(id, secret.value, workspace.hostId) } } }
        },
        focusTab = { target -> scope.launch { guarded { api.focusTab(target.id, secret.value, target.hostId) } } },
        rename = { target, name -> scope.launch { guarded { api.renameTab(target.id, name, secret.value, target.hostId) } } },
        run = { command -> scope.launch { guarded { api.command(command, secret.value) } } },
        newTab = openNewTab,
        newAgent = {
            scope.launch {
                guarded {
                    api.command(Desk.Tab, secret.value)
                    // ponytail: waits for the new tab's shell instead of watching for it; poll the snapshot if 1.5 s is short.
                    delay(NEW_TAB_SETTLE_MS)
                    inputs.withLock { typing("claude", enter = true).forEach { api.type(it, secret.value) } }
                    showTerminal()
                }
            }
        },
        prompt = { agent, text ->
            scope.launch {
                guarded {
                    inputs.withLock { typing(text, enter = true).forEach { api.typeInto(agent.paneId, it, secret.value, agent.hostId) } }
                    say(sentTo.format(agent.label))
                }
            }
        },
        favorite = { agent ->
            val pane = agent.paneId
            val hostId = agent.hostId
            val (state, start) = pendingFavorites.begin(pane, !agent.favorite)
            pendingFavorites = state
            if (start) scope.launch {
                while (true) {
                    val request = pendingFavorites.next(pane) ?: break
                    var accepted = false
                    guarded {
                        try {
                            api.favorite(pane, request.favorite, hostId)
                            accepted = true
                        } catch (gone: ApiError) {
                            // The agent exited: drop the pending star quietly, not as an outdated OFA.
                            if (gone.code != "no_agent") throw gone
                        }
                    }
                    val server = liveAgents.agents.firstOrNull { it.paneId == pane && it.hostId == hostId }?.favorite
                    val (after, again) = pendingFavorites.done(pane, request.token, accepted, server == request.favorite)
                    pendingFavorites = after
                    if (!again) break
                }
            }
        },
    )

    val clipPulled = stringResource(R.string.clipboard_pulled)
    val clipEmpty = stringResource(R.string.clipboard_empty)
    val clipPushed = stringResource(R.string.clipboard_pushed)
    fun pullClipboard() {
        scope.launch {
            guarded {
                val payload = api.readClipboard(secret.value)
                if (payload.text.isEmpty()) {
                    say(clipEmpty)
                } else {
                    val cm = context.getSystemService(ClipboardManager::class.java)
                    cm?.setPrimaryClip(ClipData.newPlainText("OFA Desktop Clipboard", payload.text))
                    say(clipPulled)
                }
            }
        }
    }
    fun pushClipboard() {
        val cm = context.getSystemService(ClipboardManager::class.java)
        val text = cm?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
        if (text.isEmpty()) {
            say(clipEmpty)
            return
        }
        scope.launch {
            guarded {
                api.writeClipboard(text, secret.value)
                say(clipPushed)
            }
        }
    }

    val voicePrompt = stringResource(R.string.voice_prompt)
    val voiceUnavailable = stringResource(R.string.voice_unavailable)
    val voiceLoopLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            val spoken = result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.trim().orEmpty()
            if (spoken.isNotEmpty()) {
                scope.launch {
                    guarded { inputs.withLock { typing(spoken, enter = true).forEach { api.type(it, secret.value) } } }
                }
            }
        }
    }

    val actions = OverviewActions(
        approve = { confirm = Confirm.Approve(it) },
        reject = {
            // Gone from the list once the computer has it, as Approve does: the
            // feed sends the queue only when it changes, so a failed reject
            // removed at once would stay hidden while still pending.
            scope.launch {
                guarded {
                    api.decide(it.id, false)
                    queue = queue.filterNot { p -> p.id == it.id }
                }
            }
        },
        refreshUsage = {
            refreshing = true
            scope.launch {
                guarded {
                    api.refreshUsage()
                    say(refreshed)
                }
                refreshing = false
            }
        },
        switchProfile = { confirm = Confirm.Switch(it) },
        stop = { confirm = Confirm.Stop },
        openBrowser = { changesOpen = false; browserOpen = true },
        openChanges = { browserOpen = false; changesOpen = true },
        openSwitcher = { switcherOpen = true },
        newAgent = desk.newAgent,
        openTerminal = { tab = TERMINAL_TAB },
        openChatTab = { tab = CHAT_TAB },
        openAgents = { tab = AGENTS_TAB },
        assignTask = { dispatchOpen = true },
        openCleanup = { browserOpen = false; changesOpen = false; devLoopSection = null; cleanupOpen = true },
        openDevLoop = { browserOpen = false; changesOpen = false; cleanupOpen = false; devLoopSection = it },
        pullClipboard = ::pullClipboard,
        pushClipboard = ::pushClipboard,
    )

    // The hidden side panel, as the computer's left sidebar; the header's menu opens it.
    ModalNavigationDrawer(
        drawerState = drawer,
        gesturesEnabled = drawer.isOpen,
        drawerContent = {
            ModalDrawerSheet(drawerContainerColor = Palette.canvas, drawerShape = RoundedCornerShape(topEnd = 28.dp, bottomEnd = 28.dp)) {
                Sidebar(agents, desk, computers = back, browser = {
                    browserOpen = true
                    changesOpen = false
                }) { scope.launch { drawer.close() } }
            }
        },
    ) {
    // Movable, so a switch between the narrow and wide layout or into Zen keeps the tab's state: the
    // draft, and a camera, picker or voice result still to come. The latest arguments reach it through `content`.
    val terminalContent by rememberUpdatedState<@Composable () -> Unit> {
        TerminalTab(
            api = api,
            secret = secret,
            screen = screen,
            refused = terminalRefused,
            view = shown,
            keys = keys,
            agents = agents.agents,
            tabs = agents.tabs,
            openAgent = desk.openAgent,
            claude = overview?.claude,
            leaveZen = { view = view.copy(zen = false, focus = false) },
            closeFind = { view = view.copy(find = false) },
            say = ::say,
            work = scope,
            inputs = inputs,
            capture = capture,
            outbox = outbox,
            online = offline == null,
            retry = { reconnect++ },
            newTab = openNewTab,
            openActivity = { browserOpen = false; changesOpen = false; cleanupOpen = false; devLoopSection = DevLoopSection.Activity },
        ) { onSignedOut(SignOut.Expired) }
    }
    val terminalTab = remember { movableContentOf { terminalContent() } }

    Scaffold(
        containerColor = Palette.canvas,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            if (!zen) {
                val headerTitle = server.alias ?: overview?.company ?: server.name
                CompactHeader(
                    title = headerTitle,
                    subtitle = if (tailscale) "Tailscale · ${server.origin.removePrefix("http://")}" else server.origin,
                    online = offline == null,
                    meters = headerMeters(overview),
                    menu = { scope.launch { drawer.open() } },
                    computers = computers.takeIf { it.size > 1 }?.let { all ->
                        ComputerMenu(computerRows(all, server.origin, headerTitle), pick = { switchTo(it, tab) }, all = back)
                    },
                ) {
                    if (wantTerminal) {
                        Box {
                            // An icon, not a labelled chip: the label pushed the connection line off a narrow header.
                            IconButton(onClick = { actionsOpen = true }, modifier = Modifier.size(48.dp)) {
                                Icon(Icons.Rounded.Bolt, stringResource(R.string.actions), Modifier.size(20.dp), tint = Palette.muted)
                            }
                            TerminalActions(
                                expanded = actionsOpen,
                                view = shown,
                                dismiss = { actionsOpen = false },
                                change = { view = applyEdit(view, shown, it) },
                                toBottom = { scope.launch { guarded { api.scroll(-MAX_SCROLL, secret.value) } } },
                                toTop = { scope.launch { guarded { api.scroll(MAX_SCROLL, secret.value) } } },
                                keys = { keysOpen = true },
                                switcher = { switcherOpen = true },
                                newTab = openNewTab,
                                capture = capture,
                                say = ::say,
                            )
                        }
                    }
                    // Browser and Changes live in the ⋮ menu; the header keeps its room for the connection line.
                    Box {
                        IconButton(onClick = { menu = true }, modifier = Modifier.size(48.dp)) { Icon(Icons.Default.MoreVert, stringResource(R.string.more_options)) }
                        SaasMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.browser)) },
                                leadingIcon = { Icon(Icons.Rounded.Public, null, tint = Palette.muted) },
                                onClick = { menu = false; changesOpen = false; browserOpen = true },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.changes)) },
                                leadingIcon = { Icon(Icons.Rounded.Difference, null, tint = Palette.muted) },
                                onClick = { menu = false; browserOpen = false; changesOpen = true },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.cleanup_title)) },
                                leadingIcon = { Icon(Icons.Rounded.CleaningServices, null, tint = Palette.muted) },
                                onClick = { menu = false; browserOpen = false; changesOpen = false; devLoopSection = null; cleanupOpen = true },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.dev_tools_title)) },
                                leadingIcon = { Icon(Icons.Rounded.Build, null, tint = Palette.muted) },
                                onClick = { menu = false; browserOpen = false; changesOpen = false; cleanupOpen = false; devLoopSection = DevLoopSection.CostAndAwake },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.clipboard_pull)) },
                                leadingIcon = { Icon(Icons.Rounded.ContentPaste, null, tint = Palette.muted) },
                                onClick = { menu = false; pullClipboard() },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.clipboard_push)) },
                                leadingIcon = { Icon(Icons.Rounded.ContentCopy, null, tint = Palette.muted) },
                                onClick = { menu = false; pushClipboard() },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.theme)) },
                                leadingIcon = { Icon(Icons.Rounded.Palette, null, tint = Palette.muted) },
                                onClick = { menu = false; themeOpen = true },
                            )
                            if (ChatBubble.supported) DropdownMenuItem(
                                text = { Text(stringResource(R.string.chat_bubble)) },
                                leadingIcon = { Icon(Icons.Rounded.ChatBubble, null, tint = Palette.muted) },
                                onClick = { menu = false; openChat() },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.settings)) },
                                leadingIcon = { Icon(Icons.Rounded.Settings, null, tint = Palette.muted) },
                                onClick = { menu = false; settingsOpen = true },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.forget)) },
                                leadingIcon = { Icon(Icons.Rounded.LinkOff, null, tint = Palette.muted) },
                                onClick = { menu = false; confirm = Confirm.Forget },
                            )
                        }
                    }
                }
            }
        },
        // The tab bar floats over the content (below), so the content runs to the
        // screen's end and each screen keeps its own end clear of it.
        contentWindowInsets = WindowInsets(0),
    ) { padding ->
        Box(Modifier.padding(padding).consumeWindowInsets(padding).then(if (zen) Modifier.statusBarsPadding() else Modifier).fillMaxSize()) {
          CompositionLocalProvider(LocalBarInset provides if (zen) 0.dp else GlassBarInset) {
            Box(Modifier.fillMaxSize().hazeSource(haze)) {
            // The browser covers the tabs while open; the tab bar still leaves it.
            if (browserOpen) {
                BrowserScreen(api, secret.value, ::say) { browserOpen = false }
            } else if (changesOpen) {
                ChangesScreen(api, secret.value, ::say) { changesOpen = false }
            } else if (cleanupOpen) {
                CleanupScreen(api, secret, server.alias ?: overview?.company ?: server.name, ::say) { cleanupOpen = false }
            } else if (devLoopSection != null) {
                DevLoopScreen(
                    api = api,
                    secret = secret.value,
                    initialSection = devLoopSection ?: DevLoopSection.Activity,
                    onSendPrompt = { text ->
                        scope.launch {
                            guarded {
                                inputs.withLock { typing(text, enter = true).forEach { api.type(it, secret.value) } }
                            }
                        }
                    },
                    say = ::say,
                    close = { devLoopSection = null },
                )
            } else if (wide && !zen && (tab == AGENTS_TAB || tab == TERMINAL_TAB)) {
                SplitPanes(list = { AgentsTab(agents, desk, seenDone = seenDone) }, terminal = { terminalTab() })
            } else when (tab) {
                0 -> OverviewTab(
                    overview, agents, queue, offline, refreshing, actions, api,
                    secret = secret.value,
                    retry = { reconnect++ },
                    wakeBar = if (offline != null && canWake(server.copy(wake = wake))) ({ WakeAction(server.copy(wake = wake), woken = { reconnect++ }) }) else null,
                    liveHealth = liveHealth.takeIf { wantHealth },
                )
                1 -> WorkspacesTab(agents, desk)
                2 -> if (zen) terminalTab() else AgentsTab(agents, desk, seenDone = seenDone)
                CHAT_TAB -> ChatTab(
                    api = api,
                    secret = secret,
                    refused = terminalRefused,
                    agents = agents.agents,
                    tabs = agents.tabs,
                    claude = overview?.claude,
                    online = offline == null,
                    inputs = inputs,
                    outbox = outbox,
                    onOpenAgent = { agent ->
                        if (agent.status == "done") seenDone = seenDone + agent.paneId
                        scope.launch { guarded { api.focus(agent.paneId, secret.value, agent.hostId) } }
                    },
                    onOpenTerminal = { tab = TERMINAL_TAB },
                    onOpenActivity = { browserOpen = false; changesOpen = false; cleanupOpen = false; devLoopSection = DevLoopSection.Activity },
                    onSay = { say(it) },
                    onSignedOut = { onSignedOut(SignOut.Expired) },
                )
                else -> terminalTab()
            }
            }
          }
            if (!zen) {
                val agentsAttention = attentionCount(agents.agents, seenDone)
                GlassTabs(
                    items = listOf(
                        Icons.Default.Home to R.string.tab_overview,
                        Icons.Rounded.Workspaces to R.string.tab_workspaces,
                        Icons.Rounded.SmartToy to R.string.tab_agents,
                        Icons.Default.Edit to R.string.tab_terminal,
                        Icons.Rounded.Forum to R.string.tab_chat,
                    ),
                    selected = tab,
                    haze = haze,
                    modifier = Modifier.align(Alignment.BottomCenter),
                    badges = buildMap { if (agentsAttention > 0) put(AGENTS_TAB, agentsAttention) },
                ) {
                    browserOpen = false
                    changesOpen = false
                    cleanupOpen = false
                    devLoopSection = null
                    tab = it
                }
            }
            ReadAloud(
                api,
                agents,
                secret.value,
                // Top centre: the bottom holds the terminal's input row, and zen's buttons take the top corners.
                Modifier.align(Alignment.TopCenter).padding(top = 8.dp),
                onSpokeComplete = {
                    val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
                        putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                        putExtra(RecognizerIntent.EXTRA_PROMPT, voicePrompt)
                    }
                    try {
                        voiceLoopLauncher.launch(intent)
                    } catch (_: ActivityNotFoundException) {
                        say(voiceUnavailable)
                    }
                },
            )
        }
    }

    }

    if (keysOpen) {
        KeysSheet(
            keys = keys,
            // Under the terminal's lock: two quick taps (Up, then Enter) would
            // otherwise race on separate connections and may land swapped.
            send = { quick -> scope.launch { guarded { inputs.withLock { quick.inputs().forEach { api.type(it, secret.value) } } } } },
            change = {
                keys = it
                keyStore.save(it)
            },
            dismiss = { keysOpen = false },
        )
    }
    if (switcherOpen) QuickSwitcher(agents, desk) { switcherOpen = false }
    if (newTabOpen) {
        NewTabDialog(dismiss = { newTabOpen = false }) { name ->
            newTabOpen = false
            createNewTab(name)
        }
    }
    if (dispatchOpen) {
        val dispatchSecrets = remember(server.origin, secret.value) {
            mutableMapOf<String, String>().apply {
                secret.value?.let { put(server.origin, it) }
            }
        }
        val machine = MachineTelemetry(
            server = server,
            link = if (offline == null) MachineLink.Online else MachineLink.Offline,
            health = liveHealth?.health,
            overview = overview,
            agents = agents,
            queue = queue,
        )
        DispatchSheet(
            payload = DispatchPayload.Custom(),
            machines = listOf(machine),
            secrets = dispatchSecrets,
            linearApi = null,
            preselectedOrigin = server.origin,
            onRecord = dispatchHistory.add,
            onDispatched = { dispatchedServer, paneId, _, _ ->
                dispatchSecrets[dispatchedServer.origin]?.let { secret.value = it }
                say(dispatchedToast.format(dispatchedServer.label))
                if (paneId != null) tab = CHAT_TAB else tab = TERMINAL_TAB
            },
            onDismiss = { dispatchOpen = false },
            onError = ::say,
        )
    }
    if (themeOpen) ThemeDialog { themeOpen = false }
    // The chat opener lives here, not in the sheet: closing the sheet would
    // drop a permission answer still on its way.
    if (settingsOpen) SettingsDialog(openChat) { settingsOpen = false }

    confirm?.let { asked ->
        val (title, body, action) = when (asked) {
            Confirm.Stop -> Triple(R.string.stop_title, R.string.stop_body, R.string.stop)
            Confirm.Forget -> Triple(R.string.forget, R.string.forget_body, R.string.forget)
            is Confirm.Approve -> Triple(R.string.approve_title, null, R.string.approve)
            is Confirm.Switch -> Triple(R.string.switch_title, R.string.switch_body, R.string.switch_profile)
        }
        AlertDialog(
            onDismissRequest = { confirm = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(title)) },
            text = {
                Text(
                    when (asked) {
                        is Confirm.Approve -> asked.proposal.label
                        is Confirm.Switch -> asked.profile + "\n\n" + stringResource(R.string.switch_body)
                        else -> stringResource(body ?: title)
                    },
                )
            },
            dismissButton = { TextButton(onClick = { confirm = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(
                    onClick = {
                        confirm = null
                        scope.launch {
                            guarded {
                                when (asked) {
                                    Confirm.Stop -> say(api.stop())
                                    Confirm.Forget -> {
                                        // Forget here even when OFA cannot be reached; the computer can revoke later.
                                        runCatching { api.unpair() }
                                        onSignedOut(SignOut.Forgotten)
                                        return@guarded
                                    }
                                    is Confirm.Approve -> {
                                        api.decide(asked.proposal.id, true)
                                        queue = queue.filterNot { it.id == asked.proposal.id }
                                    }
                                    is Confirm.Switch -> {
                                        api.switchProfile(asked.profile)
                                        // Shown as current at once; the feed confirms it within a second.
                                        overview = overview?.let { it.copy(profiles = it.profiles?.copy(current = asked.profile)) }
                                    }
                                }
                            }
                        }
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = when (asked) {
                            is Confirm.Approve -> Palette.good
                            is Confirm.Switch -> Palette.accent
                            else -> Palette.bad
                        },
                    ),
                ) { Text(stringResource(action)) }
            },
        )
    }
}

private sealed interface Confirm {
    data object Stop : Confirm
    data object Forget : Confirm
    data class Approve(val proposal: Proposal) : Confirm
    data class Switch(val profile: String) : Confirm
}

private fun Server.host(): String = parseTarget(origin)?.host.orEmpty()

@Composable
fun Banner(text: String, icon: ImageVector = Icons.Default.Warning, retry: (() -> Unit)? = null) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(Palette.bad.copy(alpha = 0.12f))
            .border(1.dp, Palette.bad.copy(alpha = 0.25f), RoundedCornerShape(16.dp))
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, Modifier.size(20.dp), tint = Palette.bad)
        Spacer(Modifier.size(10.dp))
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = Palette.text)
        retry?.let { TextButton(onClick = it) { Text(stringResource(R.string.retry_connection)) } }
    }
}

/** One proposal waiting for approval, with Approve (when allowed) and Reject. */
@Composable
fun ProposalCard(proposal: Proposal, canApprove: Boolean, approve: (Proposal) -> Unit, reject: (Proposal) -> Unit) {
    Panel {
        Text(proposal.label, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
        proposal.issue?.let {
            Spacer(Modifier.height(4.dp))
            Text(it, style = MaterialTheme.typography.bodyMedium)
        }
        proposal.reason?.let {
            Spacer(Modifier.height(2.dp))
            Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        if (proposal.meta.isNotEmpty()) {
            Spacer(Modifier.height(4.dp))
            Text(proposal.meta, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        }
        Spacer(Modifier.height(14.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Button(
                onClick = { approve(proposal) },
                enabled = canApprove,
                shape = RoundedCornerShape(14.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Palette.good, contentColor = Palette.theme.on(Palette.good)),
                modifier = Modifier.weight(1f).height(46.dp),
            ) {
                Icon(Icons.Default.Check, null, Modifier.size(18.dp))
                Spacer(Modifier.size(6.dp))
                Text(stringResource(R.string.approve), fontWeight = FontWeight.SemiBold)
            }
            OutlinedButton(
                onClick = { reject(proposal) },
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, Palette.bad.copy(alpha = 0.65f)),
                modifier = Modifier.weight(1f).height(46.dp),
            ) {
                Icon(Icons.Default.Close, null, Modifier.size(18.dp), tint = Palette.bad)
                Spacer(Modifier.size(6.dp))
                Text(stringResource(R.string.reject), color = Palette.bad, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

@Composable
fun Empty(text: String) {
    Column(
        Modifier
            .fillMaxWidth()
            .padding(vertical = 40.dp, horizontal = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box(
            Modifier
                .size(64.dp)
                .clip(CircleShape)
                .background(Palette.surfaceContainerHigh),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Rounded.SmartToy, null, Modifier.size(32.dp), tint = Palette.muted)
        }
        Spacer(Modifier.height(14.dp))
        Text(
            text,
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        )
    }
}
