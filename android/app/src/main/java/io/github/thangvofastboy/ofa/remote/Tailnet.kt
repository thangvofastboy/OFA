package io.github.thangvofastboy.ofa.remote

import android.annotation.SuppressLint
import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.Build
import android.os.PowerManager
import android.os.Process
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.getAndUpdate
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import io.github.thangvofastboy.ofa.gomobile.tailnet.Listener as GoListener
import io.github.thangvofastboy.ofa.gomobile.tailnet.Tailnet as GoTailnet

/** The integrated Tailscale is on and logged in, but its node cannot carry a request yet. Nothing was sent. */
class TailnetNotReady(message: String) : IOException(message)

enum class TailnetPhase { Stopped, Starting, NeedsLogin, Running }

/** Where a connection to a host goes. */
enum class TailnetRoute { Direct, Proxy, NotReady }

/**
 * What Settings shows. `failure` is why the integrated mode is off (the node did not load or
 * start); `error` is the node's own last complaint (a bad auth key, control unreachable).
 */
data class TailnetStatus(
    val phase: TailnetPhase = TailnetPhase.Stopped,
    val loginUrl: String? = null,
    val error: String? = null,
    val failure: String? = null,
    val name: String? = null,
    val ip: String? = null,
)

/** The node's loopback proxy, which changes on every start. */
data class TailnetProxy(val host: String, val port: Int, val user: String, val password: String, val realm: String) {
    val proxy get() = Proxy(Proxy.Type.HTTP, InetSocketAddress(host, port))
    val authorization get() = "Basic " + Base64.getEncoder().encodeToString("$user:$password".toByteArray())
}

/** `active`: the switch is on, a login once succeeded, and the node loads and starts on this phone. */
internal fun tailnetRoute(active: Boolean, phase: TailnetPhase, tailnetHost: Boolean): TailnetRoute = when {
    !active || !tailnetHost -> TailnetRoute.Direct
    phase == TailnetPhase.Running -> TailnetRoute.Proxy
    else -> TailnetRoute.NotReady
}

/** The node may start: the mode is on, a login once succeeded, and the user has not exited OFA ([AppExit]). */
internal fun nodeAllowed(enabled: Boolean, loggedIn: Boolean, exited: Boolean): Boolean = enabled && loggedIn && !exited

/** Whether a request should wait for the node: only while it is coming up; a login only the user can do fails at once. */
internal fun worthWaiting(status: TailnetStatus): Boolean =
    status.phase == TailnetPhase.Starting && status.failure == null

internal fun phaseOf(state: String): TailnetPhase = when (state) {
    "Running" -> TailnetPhase.Running
    "NeedsLogin", "NeedsMachineAuth" -> TailnetPhase.NeedsLogin
    "Stopped" -> TailnetPhase.Stopped
    else -> TailnetPhase.Starting
}

/** The phone's name in the tailnet: `ofa-` and the model, as a DNS label. */
internal fun nodeHostname(model: String): String {
    val slug = model.lowercase().replace(Regex("[^a-z0-9]+"), "-").trim('-')
    return "ofa-${slug.ifEmpty { "phone" }}".take(63).trimEnd('-')
}

/** `127.0.0.1:port` as the Go side gives it. */
internal fun parseProxyAddr(addr: String): Pair<String, Int>? {
    val host = addr.substringBeforeLast(':', "")
    val port = addr.substringAfterLast(':', "").toIntOrNull() ?: return null
    return if (host.isEmpty() || port !in 1..65535) null else host to port
}

/** An IP address written out, which needs no lookup. */
internal fun ipLiteral(host: String): Boolean = ':' in host || Regex("""\d{1,3}(\.\d{1,3}){3}""").matches(host)

/**
 * The node's answer to "which peer is this name", kept per name: every request to a LAN name asks
 * it, and each answer reads the node's whole status. A miss is kept for less time, so a peer the
 * node learns of later is found soon. [clear] drops them all, and a lookup still out then is not kept.
 */
internal class PeerLookups(private val hitTtlNs: Long, private val missTtlNs: Long) {
    private class Entry(val address: InetAddress?, val until: Long)

    @Volatile private var entries = ConcurrentHashMap<String, Entry>()

