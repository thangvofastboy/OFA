package io.github.thangvofastboy.ofa.remote

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import io.github.thangvofastboy.ofa.remote.widget.EXTRA_ORIGIN
import io.github.thangvofastboy.ofa.remote.widget.EXTRA_PANE_ID
import io.github.thangvofastboy.ofa.remote.widget.EXTRA_TAB
import io.github.thangvofastboy.ofa.remote.widget.FleetWidget
import io.github.thangvofastboy.ofa.remote.widget.deepLink
import io.github.thangvofastboy.ofa.remote.widget.noticeLink
import java.io.IOException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.CoroutineStart
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.Lifecycle
import kotlinx.coroutines.withContext
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.produceState
import java.net.InetAddress

internal enum class AppShortcut(val action: String) {
    Chat("io.github.thangvofastboy.ofa.remote.SHORTCUT_CHAT"),
    Cleanup("io.github.thangvofastboy.ofa.remote.SHORTCUT_CLEANUP"),
    DevTools("io.github.thangvofastboy.ofa.remote.SHORTCUT_DEVTOOLS"),
    ;

    companion object {
        fun fromAction(action: String?): AppShortcut? = entries.firstOrNull { it.action == action }
    }
}

/**
 * A widget row's or app shortcut's request to open a computer, unchecked: any app can send these extras.
 * A class, not a data class, so each arrival is a new value even when the extras repeat.
 */
private class LinkRequest(
    val origin: String?,
    val tab: String?,
    val paneId: String? = null,
    val shortcut: AppShortcut? = null,
)

class MainActivity : FragmentActivity() {
    // Held here, not in the composition, so a link that arrives while the app is locked waits for the unlock.
    private var link by mutableStateOf<LinkRequest?>(null)
    private val notifyPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(Language.wrap(newBase))

    // The manifest keeps uiMode changes in-process, so Follow system repaints here.
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        Palette.followSystem(newConfig)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        AppExit.resume(this)
        setIntent(intent)
        link = linkOf(intent)
    }

    // The widget shows the paired list and its counts; redraw it for whatever changed while the app was open.
    override fun onStop() {
        super.onStop()
        FleetWidget.refresh(applicationContext)
    }

    private fun linkOf(intent: Intent): LinkRequest? =
        // A hostile extra can fail to unparcel; it counts as no link.
        runCatching {
            val shortcut = AppShortcut.fromAction(intent.action)
            val origin = intent.getStringExtra(EXTRA_ORIGIN)
            val tab = intent.getStringExtra(EXTRA_TAB)
            val paneId = intent.getStringExtra(EXTRA_PANE_ID)
            when {
                shortcut != null -> LinkRequest(origin, tab, paneId, shortcut)
                origin != null -> LinkRequest(origin, tab, paneId)
                else -> null
            }
        }.getOrNull()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Opening OFA undoes Exit.
        AppExit.resume(this)
        needsApprovalNote = getString(R.string.relay_needs_approval)
        Palette.load(applicationContext)
        Palette.followSystem(resources.configuration)
        enableEdgeToEdge(statusBarStyle = followingBars(), navigationBarStyle = followingBars())
        UiPrefs.load(applicationContext)
        Prefs.load(applicationContext)
        Notifier.ensureChannels(applicationContext)
        val store = Store(applicationContext)
        // A restore after the process died gets the same intent back; its link was already used.
        if (savedInstanceState == null) link = linkOf(intent)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            Prefs.alerts &&
            !Prefs.askedNotify(this) &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            Prefs.markAskedNotify(this)
            notifyPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        setContent {
            OfaTheme {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    Locked { App(store, link) { link = null } }
                }
            }
        }
    }
}

private sealed interface Route {
    data class Hub(val tab: HubTab = HubTab.System) : Route
    /** `alias` carries the user's name for a computer across pairing it again. */
    data class Pair(val origin: String?, val alias: String? = null) : Route
    /** `launch` tells one widget arrival from another, so a link to the tab already open still switches to it. */
    data class Home(
        val server: Server,
        val startTab: Int = 0,
        val focusPane: String? = null,
        val launch: Int = 0,
        val openCleanup: Boolean = false,
        val openDevLoop: DevLoopSection? = null,
    ) : Route
}

