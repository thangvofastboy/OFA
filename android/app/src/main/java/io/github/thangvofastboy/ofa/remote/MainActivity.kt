package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.os.Bundle
import androidx.fragment.app.FragmentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import java.io.IOException
import java.net.InetAddress

class MainActivity : FragmentActivity() {
    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(Language.wrap(newBase))

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Transparent bars: the screens paint the theme's canvas behind them.
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        Palette.load(applicationContext)
        Prefs.load(applicationContext)
        val store = Store(applicationContext)
        // The bubble the user turned on comes back with the app after a reboot or a kill.
        if (Prefs.bubble(this) && android.provider.Settings.canDrawOverlays(this)) BubbleService.start(this)
        setContent {
            OfaTheme {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    Locked { App(store) }
                }
            }
        }
    }
}

private sealed interface Route {
    data object Servers : Route
    /** `alias` carries the user's name for a computer across pairing it again. */
    data class Pair(val origin: String?, val alias: String? = null) : Route
    data object Fleet : Route
    data class Home(val server: Server, val startTab: Int = 0, val focusPane: String? = null) : Route
}

@Composable
private fun App(store: Store) {
    var servers by remember { mutableStateOf(store.load()) }
    var route by remember {
        mutableStateOf<Route>(
            when (servers.size) {
                0 -> Route.Pair(null)
                1 -> Route.Home(servers[0])
                else -> Route.Servers
            },
        )
    }
    BackHandler(route !is Route.Servers && servers.isNotEmpty()) { route = Route.Servers }
    LaunchedEffect(route) { (route as? Route.Home)?.let { store.opened(it.server) } }
        when (val current = route) {
        Route.Servers -> ServersScreen(
            servers = servers,
            open = { route = Route.Home(it) },
            add = { route = Route.Pair(null) },
            remove = { servers = store.remove(it.origin) },
            rename = { server, alias -> servers = store.rename(server.origin, alias) },
            allAgents = { route = Route.Fleet },
        )
        Route.Fleet -> AllAgentsScreen(
            servers = servers,
            back = { route = Route.Servers },
            open = { server, pane -> route = Route.Home(server, startTab = TERMINAL_TAB, focusPane = pane) },
        )
        is Route.Pair -> PairScreen(current.origin, cancel = if (servers.isEmpty()) null else ({ route = Route.Servers })) {
            // Only the computer being paired again keeps its name; a scanned code may be another one.
            val server = if (it.origin == current.origin) it.copy(alias = current.alias) else it
            servers = store.put(server)
            route = Route.Home(servers.firstOrNull { s -> s.origin == server.origin } ?: server)
        }
        is Route.Home -> HomeScreen(
            server = current.server,
            startTab = current.startTab,
            focusPane = current.focusPane,
            back = { route = Route.Servers },
            // OFA no longer knows the token: revoked on the computer, or forgotten here.
            signedOut = { reason ->
                servers = store.remove(current.server.origin)
                route = if (reason == SignOut.Expired) Route.Pair(current.server.origin, current.server.alias) else Route.Servers
            },
        )
    }
}

/** User-facing text for failures, resolved once per composition. */
class Messages(
    val badAddress: String,
    val badCode: String,
    val badQr: String,
    private val notPermitted: String,
    private val unreachable: String,
) {
    fun describe(failure: Throwable): String = when (failure) {
        is ApiError -> failure.message ?: unreachable
        is NotPermitted -> notPermitted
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