    /** The kept answer for `host`, or a new one from `lookup`; `fresh` always asks and keeps the answer. */
    fun get(host: String, now: Long, fresh: Boolean = false, lookup: () -> InetAddress?): InetAddress? {
        val map = entries
        if (!fresh) map[host]?.let { if (now < it.until) return it.address }
        return lookup().also { map[host] = Entry(it, now + if (it == null) missTtlNs else hitTtlNs) }
    }

    fun clear() {
        entries = ConcurrentHashMap()
    }
}

/** How long the node stays up after the last request ended, once [idleStops] holds. */
internal const val IDLE_STOP_NS = 45_000_000_000L

/**
 * How long a login that is open (the node asks for one, or gave a login URL) holds the idle stop
 * back. A login the user opened is kept longer by [Tailnet.keepAlive] from the Settings card; one
 * nobody opened (an expired key while OFA was hidden, whose URL a request asked for by itself)
 * then lets the node stop, rather than keep it up in Saver until the next open.
 */
internal const val LOGIN_HOLD_NS = 600_000_000_000L

/** Whether `status` has a login open: the node waits for one, or gave its URL. */
internal fun loginOpen(status: TailnetStatus): Boolean = status.phase == TailnetPhase.NeedsLogin || status.loginUrl != null

/**
 * Whether an idle node is stopped at all: with the app hidden, in Saver always and in Balanced only
 * while the screen is off and nothing checks the computers then (`screenOffPolls`, which would
 * start a cold node on every check). Performance keeps the node.
 */
internal fun idleStops(mode: RunMode, visible: Boolean, screenOn: Boolean, screenOffPolls: Boolean): Boolean = !visible && when (mode) {
    RunMode.Saver -> true
    RunMode.Balanced -> !screenOn && !screenOffPolls
    RunMode.Performance -> false
}

/** When the node last counted as busy: its last request, or in Balanced the screen going off if later. */
internal fun idleSince(mode: RunMode, lastUseNs: Long, screenOffSinceNs: Long): Long =
    if (mode == RunMode.Balanced) maxOf(lastUseNs, screenOffSinceNs) else lastUseNs

/**
 * Whether the idle timer stops the node now: only where [idleStops], no request in
 * flight, [IDLE_STOP_NS] after [idleSince], past any [Tailnet.keepAlive], and not within
 * [LOGIN_HOLD_NS] of a login opening (`loginSinceNs`): its page opens in the phone's browser,
 * which hides OFA, and a stop would drop the login URL the user is completing.
 */
internal fun idleStopDue(
    mode: RunMode,
    visible: Boolean,
    status: TailnetStatus,
    loginSinceNs: Long,
    inFlight: Int,
    lastUseNs: Long,
    keepAliveUntilNs: Long,
    nowNs: Long,
    screenOn: Boolean = true,
    screenOffPolls: Boolean = false,
    screenOffSinceNs: Long = 0,
): Boolean =
    idleStops(mode, visible, screenOn, screenOffPolls) && !(loginOpen(status) && nowNs - loginSinceNs < LOGIN_HOLD_NS) &&
        inFlight == 0 && nowNs - idleSince(mode, lastUseNs, screenOffSinceNs) >= IDLE_STOP_NS && nowNs > keepAliveUntilNs

/**
 * The route for a name remembered as a peer ([Tailnet.needsNode]) that took the tailnet path:
 * it is never refused, so a node that is not ready (a key that expired) leaves it on the phone's
 * network, as a LAN name went before it was remembered.
 */
internal fun knownPeerRoute(route: TailnetRoute): TailnetRoute = if (route == TailnetRoute.NotReady) TailnetRoute.Direct else route

/** At most this many names are remembered as tailnet peers ([rememberPeer]). */
internal const val MAX_PEER_NAMES = 32

/**
 * The names remembered as tailnet peers after `host` was looked up: a peer goes to the front, a
 * name the running node does not know is forgotten, and the oldest fall off past [MAX_PEER_NAMES].
 */
internal fun rememberPeer(names: List<String>, host: String, peer: Boolean): List<String> {
    val rest = names.filter { it != host }
    return if (peer) (listOf(host) + rest).take(MAX_PEER_NAMES) else rest
}

/** When the idle stop could next be due: the idle delay, the keep-alive and any login hold (`loginHeldUntilNs`, 0 for none) all over. */
internal fun idleCheckAt(lastUseNs: Long, keepAliveUntilNs: Long, loginHeldUntilNs: Long = 0): Long =
    maxOf(lastUseNs + IDLE_STOP_NS, keepAliveUntilNs + 1, loginHeldUntilNs)