/** Keystore may stall, so the pairings are read off the main thread before the first screen. */
@Composable
private fun App(store: Store, link: LinkRequest?, linkUsed: () -> Unit) {
    val loaded by produceState<List<Server>?>(null) { value = withContext(Dispatchers.IO) { store.load() } }
    loaded?.let { Screens(store, it, link, linkUsed) }
}

@Composable
private fun Screens(store: Store, loaded: List<Server>, link: LinkRequest?, linkUsed: () -> Unit) {
    var servers by remember { mutableStateOf(loaded) }
    val appContext = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    // Off the main thread, one at a time and in the order asked, so a later change never lands first.
    // Started at once and not cancellable: leaving the screen right after a tap still saves it.
    val changes = remember { Mutex() }
    fun change(edit: (Store) -> List<Server>, then: (List<Server>) -> Unit = {}) {
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            val next = withContext(NonCancellable) { changes.withLock { withContext(Dispatchers.IO) { edit(store) } } }
            servers = next
            then(next)
        }
    }
    // A computer forgotten takes its waiting prompts with it: its pane ids may name other agents later.
    // The prompts go first, so no pairing removal ever leaves them behind. They are cleared here on
    // the main thread, where every screen reads and writes its queue, so no screen writes back a list
    // read before the clear.
    fun forgetting(origin: String) {
        Outboxes.forget(appContext, origin)
        ApiPool.forget(origin)
        change({ store -> store.remove(origin) })
    }
    LaunchedEffect(servers.size) {
        BubbleService.sync(appContext, hasComputers = servers.isNotEmpty())
    }
    // The link this composition starts with sets the first route; later ones come through the effect below.
    val firstLink = remember { link }
    val lastOrigin = remember { store.lastOrigin() }
    fun routeFromLink(request: LinkRequest, list: List<Server>, launchCount: Int): Route? {
        noticeLink(list, request.origin, request.tab, request.paneId, Prefs.noticeOpens.tab.id)?.let {
            return Route.Home(it.server, startTab = it.tab, focusPane = it.paneId, launch = launchCount)
        }
        deepLink(list, request.origin, request.tab)?.let {
            return Route.Home(it.server, startTab = it.tab, launch = launchCount)
        }
        val sc = request.shortcut ?: return null
        val target = list.firstOrNull { it.origin == lastOrigin } ?: list.firstOrNull() ?: return null
        return when (sc) {
            AppShortcut.Chat -> Route.Home(target, startTab = CHAT_TAB, launch = launchCount)
            AppShortcut.Cleanup -> Route.Home(target, openCleanup = true, launch = launchCount)
            AppShortcut.DevTools -> Route.Home(target, openDevLoop = DevLoopSection.CostAndAwake, launch = launchCount)
        }
    }
    var route by remember {
        mutableStateOf<Route>(
            firstLink?.let { routeFromLink(it, servers, 0) }
                ?: if (UiPrefs.startDestination == StartDestination.LastComputer && servers.isNotEmpty()) {
                    val chosen = servers.firstOrNull { it.origin == lastOrigin } ?: servers.first()
                    Route.Home(chosen, startTab = Prefs.defaultComputerTab.tabIndex)
                } else {
                    Route.Hub(HubTab.System)
                },
        )
    }
    var launches by remember { mutableIntStateOf(0) }
    LaunchedEffect(link) {
        val request = link ?: return@LaunchedEffect
        // Checked against the pairings as they are now, not as this screen last saw them.
        if (request !== firstLink) {
            routeFromLink(request, withContext(Dispatchers.IO) { store.load() }, ++launches)?.let { route = it }
        }
        linkUsed()
    }
    BackHandler(route !is Route.Hub) { route = Route.Hub() }
    LaunchedEffect(route) { (route as? Route.Home)?.let { store.opened(it.server) } }
    // A token Keystore could not open is read again on return to the app; the open computer then
    // gets the fresh pairing, so Home makes a new Api with the opened token.
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        if (servers.none { it.token == UNAVAILABLE_TOKEN }) return@LifecycleEventEffect
        scope.launch {
            val fresh = changes.withLock { withContext(Dispatchers.IO) { store.load() } }
            servers = fresh
            val home = route as? Route.Home ?: return@launch
            fresh.firstOrNull { it.origin == home.server.origin }?.takeIf { it != home.server }?.let { route = home.copy(server = it) }
        }
    }
        when (val current = route) {
        is Route.Hub -> HubScreen(
            servers = servers,
            initialTab = current.tab,
            onOpenComputer = { route = Route.Home(it, startTab = Prefs.defaultComputerTab.tabIndex) },
            onOpenAgent = { server, pane -> route = Route.Home(server, startTab = TERMINAL_TAB, focusPane = pane) },
            onOpenChat = { server, pane -> route = Route.Home(server, startTab = CHAT_TAB, focusPane = pane) },
            onOpenCleanup = { route = Route.Home(it, openCleanup = true, launch = ++launches) },
            onAddComputer = { route = Route.Pair(null) },
            onRemoveComputer = { forgetting(it.origin) },
            onRenameComputer = { server, alias -> change({ it.rename(server.origin, alias) }) },
            onWakeFound = { server, wake -> change({ it.waking(server.origin, wake) }) },
        )
        is Route.Pair -> PairScreen(current.origin, cancel = { route = Route.Hub() }) {
            // Only the computer being paired again keeps its name; a scanned code may be another one.
            val server = if (it.origin == current.origin) it.copy(alias = current.alias) else it
            change({ store -> store.put(server) }) { saved -> route = Route.Home(saved.firstOrNull { s -> s.origin == server.origin } ?: server) }
        }
        // A link to the computer already open switches its tab in place (`launch`); another computer is a new screen.
        is Route.Home -> key(current.server.origin) {
            HomeScreen(
                server = current.server,
                startTab = current.startTab,
                focusPane = current.focusPane,
                launch = current.launch,
                startCleanup = current.openCleanup,
                startDevLoop = current.openDevLoop,
                back = { route = Route.Hub() },
                hub = { route = Route.Hub(it) },
                computers = servers,
                switchTo = { server, tab -> route = Route.Home(server, startTab = tab) },
                wakeFound = { wake -> change({ it.waking(current.server.origin, wake) }) },
                // OFA no longer knows the token: revoked on the computer, or forgotten here.
                signedOut = { reason ->
                    if (reason == SignOut.Forgotten) forgetting(current.server.origin) else change({ it.remove(current.server.origin) })
                    route = if (reason == SignOut.Expired) Route.Pair(current.server.origin, current.server.alias) else Route.Hub()
                },
            )
        }
    }
}

