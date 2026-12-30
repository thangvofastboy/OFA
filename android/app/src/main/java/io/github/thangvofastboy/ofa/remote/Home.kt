package io.github.thangvofastboy.ofa.remote

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.os.Build
import android.os.SystemClock
import android.speech.RecognizerIntent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import androidx.activity.compose.BackHandler
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.rememberDrawerState
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.automirrored.rounded.Logout
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.ChatBubble
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Difference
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
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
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
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.LocalConfiguration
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

private const val RETRY_MS = 3_000L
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
    /** The tabs the user hid; the chat bubble, a terminal window, passes none. */
    hiddenTabs: Set<ComputerTab> = Prefs.hiddenTabs,
    /** Opens a tab of the all-computers screen for the side panel; null (the chat bubble) leaves those entries out. */
    hub: ((HubTab) -> Unit)? = null,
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
    val bar = barTabs(hiddenTabs)
    val shownTabs = bar.map { it.id }
    // Never opens on a hidden tab, and leaves one the user hides from Settings.
    var tab by rememberSaveable { mutableIntStateOf(resolveTab(startTab, shownTabs)) }
    // Also leaves a hidden tab an explicit link opened, on any toggle: accepted, as the bar shows no such tab.
    LaunchedEffect(shownTabs) { tab = resolveTab(tab, shownTabs) }
    var seenDone by remember { mutableStateOf<Set<String>>(emptySet()) }
    var alertedBlocked by remember(server.origin) { mutableStateOf<Set<Pair<String, Long?>>?>(null) }
    var confirm by remember { mutableStateOf<Confirm?>(null) }
    var menu by remember { mutableStateOf(false) }
    var actionsOpen by remember { mutableStateOf(false) }
    var keysOpen by remember { mutableStateOf(false) }
    val grid = rememberGridReturn()
    SideEffect { grid.paused = keysOpen || offline != null }
    // The terminal's inputs, one request at a time; here, not in its tab, so a
    // send still going when the tab is left keeps its place in line.
    val inputs = remember { Mutex() }
    // Chat's queued follow-ups and its send in flight, kept here so leaving the tab loses neither.
    val chatPromptQueue = remember { mutableStateOf(PromptQueueState()) }
    val chatInFlight = remember { mutableStateOf<ChatInFlight?>(null) }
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
    var profilesOpen by remember { mutableStateOf(false) }
    // The plugin group whose commands sheet is open: `profile`, `mods` or `tutien`.
    var commandsGroup by remember { mutableStateOf<String?>(null) }
    var devicesOpen by remember { mutableStateOf(false) }
    val dispatchHistory = rememberDispatchHistory(context, emptyList())
    val dispatchedToast = stringResource(R.string.dispatch_sent_toast)
    val openChat = rememberChatBubble()
    var browserOpen by rememberSaveable { mutableStateOf(false) }
    var changesOpen by rememberSaveable { mutableStateOf(false) }
    var cleanupOpen by rememberSaveable { mutableStateOf(startCleanup) }
    var pcControlOpen by rememberSaveable { mutableStateOf(false) }
    var devLoopSection by rememberSaveable { mutableStateOf(startDevLoop) }
    var orchestratorOpen by rememberSaveable { mutableStateOf(false) }
    var hostsOpen by rememberSaveable { mutableStateOf(false) }
    var pcSettingsOpen by rememberSaveable { mutableStateOf(false) }
    var servicesOpen by rememberSaveable { mutableStateOf(false) }
    var codeViewOpen by rememberSaveable { mutableStateOf(false) }
    // A pane to focus once the terminal answers (after the secret, if one is needed); none when the
    // link's tab is hidden, or the focus would fire later, when the user opens Chat or Terminal.
    var pendingFocus by remember { mutableStateOf(focusPane.takeIf { startTab in shownTabs }) }
    // Browser and Changes take the screen from the clean up, however they were opened.
    LaunchedEffect(browserOpen, changesOpen) {
        if (browserOpen || changesOpen) {
            cleanupOpen = false
            pcControlOpen = false
            devLoopSection = null
            orchestratorOpen = false
            hostsOpen = false
            pcSettingsOpen = false
            servicesOpen = false
            codeViewOpen = false
        }
    }
    LaunchedEffect(cleanupOpen) {
        if (cleanupOpen) {
            devLoopSection = null
            pcControlOpen = false
            orchestratorOpen = false
            hostsOpen = false
            pcSettingsOpen = false
            servicesOpen = false
            codeViewOpen = false
        }
    }
    // A widget or Hub link to this computer while it is open: switch to its tab or Clean up, keeping drafts and the terminal.
    LaunchedEffect(launch) {
        if (launch == 0) return@LaunchedEffect
        tab = resolveTab(startTab, shownTabs)
        pendingFocus = focusPane.takeIf { startTab in shownTabs }
        browserOpen = false
        changesOpen = false
        cleanupOpen = startCleanup
        pcControlOpen = false
        devLoopSection = startDevLoop
        orchestratorOpen = false
        hostsOpen = false
        pcSettingsOpen = false
        servicesOpen = false
        codeViewOpen = false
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
    val commandTyped = stringResource(R.string.claude_cmd_typed)
    val alertBlockedFmt = stringResource(R.string.alert_blocked)

    // Said in the same turn (an outbox pass and the failure that stopped it) shows as one message,
    // rather than each dismissing the last before it is read.
    val unsaid = remember { mutableListOf<String>() }
    fun say(text: String?) {
        text ?: return
        unsaid += text
        if (unsaid.size > 1) return
        scope.launch {
            val joined = joinSaid(unsaid) { context.resources.getQuantityString(R.plurals.say_more, it, it) }
            unsaid.clear()
            snackbar.currentSnackbarData?.dismiss()
            snackbar.showSnackbar(joined)
        }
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
                signsOut(failure) -> onSignedOut(SignOut.Expired)
                // A route this OFA does not have yet: it needs the newer build.
                failure is ApiError && failure.status == 404 -> say(needsUpdate)
                else -> say(messages.describe(failure))
            }
        }
    }

    /** Switches the computer's claude-swap profile and shows it as current at once; the feed confirms it within a second. */
    suspend fun switchProfileTo(profile: String) {
        api.switchProfile(profile)
        overview = overview?.let { it.copy(profiles = it.profiles?.copy(current = profile)) }
    }

    // One live feed while this screen is shown: it sends state as it changes, and
    // the terminal only while its tab is open. Its key restarts it on a change.
    val wide = rememberWide()
    val wantTerminal = terminalShown(tab, wide)
    val wantHealth = Prefs.showHealth
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    NetworkReconnectEffect { reconnect++ }
    LaunchedEffect(api, wantTerminal, wantHealth, shown.paneOnly, secret.value, legacy, reconnect) {
        if (legacy) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            // One dropped connection (the phone waking, Tailscale re-routing) is
            // retried quietly; only a second failure in a row is shown.
            var failures = 0
            // When the computer last said it is not answering, until a good event; a blip shows nothing.
            var silentSince: Long? = null
            while (true) {
                var wait: Long
                val opened = SystemClock.elapsedRealtime()
                try {
                    // Buffered, never conflated: the computer sends the agents and the
                    // queue only when they change, so a dropped one would stay stale.
                    // A full buffer pauses the socket's reader instead. An old
                    // terminal frame costs nothing: rendering keys on the newest.
                    api.live(wantTerminal, shown.paneOnly, secret.value, health = wantHealth).buffer(LIVE_BUFFER).collect { event ->
                        failures = 0
                        if (event !is Live.Unavailable) {
                            silentSince = null
                            offline = null
                        } else if (silentSince == null) {
                            silentSince = SystemClock.elapsedRealtime()
                            launch {
                                delay(UNAVAILABLE_GRACE_MS)
                                // A more specific message, such as a failed reconnect's, is kept.
                                if (offline == null && bannerDue(silentSince, SystemClock.elapsedRealtime())) offline = notAnswering
                            }
                        }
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
                                seenDone = reconcileSeenDone(event.agents.agents, seenDone, event.agents.tabs)
                                ApiPool.update(origin = server.origin, agents = event.agents)
                                val currentBlocked = event.agents.agents
                                    .filter { it.status == "blocked" }
                                    .mapTo(HashSet()) { it.paneId to it.stateSeq }
                                NoticeLedger.reconcileBlocked(context, server.origin, currentBlocked)
                                val prevAlerted = alertedBlocked
                                if (prevAlerted == null) {
                                    NoticeLedger.seedBlocked(context, server.origin, currentBlocked)
                                } else if (Prefs.alerts) {
                                    val filter = Prefs.notifyFilter()
                                    val quietNow = Prefs.quietEnabled && isQuietHour(currentHourOfDay(), Prefs.quietStart, Prefs.quietEnd)
                                    val locked = Prefs.lock(context)
                                    val focusedId = event.agents.agents.firstOrNull { it.focused }?.paneId
                                    val watching = tab == CHAT_TAB || tab == TERMINAL_TAB
                                    event.agents.agents
                                        .filter { it.status == "blocked" && filter.allowsBlocked(it) && (it.paneId to it.stateSeq) !in prevAlerted }
                                        .filterNot { isAgentMuted(it, Prefs.mutedWorkspaces, Prefs.mutedAgents) }
                                        .filterNot { watching && it.paneId == focusedId }
                                        .forEach { agent ->
                                            if (!NoticeLedger.tryClaimBlocked(context, server.origin, agent.paneId, agent.stateSeq)) {
                                                return@forEach
                                            }
                                            // Its own coroutine: a slow question (an agent stuck answering) must not hold up the feed.
                                            scope.launch {
                                                try {
                                                    var notifiedOrQuiet = quietNow || !Prefs.notifyInForeground
                                                    if (!quietNow && Prefs.notifyInForeground) {
                                                        val question = if (agent.paneId == focusedId) {
                                                            try {
                                                                api.question(agent.paneId, secret.value)
                                                            } catch (c: CancellationException) {
                                                                throw c
                                                            } catch (_: Exception) {
                                                                null
                                                            }
                                                        } else {
                                                            null
                                                        }
                                                        val notice = blockedNotice(
                                                            origin = server.origin,
                                                            computerLabel = server.label,
                                                            many = computers.size > 1,
                                                            agent = agent,
                                                            detail = null,
                                                            question = question,
                                                            can = Abilities(overview?.approve, ReplyRefusals.contains(server.origin)),
                                                            locked = locked,
                                                            sdkBelow31 = Build.VERSION.SDK_INT < Build.VERSION_CODES.S,
                                                            quickActions = filter.quickActions,
                                                        )
                                                        notifiedOrQuiet = Notifier.postIfFresh(context, notice, locked)
                                                    }
                                                    if (notifiedOrQuiet) {
                                                        say(alertBlockedFmt.format(agent.label))
                                                    }
                                                } catch (c: CancellationException) {
                                                    throw c
                                                } catch (_: Exception) {
                                                    // A notice that cannot be built is dropped; this coroutine has no feed loop to catch it.
                                                }
                                            }
                                        }
                                }
                                alertedBlocked = currentBlocked
                            }
                            is Live.Notifications -> {
                                val filter = Prefs.notifyFilter()
                                val quietNow = Prefs.quietEnabled && isQuietHour(currentHourOfDay(), Prefs.quietStart, Prefs.quietEnd)
                                val locked = Prefs.lock(context)
                                val activeBlockedPanes = liveAgents.agents.asSequence()
                                    .filter { it.status == "blocked" }
                                    .mapTo(HashSet()) { it.paneId }
                                val favoritePanes = liveAgents.agents.asSequence()
                                    .filter { it.favorite }
                                    .mapTo(HashSet()) { it.paneId }
                                val (nextSeen, freshNotices) = remoteEventNotices(
                                    origin = server.origin,
                                    computerLabel = server.label,
                                    many = computers.size > 1,
                                    items = event.items,
                                    lastSeenId = NoticeLedger.lastEventId(context, server.origin),
                                    locked = locked,
                                    mutedWorkspaces = Prefs.mutedWorkspaces,
                                    mutedAgents = Prefs.mutedAgents,
                                    quietNow = quietNow,
                                    activeBlockedPanes = activeBlockedPanes,
                                    secretRefused = ReplyRefusals.contains(server.origin),
                                    sdkBelow31 = Build.VERSION.SDK_INT < Build.VERSION_CODES.S,
                                    filter = filter,
                                    favoritePanes = favoritePanes,
                                )
                                NoticeLedger.setLastEventId(context, server.origin, nextSeen)
                                if (Prefs.alerts && freshNotices.isNotEmpty()) {
                                    if (Prefs.notifyInForeground) {
                                        val posted = freshNotices.filter { Notifier.postIfFresh(context, it, locked) }
                                        posted.lastOrNull()?.title?.let(::say)
                                    } else {
                                        freshNotices.lastOrNull()?.title?.let(::say)
                                    }
                                }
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
                            Live.Unavailable -> Unit
                        }
                    }
                    // A feed that ends on purpose (OFA ends them after a few minutes) reconnects at once.
                    wait = cleanEndDelayMs(SystemClock.elapsedRealtime() - opened)
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: Exception) {
                    when (feedFailure(failure)) {
                        FeedFailure.SignedOut -> return@repeatOnLifecycle onSignedOut(SignOut.Expired)
                        // OFA answers 404 for a route it does not have: an older build, so poll instead.
                        FeedFailure.Legacy -> {
                            legacy = true
                            return@repeatOnLifecycle
                        }
                        FeedFailure.Shown -> {
                            offline = messages.describe(failure)
                            wait = RETRY_MS
                        }
                        FeedFailure.Transient -> {
                            failures += 1
                            if (failures >= 3) offline = messages.describe(failure)
                            wait = sseReconnectDelayMs(failures)
                        }
                    }
                }
                delay(wait)
            }
        }
    }

    LaunchedEffect(api, legacy, wantTerminal, shown.paneOnly, secret.value, reconnect) {
        if (!legacy) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var known: String? = null
            var failures = 0
            var listsAt: Long? = null
            while (true) {
                try {
                    // The lists keep their own slower cadence while the screen is polled.
                    if (legacyListsDue(listsAt, SystemClock.elapsedRealtime(), POLL_MS)) {
                        val started = SystemClock.elapsedRealtime()
                        coroutineScope {
                            val nextOverview = async { api.overview() }
                            val nextQueue = async { api.queue() }
                            val nextAgents = async { api.agents() }
                            overview = nextOverview.await()
                            queue = nextQueue.await()
                            received(nextAgents.await())
                        }
                        listsAt = started
                    }
                    if (wantTerminal) {
                        api.screen(known, shown.paneOnly, secret.value)?.let {
                            known = it.revision
                            screen = it
                        }
                        terminalRefused = null
                    }
                    offline = null
                    failures = 0
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: ApiError) {
                    if (failure.status == 401) return@repeatOnLifecycle onSignedOut(SignOut.Expired)
                    if (failure.code in TERMINAL_CODES) {
                        terminalRefused = failure
                        if (failure.code == "terminal_secret") secret.value = null
                    } else {
                        failures += 1
                        offline = messages.describe(failure)
                    }
                } catch (failure: Exception) {
                    failures += 1
                    offline = messages.describe(failure)
                }
                delay(backoffDelayMs(if (wantTerminal) TERMINAL_POLL_MS else POLL_MS, failures))
            }
        }
    }

    // Derived, so a terminal frame does not recompose all of Home: only the answer matters here.
    val terminalReady by remember { derivedStateOf { (screen != null || tab == CHAT_TAB) && terminalRefused == null } }
    LaunchedEffect(pendingFocus, terminalReady) {
        val pane = pendingFocus ?: return@LaunchedEffect
        if (!terminalReady) return@LaunchedEffect
        pendingFocus = null
        guarded { api.focus(pane, secret.value) }
    }

    // Rotating from side by side to one pane leaves the Agents tab: keep the terminal the user opened in view.
    var wasWide by remember { mutableStateOf(wide) }
    LaunchedEffect(wide) {
        if (wasWide && !wide && tab == AGENTS_TAB && TERMINAL_TAB in shownTabs) tab = TERMINAL_TAB
        wasWide = wide
    }

    val zen = shown.zen && wantTerminal
    // Back leaves Zen first, rather than the computer.
    BackHandler(enabled = zen) { view = view.copy(zen = false, focus = false) }
    LaunchedEffect(tab) { grid.opened = gridKeepsReturn(grid.opened, tab) }
    BackHandler(enabled = gridBackEnabled(grid.opened, zen, wide, tab)) { grid.opened = false; tab = AGENTS_TAB }

    // The terminal in front, with no Browser or Changes left over it.
    fun showTerminal() {
        browserOpen = false
        changesOpen = false
        cleanupOpen = false
        pcControlOpen = false
        devLoopSection = null
        orchestratorOpen = false
        hostsOpen = false
        pcSettingsOpen = false
        servicesOpen = false
        codeViewOpen = false
        // Side by side, the terminal is already in view unless the user is on Overview/Workspaces.
        if (!wide || tab != AGENTS_TAB) tab = TERMINAL_TAB
    }

    // One tab per tap: a second tap while the first is on its way does nothing.
    var tabPending by remember { mutableStateOf(false) }
    var newTabOpen by remember { mutableStateOf(false) }
    var notesWorkspace by remember { mutableStateOf<Workspace?>(null) }
    val tabOpened = stringResource(R.string.new_tab_done)
    val tabOpenedNamed = stringResource(R.string.new_tab_done_named)
    val tabClosedText = stringResource(R.string.tab_closed)
    val tabDuplicatedText = stringResource(R.string.tab_duplicated)
    val agentClosedText = stringResource(R.string.agent_closed)
    val agentDuplicatedText = stringResource(R.string.agent_duplicated)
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
    fun duplicateTab(target: Tab) {
        scope.launch {
            guarded {
                api.duplicateTab(target.id, secret.value, target.hostId)
                say(tabDuplicatedText)
            }
        }
    }
    fun duplicateAgent(target: Agent) {
        scope.launch {
            guarded {
                api.duplicateAgent(target.paneId, secret.value, target.hostId)
                val runtime = detectAgentRuntime(target.label, target.title)
                if (runtime != null) {
                    delay(NEW_TAB_SETTLE_MS)
                    inputs.withLock { api.type(typing(runtime.command, enter = true), secret.value) }
                }
                say(agentDuplicatedText)
            }
        }
    }
    fun requestCloseTab(target: Tab) {
        if (Prefs.confirmClose) {
            confirm = Confirm.CloseTab(target)
        } else {
            scope.launch {
                guarded {
                    api.closeTab(target.id, secret.value, target.hostId)
                    say(tabClosedText)
                }
            }
        }
    }
    fun requestCloseAgent(target: Agent) {
        if (Prefs.confirmClose) {
            confirm = Confirm.CloseAgent(target)
        } else {
            scope.launch {
                guarded {
                    api.closeAgent(target.paneId, secret.value, target.hostId)
                    say(agentClosedText)
                }
            }
        }
    }

    val desk = DeskActions(
        openAgent = { agent ->
            if (agent.status == "done") seenDone = seenDone + agent.paneId
            val fromGrid = grid.take()
            scope.launch {
                guarded {
                    api.focus(agent.paneId, secret.value, agent.hostId)
                    grid.opened = gridOpened(fromGrid, wide)
                    showTerminal()
                }
            }
        },
        focusWorkspace = { workspace ->
            workspace.id?.let { id -> scope.launch { guarded { api.focusWorkspace(id, secret.value, workspace.hostId) } } }
        },
        focusTab = { target -> scope.launch { guarded { api.focusTab(target.id, secret.value, target.hostId) } } },
        rename = { target, name -> scope.launch { guarded { api.renameTab(target.id, name, secret.value, target.hostId) } } },
        renameWorkspace = { target, name -> scope.launch { guarded { api.renameWorkspace(target.id, name, secret.value, target.hostId) } } },
        renamePane = { target, name -> scope.launch { guarded { api.renamePane(target.id, name, secret.value, target.hostId) } } },
        worktreeNotes = { notesWorkspace = it },
        canNotes = true,
        newWorktree = { workspace, branch ->
            workspace.id?.let { id -> scope.launch { guarded { api.newWorktree(id, branch, secret.value) } } }
        },
        run = { command -> scope.launch { guarded { api.command(command, secret.value) } } },
        newTab = openNewTab,
        newAgent = {
            scope.launch {
                guarded {
                    api.command(Desk.Tab, secret.value)
                    // ponytail: waits for the new tab's shell instead of watching for it; poll the snapshot if 1.5 s is short.
                    delay(NEW_TAB_SETTLE_MS)
                    inputs.withLock { api.type(typing("claude", enter = true), secret.value) }
                    showTerminal()
                }
            }
        },
        prompt = { agent, text ->
            scope.launch {
                guarded {
                    inputs.withLock { api.typeInto(agent.paneId, typing(text, enter = true), secret.value, agent.hostId) }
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
        duplicateAgent = ::duplicateAgent,
        closeAgent = ::requestCloseAgent,
        duplicateTab = ::duplicateTab,
        closeTab = ::requestCloseTab,
        subAgents = { panes, sent -> api.claudeSubAgents(panes, sent) },
        subAgentsServer = api.origin,
        subAgentsToken = server.token,
        subAgentsSecret = secret.value,
        peek = { asks, sent -> api.peekAgents(asks, sent) },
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
                    guarded { inputs.withLock { api.type(typing(spoken, enter = true), secret.value) } }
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
        openCleanup = { browserOpen = false; changesOpen = false; pcControlOpen = false; devLoopSection = null; orchestratorOpen = false; hostsOpen = false; pcSettingsOpen = false; servicesOpen = false; codeViewOpen = false; cleanupOpen = true },
        openPcControl = { browserOpen = false; changesOpen = false; cleanupOpen = false; devLoopSection = null; orchestratorOpen = false; hostsOpen = false; pcSettingsOpen = false; servicesOpen = false; codeViewOpen = false; pcControlOpen = true },
        openDevLoop = { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; orchestratorOpen = false; hostsOpen = false; pcSettingsOpen = false; servicesOpen = false; codeViewOpen = false; devLoopSection = it },
        pullClipboard = ::pullClipboard,
        pushClipboard = ::pushClipboard,
    )

    // The hidden side panel, as the computer's left sidebar; the header's menu opens it.
    ModalNavigationDrawer(
        drawerState = drawer,
        gesturesEnabled = drawer.isOpen,
        drawerContent = {
            ModalDrawerSheet(drawerContainerColor = Palette.canvas, drawerShape = RoundedCornerShape(topEnd = 28.dp, bottomEnd = 28.dp)) {
                val closeDrawer: () -> Unit = { scope.launch { drawer.close() } }
                FeatureDrawer(
                    open = drawer.isOpen,
                    groups = drawerGroups(
                        DrawerAvailability(
                            shown = AppFeature.entries.filter(Prefs::shows).toSet(),
                            profiles = overview?.profiles?.list?.isNotEmpty() == true,
                            chatBubble = ChatBubble.supported,
                            devices = Tailnet.supported,
                            hub = hub != null,
                            agentsGrid = AGENTS_TAB in shownTabs,
                        ),
                    ),
                    close = closeDrawer,
                    pick = { entry ->
                        when (entry) {
                            DrawerEntry.AssignTask -> actions.assignTask()
                            DrawerEntry.Orchestrator -> { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; devLoopSection = null; hostsOpen = false; pcSettingsOpen = false; servicesOpen = false; codeViewOpen = false; orchestratorOpen = true }
                            DrawerEntry.Tasks -> hub?.invoke(HubTab.Tasks)
                            DrawerEntry.Workspaces -> Unit
                            DrawerEntry.FleetAgents -> hub?.invoke(HubTab.Agents)
                            DrawerEntry.AgentsGrid -> { grid.show(context, AgentView.Grid); showTerminal(); tab = AGENTS_TAB }
                            DrawerEntry.Profiles -> profilesOpen = true
                            DrawerEntry.ProfileCommands, DrawerEntry.ModsCommands, DrawerEntry.TutienCommands -> commandsGroup = entry.commands
                            DrawerEntry.Browser -> actions.openBrowser()
                            DrawerEntry.Changes -> actions.openChanges()
                            DrawerEntry.Services -> { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; devLoopSection = null; orchestratorOpen = false; hostsOpen = false; pcSettingsOpen = false; codeViewOpen = false; servicesOpen = true }
                            DrawerEntry.Cleanup -> actions.openCleanup()
                            DrawerEntry.PcControl -> actions.openPcControl()
                            DrawerEntry.Devices -> devicesOpen = true
                            DrawerEntry.Reports -> actions.openDevLoop(DevLoopSection.Reports)
                            DrawerEntry.CodeView -> { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; devLoopSection = null; orchestratorOpen = false; hostsOpen = false; pcSettingsOpen = false; servicesOpen = false; codeViewOpen = true }
                            DrawerEntry.DevTools -> actions.openDevLoop(DevLoopSection.CostAndAwake)
                            DrawerEntry.Computers -> back()
                            DrawerEntry.HostsAndPorts -> { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; devLoopSection = null; orchestratorOpen = false; pcSettingsOpen = false; servicesOpen = false; codeViewOpen = false; hostsOpen = true }
                            DrawerEntry.Studio -> hub?.invoke(HubTab.Studio)
                            DrawerEntry.Theme -> themeOpen = true
                            DrawerEntry.PcSettings -> { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; devLoopSection = null; orchestratorOpen = false; hostsOpen = false; servicesOpen = false; codeViewOpen = false; pcSettingsOpen = true }
                            DrawerEntry.ChatBubble -> openChat()
                            DrawerEntry.Settings -> settingsOpen = true
                        }
                    },
                ) {
                    Sidebar(agents, desk, computers = back, browser = actions.openBrowser.takeIf { Prefs.shows(AppFeature.Browser) }, close = closeDrawer)
                }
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
            workspaces = agents.workspaces,
            openAgent = desk.openAgent,
            focusTab = desk.focusTab,
            showHost = agents.hosts.size > 1,
            hostIds = agents.hosts.map { it.id },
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
            openActivity = { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; orchestratorOpen = false; hostsOpen = false; pcSettingsOpen = false; servicesOpen = false; codeViewOpen = false; devLoopSection = DevLoopSection.Activity },
            openAllKeys = { keysOpen = true },
            seenDone = seenDone,
            onMarkSeenDone = { seenDone = seenDone + it },
            onToggleFavoriteAgent = desk.favorite,
            onDuplicateTab = ::duplicateTab,
            onCloseTab = ::requestCloseTab,
            onDuplicateAgent = ::duplicateAgent,
            onCloseAgent = ::requestCloseAgent,
        ) { onSignedOut(SignOut.Expired) }
    }
    val terminalTab = remember { movableContentOf { terminalContent() } }

    Scaffold(
        containerColor = Palette.canvas,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            if (!zen) {
                val headerTitle = server.alias ?: overview?.company ?: server.name
                val termOrChat = (tab == TERMINAL_TAB || tab == CHAT_TAB) &&
                    !browserOpen && !changesOpen && !cleanupOpen && !pcControlOpen && devLoopSection == null && !orchestratorOpen && !hostsOpen && !pcSettingsOpen && !servicesOpen && !codeViewOpen
                val compactHeader = Prefs.compactHeaders && termOrChat
                val headerBtnSize = if (compactHeader) 36.dp else 48.dp
                val headerWidth = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
                CompactHeader(
                    title = headerTitle,
                    subtitle = headerSubtitle(
                        if (tailscale) "Tailscale · ${server.origin.removePrefix("http://")}" else server.origin,
                        overview,
                        stringResource(R.string.waiting_for_login_badge),
                    ),
                    online = offline == null,
                    meters = headerMeters(overview, agents),
                    menu = { scope.launch { drawer.open() } },
                    computers = computers.takeIf { it.size > 1 }?.let { all ->
                        ComputerMenu(computerRows(all, server.origin, headerTitle), pick = { switchTo(it, tab) }, all = back)
                    },
                    compact = compactHeader,
                    metersWhenNarrow = termOrChat,
                    profiles = overview?.profiles,
                    // Opening the menu and picking are already two deliberate taps: no dialog.
                    switchProfile = { scope.launch { guarded { switchProfileTo(it) } } },
                ) {
                    if (wantTerminal) {
                        Box {
                            // An icon, not a labelled chip: the label pushed the connection line off a narrow header.
                            IconButton(onClick = { actionsOpen = true }, modifier = Modifier.size(headerBtnSize)) {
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
                                pcControl = { browserOpen = false; changesOpen = false; cleanupOpen = false; devLoopSection = null; orchestratorOpen = false; pcControlOpen = true }
                                    .takeIf { Prefs.shows(AppFeature.PcControl) },
                                capture = capture,
                                say = ::say,
                            )
                        }
                    }
                    IconButton(onClick = { dispatchOpen = true }, modifier = Modifier.size(headerBtnSize)) {
                        Icon(Icons.Rounded.RocketLaunch, stringResource(R.string.dispatch_quick_action), Modifier.size(20.dp), tint = FeatureHue.Tasks.color)
                    }
                    if (exitInHeader(headerWidth.value.toInt(), termOrChat)) {
                        IconButton(onClick = { AppExit.exit(context) }, modifier = Modifier.size(headerBtnSize)) {
                            Icon(Icons.AutoMirrored.Rounded.Logout, stringResource(R.string.exit_app), Modifier.size(20.dp), tint = Palette.muted)
                        }
                    }
                    // Browser and Changes live in the ⋮ menu; the header keeps its room for the connection line.
                    Box {
                        IconButton(onClick = { menu = true }, modifier = Modifier.size(headerBtnSize)) { Icon(Icons.Default.MoreVert, stringResource(R.string.more_options)) }
                        TintedMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            item(R.string.browser, Icons.Rounded.Public, visible = Prefs.shows(AppFeature.Browser)) { changesOpen = false; browserOpen = true }
                            item(R.string.changes, Icons.Rounded.Difference, visible = Prefs.shows(AppFeature.Changes)) { browserOpen = false; changesOpen = true }
                            item(R.string.cleanup_title, Icons.Rounded.CleaningServices, visible = Prefs.shows(AppFeature.Cleanup)) {
                                browserOpen = false; changesOpen = false; devLoopSection = null; orchestratorOpen = false; cleanupOpen = true
                            }
                            item(R.string.reports_title, Icons.Rounded.BarChart, visible = Prefs.shows(AppFeature.Reports)) {
                                browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; orchestratorOpen = false; devLoopSection = DevLoopSection.Reports
                            }
                            item(R.string.dev_tools_title, Icons.Rounded.Build, visible = Prefs.shows(AppFeature.DevTools)) {
                                browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; orchestratorOpen = false; devLoopSection = DevLoopSection.CostAndAwake
                            }
                            item(R.string.pc_control_title, Icons.Rounded.Computer, visible = Prefs.shows(AppFeature.PcControl)) {
                                browserOpen = false; changesOpen = false; cleanupOpen = false; devLoopSection = null; orchestratorOpen = false; pcControlOpen = true
                            }
                            item(R.string.clipboard_pull, Icons.Rounded.ContentPaste) { pullClipboard() }
                            item(R.string.clipboard_push, Icons.Rounded.ContentCopy) { pushClipboard() }
                            item(R.string.theme, Icons.Rounded.Palette) { themeOpen = true }
                            item(R.string.chat_bubble, Icons.Rounded.ChatBubble, visible = ChatBubble.supported) { openChat() }
                            item(R.string.settings, Icons.Rounded.Settings) { settingsOpen = true }
                            item(R.string.forget, Icons.Rounded.LinkOff, danger = true) { confirm = Confirm.Forget }
                            item(R.string.exit_app, Icons.AutoMirrored.Rounded.Logout) { AppExit.exit(context) }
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
                Readable { ChangesScreen(api, secret.value, ::say) { changesOpen = false } }
            } else if (cleanupOpen) {
                Readable { CleanupScreen(api, secret, server.alias ?: overview?.company ?: server.name, ::say) { cleanupOpen = false } }
            } else if (pcControlOpen) {
                Readable { PcControlScreen(
                    api = api,
                    secret = secret.value,
                    hostName = server.alias ?: overview?.company ?: server.name,
                    say = ::say,
                    onPullClipboard = ::pullClipboard,
                    onPushClipboard = ::pushClipboard,
                    close = { pcControlOpen = false },
                ) }
            } else if (devLoopSection != null) {
                Readable { DevLoopScreen(
                    api = api,
                    secret = secret.value,
                    initialSection = devLoopSection ?: DevLoopSection.Activity,
                    onSendPrompt = { text ->
                        scope.launch {
                            guarded {
                                inputs.withLock { api.type(typing(text, enter = true), secret.value) }
                            }
                        }
                    },
                    say = ::say,
                    close = { devLoopSection = null },
                    overview = overview,
                    agents = agents,
                    dispatchRecords = dispatchHistory.records,
                    serverOrigin = server.origin,
                ) }
            } else if (orchestratorOpen) {
                Readable { OrchestratorScreen(api, secret.value, agents, ::say) { orchestratorOpen = false } }
            } else if (hostsOpen) {
                Readable { DevicesScreen(api, secret.value, agents, ::say, onOpenCleanup = { hostsOpen = false; cleanupOpen = true }) { hostsOpen = false } }
            } else if (pcSettingsOpen) {
                Readable { PcSettingsScreen(api, secret.value, ::say) { pcSettingsOpen = false } }
            } else if (servicesOpen) {
                Readable { ServicesScreen(api, secret.value, ::say) { servicesOpen = false } }
            } else if (codeViewOpen) {
                Readable { CodeViewScreen(api, secret.value, agents, ::say) { codeViewOpen = false } }
            } else if (wide && !zen && (tab == AGENTS_TAB || tab == TERMINAL_TAB)) {
                SplitPanes(list = { AgentsTab(agents, desk, seenDone = seenDone, grid = grid) }, terminal = { terminalTab() })
            } else when (tab) {
                0 -> Readable { OverviewTab(
                    overview, agents, queue, offline, refreshing, actions, api,
                    secret = secret.value,
                    retry = { reconnect++ },
                    wakeBar = if (offline != null && canWake(server.copy(wake = wake))) ({ WakeAction(server.copy(wake = wake), woken = { reconnect++ }) }) else null,
                    liveHealth = { liveHealth.takeIf { wantHealth } },
                    hiddenTabs = hiddenTabs,
                ) }
                1 -> Readable { WorkspacesTab(agents, desk) }
                2 -> if (zen) terminalTab() else Readable { AgentsTab(agents, desk, seenDone = seenDone, grid = grid) }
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
                    work = scope,
                    promptQueueState = chatPromptQueue,
                    inFlightState = chatInFlight,
                    onOpenAgent = { agent ->
                        if (agent.status == "done") seenDone = seenDone + agent.paneId
                        scope.launch { guarded { api.focus(agent.paneId, secret.value, agent.hostId) } }
                    },
                    onOpenTerminal = { tab = TERMINAL_TAB },
                    onOpenActivity = { browserOpen = false; changesOpen = false; cleanupOpen = false; pcControlOpen = false; orchestratorOpen = false; devLoopSection = DevLoopSection.Activity },
                    onOpenAllKeys = { keysOpen = true },
                    onSay = { say(it) },
                    onSignedOut = { onSignedOut(SignOut.Expired) },
                    workspaces = agents.workspaces,
                    showHost = agents.hosts.size > 1,
                    hostIds = agents.hosts.map { it.id },
                    onFocusTab = desk.focusTab,
                    onRenameTab = desk.rename,
                    onNewTab = openNewTab,
                    onDuplicateTab = ::duplicateTab,
                    onCloseTab = ::requestCloseTab,
                    onDuplicateAgent = ::duplicateAgent,
                    onCloseAgent = ::requestCloseAgent,
                    seenDone = seenDone,
                    onMarkSeenDone = { seenDone = seenDone + it },
                    onToggleFavoriteAgent = desk.favorite,
                    origin = server.origin,
                    keys = keys,
                )
                else -> terminalTab()
            }
            }
          }
            if (!zen) {
                val agentsAttention = attentionCount(agents.agents, seenDone)
                // The bar works in positions; Home keeps tab ids, so map between them.
                val agentsAt = barPosition(bar, AGENTS_TAB)
                GlassTabs(
                    items = bar.map { it.icon to it.label },
                    selected = barPosition(bar, tab),
                    haze = haze,
                    modifier = Modifier.align(Alignment.BottomCenter),
                    badges = buildMap { if (agentsAttention > 0 && agentsAt >= 0) put(agentsAt, agentsAttention) },
                    hues = bar.map { it.hue },
                ) { position ->
                    browserOpen = false
                    changesOpen = false
                    cleanupOpen = false
                    pcControlOpen = false
                    devLoopSection = null
                    orchestratorOpen = false
                    hostsOpen = false
                    pcSettingsOpen = false
                    servicesOpen = false
                    codeViewOpen = false
                    tab = bar[position].id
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
            send = { quick -> scope.launch { guarded { inputs.withLock { api.type(quick.inputs(), secret.value) } } } },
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
    notesWorkspace?.let { workspace ->
        WorktreeNotesDialog(workspace, api, secret.value, ::say) { notesWorkspace = null }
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
                (if (paneId != null) CHAT_TAB else TERMINAL_TAB).takeIf { it in shownTabs }?.let { tab = it }
            },
            onDismiss = { dispatchOpen = false },
            onError = ::say,
        )
    }
    if (themeOpen) ThemeDialog { themeOpen = false }
    val sheetProfiles = overview?.profiles
    // Profiles can vanish while the sheet is asked for (claude-swap gone); the request then ends instead of waiting.
    LaunchedEffect(sheetProfiles == null) { if (sheetProfiles == null) profilesOpen = false }
    if (profilesOpen && sheetProfiles != null) ProfilesSheet(sheetProfiles, actions.switchProfile) { profilesOpen = false }
    if (devicesOpen) TailnetDevicesSheet { devicesOpen = false }
    val vietnamese = LocalConfiguration.current.locales[0].language == "vi"
    // Kept while this screen lives, in the language it was asked in; each open asks again for a newer one.
    var claudeCatalog by remember(api, vietnamese) { mutableStateOf<CommandCatalog?>(null) }
    commandsGroup?.let { groupId ->
        val target = commandTarget(agents)
        ClaudeCommandsSheet(
            groupId = groupId,
            catalog = claudeCatalog,
            target = target,
            profileNames = sheetProfiles?.list?.filterNot { it.disabled }?.map { it.name }.orEmpty(),
            load = {
                val fresh = api.claudeCommands(vietnamese, secret.value)
                if (fresh.version != claudeCatalog?.version || claudeCatalog == null) claudeCatalog = fresh
            },
            preview = { row, values ->
                val agent = checkNotNull(target)
                api.previewClaudeCommand(row.id, values, agent.paneId, agent.hostId, secret.value)
            },
            // Under the input lock, so nothing else types between the words and Enter; never queued or retried.
            send = { preview, confirmed ->
                inputs.withLock { api.sendClaudeCommand(preview.token, confirmed, secret.value) }
            },
            failed = { failure ->
                when {
                    signsOut(failure) -> { onSignedOut(SignOut.Expired); null }
                    failure is ApiError && failure.status == 404 -> needsUpdate
                    else -> messages.describe(failure)
                }
            },
            sent = { row, preview ->
                commandsGroup = null
                say(commandTyped.format(preview.text))
                if (row.opensInPane) showTerminal()
            },
            dismiss = { commandsGroup = null },
        )
    }
    // The chat opener lives here, not in the sheet: closing the sheet would
    // drop a permission answer still on its way.
    if (settingsOpen) SettingsDialog(openChat) { settingsOpen = false }

    confirm?.let { asked ->
        val (title, body, action) = when (asked) {
            Confirm.Stop -> Triple(R.string.stop_title, R.string.stop_body, R.string.stop)
            Confirm.Forget -> Triple(R.string.forget, R.string.forget_body, R.string.forget)
            is Confirm.Approve -> Triple(R.string.approve_title, null, R.string.approve)
            is Confirm.Switch -> Triple(R.string.switch_title, R.string.switch_body, R.string.switch_profile)
            is Confirm.CloseTab -> Triple(R.string.close_tab_confirm_title, null, R.string.close_tab)
            is Confirm.CloseAgent -> Triple(R.string.close_agent_confirm_title, null, R.string.close_agent)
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
                        is Confirm.CloseTab -> stringResource(R.string.close_tab_confirm_body, asked.tab.label.ifEmpty { "#${asked.tab.number}" })
                        is Confirm.CloseAgent -> stringResource(R.string.close_agent_confirm_body, asked.agent.label)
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
                                    is Confirm.Switch -> switchProfileTo(asked.profile)
                                    is Confirm.CloseTab -> {
                                        api.closeTab(asked.tab.id, secret.value, asked.tab.hostId)
                                        say(tabClosedText)
                                    }
                                    is Confirm.CloseAgent -> {
                                        api.closeAgent(asked.agent.paneId, secret.value, asked.agent.hostId)
                                        say(agentClosedText)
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
    data class CloseTab(val tab: Tab) : Confirm
    data class CloseAgent(val agent: Agent) : Confirm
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