/** Whether a LAN or Internet request starts the node for later; not where [idleStops] would stop it again. */
internal fun lanWakes(mode: RunMode, visible: Boolean, screenOn: Boolean = true, screenOffPolls: Boolean = false): Boolean =
    !idleStops(mode, visible, screenOn, screenOffPolls)

/**
 * Whether a name remembered as a tailnet peer waits for the node: only where a LAN request no longer
 * wakes it, or in Balanced while an idle stop has left it cold.
 */
internal fun waitsAsKnownPeer(mode: RunMode, tailnetHost: Boolean, lanWakes: Boolean, idleStopped: Boolean, remembered: () -> Boolean): Boolean =
    !tailnetHost && (!lanWakes || (idleStopped && mode == RunMode.Balanced)) && remembered()

/**
 * Waits up to `timeoutMs` for the node to run. Gives up at once when it no longer comes up by
 * itself (a login only the user can do, a failure, stopped).
 */
internal suspend fun awaitPhase(states: Flow<TailnetStatus>, timeoutMs: Long): Boolean {
    val settled = withTimeoutOrNull(timeoutMs) { states.first { it.phase == TailnetPhase.Running || !worthWaiting(it) } }
    return settled?.phase == TailnetPhase.Running
}

/**
 * The node's requests in flight and when the last one ended (monotonic, from `now`), with the
 * keep-alive. The count goes up and down only in [use], with the lower in `finally`, so a failed
 * or cancelled request cannot leave it raised.
 */
internal class NodeUse(private val now: () -> Long) {
    private val count = AtomicInteger()
    @Volatile var lastUseNs: Long = now()
        private set
    private val keepAliveUntil = AtomicLong()
    val keepAliveUntilNs: Long get() = keepAliveUntil.get()

    val inFlight: Int get() = count.get()

    inline fun <T> use(block: () -> T): T {
        enter()
        try {
            return block()
        } finally {
            leave()
        }
    }

    // Synchronized with runIfIdle: a request either comes before the idle check sees the count,
    // or waits for its action (the stop) and then starts the node again itself. Only requests
    // on IO threads enter, so that wait never lands on the main thread.
    @Synchronized
    fun enter() {
        count.incrementAndGet()
        lastUseNs = now()
    }

    fun leave() {
        lastUseNs = now()
        count.decrementAndGet()
    }

    /** Runs `action` only if `due` holds, with no request able to start meanwhile. */
    @Synchronized
    fun runIfIdle(due: (NodeUse) -> Boolean, action: () -> Unit): Boolean {
        if (!due(this)) return false
        action()
        return true
    }

    /** A request that only asked the way, outside [use]: it still counts as a use. */
    fun touch() {
        lastUseNs = now()
    }

    /** Keeps the node for `ms` from now at least; an earlier end never shortens a later one. */
    // Lock-free, so it never waits on a stop in progress; one that lands during the idle check
    // may come too late for that stop, and the node then starts again on the next request.
    fun keepAlive(ms: Long) {
        val until = now() + ms * 1_000_000
        keepAliveUntil.getAndUpdate { maxOf(it, until) }
    }
}

/** The Go node is ARM64 only; other phones keep the system network and the rest of the app. */
private fun abiSupported(): Boolean = Process.is64Bit() && "arm64-v8a" in Build.SUPPORTED_64_BIT_ABIS

/**
 * OFA Remote's own Tailscale node (`android/tailnet`, a gomobile AAR), so the phone reaches the
 * computer without the Tailscale app or a VPN. The node starts on the first request that needs
 * it ([route], which every request passes through) or from Settings, never at app start.
 * A node that does not load or start turns the mode off (Direct) and Settings says why: the rest
 * of the app never depends on it.
 */
// Holds only the application context (see `attach`), which lives as long as the process.
@SuppressLint("StaticFieldLeak")
object Tailnet {
    private const val PREFS = "tailnet"
    private const val ENABLED = "enabled"
    private const val LOGGED_IN = "logged_in"
    private const val NOTICED = "relogin_noticed"
    private const val PEER_NAMES = "peer_names"
    private const val WAIT_MS = 4_000L
    private const val NOTICE_ID = 0x7a11
    private const val PEER_HIT_TTL_NS = 60_000_000_000L
    private const val PEER_MISS_TTL_NS = 10_000_000_000L