/** User-facing text for failures, resolved once per composition. */
class Messages(
    val badAddress: String,
    val badCode: String,
    val badQr: String,
    private val notPermitted: String,
    private val unreachable: String,
    private val waitingForLogin: String = unreachable,
) {
    fun describe(failure: Throwable): String = when (failure) {
        is ApiError -> if (failure.code == WAITING_FOR_LOGIN) waitingForLogin else failure.message ?: unreachable
        is NotPermitted -> notPermitted
        is TailnetNotReady -> failure.message ?: unreachable
        is NotSent -> (failure.cause as? TailnetNotReady)?.message ?: unreachable
        is IOException -> unreachable
        else -> failure.message ?: unreachable
    }

    companion object {
        @Composable
        fun current() = Messages(
            badAddress = stringResource(R.string.bad_address),
            badCode = stringResource(R.string.bad_code),
            badQr = stringResource(R.string.bad_qr),
            notPermitted = stringResource(R.string.not_permitted),
            unreachable = stringResource(R.string.unreachable),
            waitingForLogin = stringResource(R.string.waiting_for_login),
        )
    }
}

/** Whether `host` is a Tailscale address, which the UI marks as encrypted. Literal addresses only: no lookup. */
fun onTailnet(host: String): Boolean {
    if (host.endsWith(".ts.net")) return true
    // A name would make getByName look it up on the UI thread; only literals are read here.
    val literal = ':' in host || Regex("""\d{1,3}(\.\d{1,3}){3}""").matches(host)
    return literal && runCatching { tailnet(InetAddress.getByName(host)) }.getOrDefault(false)
}
