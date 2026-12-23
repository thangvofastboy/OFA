package io.github.thangvofastboy.ofa.remote

import android.annotation.SuppressLint
import android.app.NotificationManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.Build
import android.os.Process
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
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

    private fun active(): Boolean {
        val context = app ?: return false
        return supported && state.value.failure == null && nodeAllowed(enabled(context), loggedIn(context), AppExit.exited(context))
    }

    /**
     * Where a connection to `host` goes. A tailnet host (an address in Tailscale's ranges, a
     * `.ts.net` name) waits up to [WAIT_MS] while the node comes up; any other name goes through
     * the node only when it is a peer of the running node. Blocks: never on the main thread.
     */
    fun route(host: String): TailnetRoute {
        if (!active()) return TailnetRoute.Direct
        if (!onTailnet(host)) {
            // A LAN or Internet request never waits for the node; it only wakes it for later.
            if (!started) refresh()
            val peer = !ipLiteral(host) && state.value.phase == TailnetPhase.Running && resolve(host, fresh = false) != null
            return if (peer) TailnetRoute.Proxy else TailnetRoute.Direct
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
        return tailnetRoute(active(), state.value.phase, tailnetHost = true)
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

    /** [ensureStarted] off the caller's thread, for Settings. */
    fun refresh() = worker.execute { ensureStarted() }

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

    /** The node's events, on Go's threads; nothing here may throw back into Go. */
    private val events = object : NodeEvents {
        override fun state(name: String) {
            val phase = phaseOf(name)
            // Before the update wakes requests waiting in `route`: they must see the new run.
            if (phase == TailnetPhase.Running) newEpoch()
            state.update { it.copy(phase = phase, loginUrl = if (phase == TailnetPhase.Running) null else it.loginUrl) }
            if (phase == TailnetPhase.Running) worker.execute(::running)
        }

        override fun loginUrl(url: String) {
            state.update { it.copy(loginUrl = url) }
            worker.execute(::noticeRelogin)
        }

        override fun error(message: String) {
            state.update { it.copy(error = message) }
        }
    }

    private fun running() {
        val context = app ?: return
        askedLogin = false
        prefs(context).edit {
            putBoolean(LOGGED_IN, true)
            putBoolean(NOTICED, false)
        }
        val name = runCatching { GoNode.selfName() }.getOrDefault("")
        val ip = runCatching { GoNode.selfIp() }.getOrDefault("")
        state.update { it.copy(error = null, name = name.ifEmpty { null }, ip = ip.ifEmpty { null }) }
        context.getSystemService(NotificationManager::class.java)?.cancel(NOTICE_ID)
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