    @Volatile private var app: Context? = null
    @Volatile private var started = false
    @Volatile private var proxy: TailnetProxy? = null
    /** A login URL was asked for since the node last ran; asked once, not on every request. */
    @Volatile private var askedLogin = false
    private var network: ConnectivityManager.NetworkCallback? = null
    private val worker = Executors.newSingleThreadExecutor()
    private val peers = PeerLookups(PEER_HIT_TTL_NS, PEER_MISS_TTL_NS)
    internal val nodeUse = NodeUse(System::nanoTime)
    // Runs the one pending idle check; it never wakes the phone, only a process already awake, so
    // in deep Doze the stop comes late on purpose (no AlarmManager).
    private val idleTimer = ScheduledThreadPoolExecutor(1) { Thread(it, "tailnet-idle").apply { isDaemon = true } }
        .apply { removeOnCancelPolicy = true }
    private var idleCheck: ScheduledFuture<*>? = null
    // When the open login began (monotonic); meaningful only while [loginOpen].
    @Volatile private var loginSinceNs = 0L
    @Volatile private var screenOffSinceNs = 0L
    /** A Balanced idle stop left the node cold and it has not run since ([waitsAsKnownPeer]). */
    @Volatile private var idleStopped = false
    private var screen: BroadcastReceiver? = null

    private val epochs = AtomicLong()

    /** Moves on when the node stops, logs out or comes up again, so addresses found through an earlier run are dropped. */
    val epoch: Long get() = epochs.get()

    private val state = MutableStateFlow(TailnetStatus())
    val status: StateFlow<TailnetStatus> = state

    /** Called by [OfaApp] before any other entry point runs. Loads nothing. */
    fun attach(context: Context) {
        app = context.applicationContext
    }

    val supported: Boolean by lazy { runCatching { abiSupported() }.getOrDefault(false) }

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun enabled(context: Context) = prefs(context).getBoolean(ENABLED, true)

    fun loggedIn(context: Context) = prefs(context).getBoolean(LOGGED_IN, false)

    /** A login was needed again and noticed, and the node has not run since: kept across processes. */
    fun reloginNoticed(context: Context) = prefs(context).getBoolean(NOTICED, false)

    /** Whether the built-in node may carry requests: supported, switched on, logged in, not failed or exited. */
    internal fun active(): Boolean {
        val context = app ?: return false
        return supported && state.value.failure == null && nodeAllowed(enabled(context), loggedIn(context), AppExit.exited(context))
    }

    /**
     * Whether a request to `host` needs the node: a tailnet host, or a name (a MagicDNS short name
     * such as `mypc`) the node once named as a peer. A background job asks this, not [onTailnet]
     * alone, before it waits for a cold node.
     */
    fun needsNode(host: String): Boolean = onTailnet(host) || (!ipLiteral(host) && host in peerNames())

    /**
     * Whether a request to `host` would wait for the node, as [route] decides: the mode is on and
     * the host is a tailnet host, or a remembered peer name where a LAN request no longer wakes
     * the node or an idle stop left it not yet running.
     */
    fun needsColdStart(host: String): Boolean =
        active() && (onTailnet(host) || knownPeerWaits(host))

    /**
     * Where a connection to `host` goes. A tailnet host (an address in Tailscale's ranges, a
     * `.ts.net` name) or a name remembered as a peer waits up to [WAIT_MS] while the node comes
     * up; any other name goes through the node only when it is a peer of the running node.
     * Blocks: never on the main thread.
     */
    fun route(host: String): TailnetRoute {
        if (!active()) return TailnetRoute.Direct
        nodeUse.touch()
        // A remembered name waits for a cold node only in [waitsAsKnownPeer]'s cases; everywhere
        // else it goes exactly as any LAN name.
        val known = knownPeerWaits(host)
        if (!onTailnet(host) && !known) {
            // A LAN or Internet request never waits for the node; it only wakes it for later,
            // except where [idleStops], so a LAN-only fleet never starts it there.
            if (!started && wakesOnLan()) refresh()
            return if (runningPeer(host)) TailnetRoute.Proxy else TailnetRoute.Direct
        }
        ensureStarted()
        // A key that expired while the node ran leaves it waiting for a login nobody asked for.
        val before = state.value
        if (before.phase == TailnetPhase.NeedsLogin && before.loginUrl == null && !askedLogin) {
            askedLogin = true
            worker.execute { askLogin() }
        }
        if (worthWaiting(state.value)) {
            runBlocking { withTimeoutOrNull(WAIT_MS) { state.first { !worthWaiting(it) } } }
        }
        val route = tailnetRoute(active(), state.value.phase, tailnetHost = true)
        if (!known) return route
        // A remembered name the running node no longer knows goes on the phone's network again.
        if (route == TailnetRoute.Proxy && !runningPeer(host)) return TailnetRoute.Direct
        return knownPeerRoute(route)
    }

    /** Whether the running node names `host` as a peer; the answer is remembered for [needsNode]. */
    private fun runningPeer(host: String): Boolean {
        if (ipLiteral(host) || state.value.phase != TailnetPhase.Running) return false
        val peer = resolve(host, fresh = false) != null
        val context = app ?: return peer
        val names = peerNames()
        val next = rememberPeer(names, host, peer)
        if (next != names) prefs(context).edit { putString(PEER_NAMES, next.joinToString("\n")) }
        return peer
    }

    private fun peerNames(): List<String> {
        val context = app ?: return emptyList()
        val text = try { prefs(context).getString(PEER_NAMES, null) } catch (_: ClassCastException) { null }
        return text?.split('\n')?.filter { it.isNotEmpty() }?.take(MAX_PEER_NAMES).orEmpty()
    }

    /** The node's proxy for a connection to `host`, or null for the phone's network. Blocks as [route] does. */
    fun proxyFor(host: String): TailnetProxy? = when (route(host)) {
        TailnetRoute.Direct -> null
        TailnetRoute.Proxy -> proxy() ?: throw notReady()
        TailnetRoute.NotReady -> throw notReady()
    }

    /** The failure for a request that found the node not ready, in the user's language. */
    fun notReady(): TailnetNotReady {
        val context = app
        val relogin = state.value.loginUrl != null
        val text = when {
            context == null -> "Tailscale"
            relogin -> context.getString(R.string.tailnet_not_ready_login)
            else -> context.getString(R.string.tailnet_not_ready)
        }
        return TailnetNotReady(text)
    }

    /** The tailnet address of `host`: a literal as it is, a name from the node's peer list. */
    fun resolve(host: String): InetAddress? = resolve(host, fresh = true)

    // Fresh for the address a request connects to, so a failed address is looked up again; kept for routing.
    private fun resolve(host: String, fresh: Boolean): InetAddress? {
        if (ipLiteral(host)) return runCatching { InetAddress.getByName(host) }.getOrNull()
        if (!started) return null
        return peers.get(host, System.nanoTime(), fresh) {
            val ip = runCatching { GoNode.resolve(host) }.getOrDefault("")
            if (ip.isEmpty()) null else runCatching { InetAddress.getByName(ip) }.getOrNull()
        }
    }

    /** The proxy of the running node, or null. */
    fun proxy(): TailnetProxy? = proxy.takeIf { started }

    /** The tailnet's devices, this phone first. Blocks up to a few seconds: never on the UI thread. */
    fun devices(): List<TailnetDevice> {
        if (!started) throw notReady()
        return parseDevices(GoNode.peers())
    }

    /** Requests of the node now in flight, for tests and the idle stop. */
    internal val inFlight: Int get() = nodeUse.inFlight

    /**
     * Runs one request that may go through the node. The node is not stopped for being idle
     * while one runs, and its end restarts the idle delay, also when it failed.
     */
    internal inline fun <T> use(block: () -> T): T {
        try {
            return nodeUse.use(block)
        } finally {
            scheduleIdleStop()
        }
    }

    /**
     * Keeps the node up until the returned release runs, for a page whose proxy override names
     * this run's port and password: an idle stop would leave it pointing at a dead proxy. Take it
     * off the main thread (it may wait for a stop in progress); the release may run anywhere,
     * and only its first call counts.
     */
    fun hold(): () -> Unit {
        nodeUse.enter()
        val released = AtomicBoolean()
        return {
            if (released.compareAndSet(false, true)) {
                nodeUse.leave()
                scheduleIdleStop()
            }
        }
    }

    /** Keeps the node up for `ms` from now, past the idle delay (a notice the user may answer soon). */
    fun keepAlive(ms: Long) {
        nodeUse.keepAlive(ms)
        scheduleIdleStop()
    }

    /**
     * Waits up to `timeoutMs` for the node to run, starting it first; only a background job that
     * found it stopped waits this long. Blocks while the node starts: never on the main thread.
     */
    suspend fun awaitRunning(timeoutMs: Long): Boolean {
        if (!active()) return false
        // Counted as a request, so the idle check cannot stop the node between its start and the wait.
        return use {
            ensureStarted()
            awaitPhase(state, timeoutMs)
        }
    }

    /**
     * Sets the one idle check for when the node could next be idle. Called when a request ends,
     * on a keep-alive, when the node starts, and by whoever hides the app.
     */
    fun scheduleIdleStop() {
        // No timer where the node is never stopped for idleness ([idleStops]).
        val mode = runMode()
        if (!started || !idleStops(mode, visible(), screenOn(), screenOffPolls())) return
        val loginHeld = if (loginOpen(state.value)) loginSinceNs + LOGIN_HOLD_NS else 0
        val delayNs = (idleCheckAt(idleSince(mode, nodeUse.lastUseNs, screenOffSinceNs), nodeUse.keepAliveUntilNs, loginHeld) - System.nanoTime()).coerceAtLeast(0)
        synchronized(idleTimer) {
            idleCheck?.cancel(false)
            idleCheck = runCatching { idleTimer.schedule({ worker.execute(::stopIfIdle) }, delayNs, TimeUnit.NANOSECONDS) }.getOrNull()
        }
    }

    private fun stopIfIdle() {
        if (!started) return
        // Read under the lock with the count, so a request or a login starting meanwhile is seen.
        val stopped = nodeUse.runIfIdle({
            idleStopDue(
                runMode(), visible(), state.value, loginSinceNs, it.inFlight, it.lastUseNs, it.keepAliveUntilNs, System.nanoTime(),
                screenOn(), screenOffPolls(), screenOffSinceNs,
            )
        }, {
            idleStopped = runMode() == RunMode.Balanced
            stop()
        })
        if (stopped) return
        // Not due yet (the delay, a keep-alive, a login hold): looked at again when it could be.
        // A request in flight schedules its own check as it ends; another mode or the app open
        // needs no timer, and hiding the app schedules one again.
        if (nodeUse.inFlight == 0) scheduleIdleStop()
    }

    private fun runMode(): RunMode = app?.let { Prefs.runMode(it) } ?: RunMode.Balanced

    // Read off the main thread too: only adding observers must happen there.
    private fun visible(): Boolean =
        runCatching { ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) }.getOrDefault(true)

    private fun screenOn(): Boolean =
        runCatching { app?.getSystemService(PowerManager::class.java)?.isInteractive }.getOrNull() ?: true

    // May run on the main thread: only the first read of the settings file there loads it, then it is cached.
    private fun screenOffPolls(): Boolean = app?.let { Prefs.screenOffPolls(it) } ?: true

    // The screen and the settings are read only where they decide: Balanced with the app hidden.
    private fun wakesOnLan(): Boolean {
        if (visible()) return true
        val mode = runMode()
        val balanced = mode == RunMode.Balanced
        return lanWakes(mode, false, !balanced || screenOn(), balanced && screenOffPolls())
    }

    private fun knownPeerWaits(host: String): Boolean =
        waitsAsKnownPeer(runMode(), onTailnet(host), wakesOnLan(), idleStopped) { needsNode(host) }

    /** [ensureStarted] off the caller's thread, for Settings. */
    fun refresh() = worker.execute { ensureStarted() }

    /** Warms the node up on the app's return after a Balanced idle stop, before the first request. */
    fun warmAfterIdleStop() {
        if (idleStopped) refresh()
    }

    /** Starts the node if the mode is on, it was logged in once, and it is not running. */
    fun ensureStarted() {
        val context = app ?: return
        if (started || !supported || !nodeAllowed(enabled(context), loggedIn(context), AppExit.exited(context))) return
        start(null)
    }

    /**
     * Logs in from Settings: a new auth key needs a fresh node (a running one ignores it), a link
     * login reuses the node, which asks for a login URL itself.
     */
    fun login(authKey: String?) = worker.execute {
        val key = authKey?.trim().orEmpty()
        if (key.isEmpty() && started) {
            askLogin()
            return@execute
        }
        if (key.isNotEmpty() || state.value.failure != null) stop()
        state.update { it.copy(failure = null, error = null) }
        start(key)
    }

    private fun askLogin() {
        runCatching { GoNode.login() }.onFailure { failure ->
            // Asked again by the next request, not never: the phone may just have been offline.
            askedLogin = false
            state.update { it.copy(error = failure.message) }
        }
    }

    fun setEnabled(context: Context, on: Boolean) {
        prefs(context).edit { putBoolean(ENABLED, on) }
        state.update { it.copy(failure = null) }
        if (!on) worker.execute { stop() }
    }

    /** Stops the node for [AppExit]; [nodeAllowed] keeps it stopped until OFA is opened again. */
    fun shutdown() = worker.execute {
        stop()
        // Exit cancels the re-login notice too, so a login still needed is noticed again after the next open.
        app?.let { prefs(it).edit { putBoolean(NOTICED, false) } }
    }

    fun logout() = worker.execute {
        val context = app ?: return@execute
        // First, so a request meanwhile goes Direct instead of starting a node in the emptied directory.
        prefs(context).edit {
            putBoolean(LOGGED_IN, false)
            putBoolean(NOTICED, false)
            // Another account's tailnet has other names.
            remove(PEER_NAMES)
        }
        synchronized(this) {
            runCatching { if (supported) GoNode.logout(stateDir(context).path) }
            stopped()
            state.value = TailnetStatus()
        }
    }

    private fun stateDir(context: Context) = File(context.filesDir, "tailscale")

    @Synchronized
    private fun start(authKey: String?) {
        val context = app ?: return
        if (started || !supported) return
        // A request that passed ensureStarted before a logout or a switch-off must not start a node now.
        if (authKey == null && !nodeAllowed(enabled(context), loggedIn(context), AppExit.exited(context))) return
        state.update { it.copy(phase = TailnetPhase.Starting) }
        try {
            GoNode.start(stateDir(context).path, nodeHostname(Build.MODEL), authKey.orEmpty(), events)
            proxy = GoNode.proxy()
            newEpoch()
            started = true
            watchNetwork(context)
            watchScreen(context)
            scheduleIdleStop()
        } catch (failure: Throwable) {
            // Not only Go's errors: a library that will not load throws an Error, and the mode must
            // turn off rather than take the app down.
            state.update { it.copy(phase = TailnetPhase.Stopped, failure = failure.message ?: failure.javaClass.simpleName) }
        }
    }

    @Synchronized
    private fun stop() {
        if (!started) return
        runCatching { GoNode.stop() }
        stopped()
        state.update { it.copy(phase = TailnetPhase.Stopped, loginUrl = null, name = null, ip = null) }
    }

    private fun stopped() {
        started = false
        newEpoch()
        askedLogin = false
        proxy = null
        val context = app ?: return
        network?.let { callback -> runCatching { context.getSystemService(ConnectivityManager::class.java)?.unregisterNetworkCallback(callback) } }
        network = null
        screen?.let { receiver -> runCatching { context.unregisterReceiver(receiver) } }
        screen = null
    }

    /** Balanced looks at the idle stop when the screen goes off; an app already hidden has no other trigger. */
    private fun watchScreen(context: Context) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                screenOffSinceNs = System.nanoTime()
                scheduleIdleStop()
            }
        }
        val filter = IntentFilter(Intent.ACTION_SCREEN_OFF)
        if (runCatching { ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED) }.isSuccess) screen = receiver
    }

    /** Android tells the app about a new network at once; the node would only notice in ten minutes. */
    private fun watchNetwork(context: Context) {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = changed()
            override fun onLost(network: Network) = changed()
            override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) = changed()
        }
        if (runCatching { manager.registerDefaultNetworkCallback(callback) }.isSuccess) network = callback
    }

    /** A relogin or another account: peers and their addresses from before are not this tailnet's. */
    private fun newEpoch() {
        peers.clear()
        epochs.incrementAndGet()
    }

    private fun changed() {
        if (started) runCatching { GoNode.networkChanged() }
    }

    /** Updates the status, noting when a login opens for [LOGIN_HOLD_NS]. */
    private fun changeStatus(change: (TailnetStatus) -> TailnetStatus) {
        val before = state.getAndUpdate(change)
        if (!loginOpen(before) && loginOpen(state.value)) loginSinceNs = System.nanoTime()
    }

    /** The node's events, on Go's threads; nothing here may throw back into Go. */
    private val events = object : NodeEvents {
        override fun state(name: String) {
            val phase = phaseOf(name)
            // Before the update wakes requests waiting in `route`: they must see the new run.
            if (phase == TailnetPhase.Running) newEpoch()
            changeStatus { it.copy(phase = phase, loginUrl = if (phase == TailnetPhase.Running) null else it.loginUrl) }
            if (phase == TailnetPhase.Running) worker.execute(::running)
        }

        override fun loginUrl(url: String) {
            changeStatus { it.copy(loginUrl = url) }
            worker.execute(::noticeRelogin)
        }

        override fun error(message: String) {
            state.update { it.copy(error = message) }
        }
    }

    private fun running() {
        val context = app ?: return
        askedLogin = false
        idleStopped = false
        prefs(context).edit {
            putBoolean(LOGGED_IN, true)
            putBoolean(NOTICED, false)
        }
        val name = runCatching { GoNode.selfName() }.getOrDefault("")
        val ip = runCatching { GoNode.selfIp() }.getOrDefault("")
        state.update { it.copy(error = null, name = name.ifEmpty { null }, ip = ip.ifEmpty { null }) }
        context.getSystemService(NotificationManager::class.java)?.cancel(NOTICE_ID)
        // A login held the idle check back; it may look again now.
        scheduleIdleStop()
    }

    /** Once per expiry: a node that had logged in now asks for a login, and requests fail until then. */
    private fun noticeRelogin() {
        val context = app ?: return
        val prefs = prefs(context)
        if (!prefs.getBoolean(LOGGED_IN, false) || prefs.getBoolean(NOTICED, false) || AppExit.exited(context)) return
        Notifier.ensureChannels(context)
        val notice = Notifier.alertBuilder(context, context.getString(R.string.tailnet_relogin_title), null, NotificationContract.CHANNEL_EVENTS)
            .setContentText(context.getString(R.string.tailnet_relogin_text))
            .build()
        val manager = context.getSystemService(NotificationManager::class.java)
        runCatching { manager?.notify(NOTICE_ID, notice) }
        // Off the main thread: Exit may have cancelled everything since the check above; then it is noticed again later.
        if (AppExit.exited(context)) runCatching { manager?.cancel(NOTICE_ID) } else prefs.edit { putBoolean(NOTICED, true) }
    }
}

/** The node's events, kept free of gomobile types so only [GoNode] names them. */
private interface NodeEvents {
    fun state(name: String)
    fun loginUrl(url: String)
    fun error(message: String)
}

/**
 * The gomobile binding. Its classes load `libgojni.so` in their static initializer, so nothing
 * touches this object before [Tailnet.supported] passed, and every call is guarded by the caller.
 */
private object GoNode {
    fun start(dir: String, hostname: String, authKey: String, events: NodeEvents) {
        GoTailnet.start(
            dir,
            hostname,
            authKey,
            object : GoListener {
                override fun onState(state: String) {
                    runCatching { events.state(state) }
                }

                override fun onLoginURL(url: String) {
                    runCatching { events.loginUrl(url) }
                }

                override fun onError(message: String) {
                    runCatching { events.error(message) }
                }
            },
        )
    }

    fun proxy(): TailnetProxy {
        val (host, port) = parseProxyAddr(GoTailnet.proxyAddr()) ?: throw IOException("the node gave no proxy address")
        return TailnetProxy(host, port, GoTailnet.proxyUser(), GoTailnet.proxyPass(), GoTailnet.proxyRealm())
    }

    fun stop() = GoTailnet.stop()

    fun logout(dir: String) = GoTailnet.logout(dir)

    fun login() = GoTailnet.login()

    fun resolve(name: String): String = GoTailnet.resolve(name)

    fun selfName(): String = GoTailnet.selfName()

    fun peers(): String = GoTailnet.peers()

    fun selfIp(): String = GoTailnet.selfIP()

    fun networkChanged() = GoTailnet.networkChanged()
}
