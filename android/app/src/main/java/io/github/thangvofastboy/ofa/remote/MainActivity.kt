package io.github.thangvofastboy.ofa.remote

import android.os.Build
import android.os.Bundle
import androidx.fragment.app.FragmentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import kotlinx.coroutines.launch
import java.io.IOException
import java.net.InetAddress

class MainActivity : FragmentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Transparent bars: the screens paint the theme's canvas behind them.
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        Palette.load(applicationContext)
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
    data class Pair(val origin: String?) : Route
    data class Home(val server: Server) : Route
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
        )
        is Route.Pair -> PairScreen(current.origin, cancel = if (servers.isEmpty()) null else ({ route = Route.Servers })) {
            servers = store.put(it)
            route = Route.Home(it)
        }
        is Route.Home -> HomeScreen(
            server = current.server,
            back = { route = Route.Servers },
            // OFA no longer knows the token: revoked on the computer, or forgotten here.
            signedOut = { reason ->
                servers = store.remove(current.server.origin)
                route = if (reason == SignOut.Expired) Route.Pair(current.server.origin) else Route.Servers
            },
        )
    }
}

@Composable
private fun ServersScreen(servers: List<Server>, open: (Server) -> Unit, add: () -> Unit, remove: (Server) -> Unit) {
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(20.dp)) {
        Header(stringResource(R.string.servers_title), stringResource(R.string.servers_hint))
        Spacer(Modifier.size(16.dp))
        LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(servers, key = { it.origin }) { server ->
                Card(
                    Modifier.fillMaxWidth().clickable { open(server) },
                    colors = CardDefaults.cardColors(containerColor = Palette.card),
                    border = Hairline,
                ) {
                    Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(server.name, fontWeight = FontWeight.SemiBold)
                            Text(server.origin, color = Palette.muted, style = MaterialTheme.typography.bodySmall)
                        }
                        IconButton(onClick = { remove(server) }) {
                            Icon(Icons.Default.Delete, stringResource(R.string.remove), tint = Palette.muted)
                        }
                    }
                }
            }
        }
        Button(onClick = add, Modifier.fillMaxWidth()) {
            Icon(Icons.Default.Add, null)
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.add_server))
        }
    }
}

@Composable
fun Header(title: String, subtitle: String?) {
    Column {
        Text(title, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
        subtitle?.let { Text(it, color = Palette.muted, style = MaterialTheme.typography.bodyMedium) }
    }
}

@Composable
private fun PairScreen(origin: String?, cancel: (() -> Unit)?, paired: (Server) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var address by remember { mutableStateOf(origin.orEmpty()) }
    var pin by remember { mutableStateOf("") }
    var name by remember { mutableStateOf(Build.MODEL.orEmpty()) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val messages = Messages.current()

    fun pair() {
        val target = parseTarget(address)
        if (target == null) {
            error = messages.badAddress
            return
        }
        if (pin.length != 6) {
            error = messages.badCode
            return
        }
        busy = true
        error = null
        scope.launch {
            try {
                val token = Api(target.origin, null).pair(pin, name.trim().take(MAX_NAME))
                paired(Server(target.host, target.origin, token))
            } catch (failure: Exception) {
                error = messages.describe(failure)
            } finally {
                busy = false
            }
        }
    }

    fun scanned(raw: String?) {
        val target = raw?.let(::parseTarget)
        if (target == null) {
            error = messages.badQr
            return
        }
        address = target.origin
        target.code?.let {
            pin = it
            pair()
        }
    }

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Header(stringResource(R.string.pair_title), stringResource(R.string.pair_hint))
        Button(
            onClick = {
                val options = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
                GmsBarcodeScanning.getClient(context, options).startScan()
                    .addOnSuccessListener { scanned(it.rawValue) }
                    .addOnFailureListener { error = messages.describe(it) }
            },
            Modifier.fillMaxWidth(),
            enabled = !busy,
        ) {
            Icon(Icons.Default.Search, null)
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.scan_qr))
        }
        Text(stringResource(R.string.or_type), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
        OutlinedTextField(
            address, { address = it }, Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.address)) },
            placeholder = { Text("100.101.102.103:7878") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
        )
        OutlinedTextField(
            pin, { value -> pin = value.filter(Char::isDigit).take(6) }, Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.code)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
        )
        OutlinedTextField(
            name, { name = it.take(MAX_NAME) }, Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.phone_name)) },
            singleLine = true,
        )
        error?.let { Text(it, color = Palette.bad) }
        Button(onClick = ::pair, Modifier.fillMaxWidth(), enabled = !busy) {
            if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Text(stringResource(R.string.pair))
        }
        cancel?.let { OutlinedButton(onClick = it, Modifier.fillMaxWidth()) { Text(stringResource(R.string.cancel)) } }
        Text(stringResource(R.string.tailscale_note), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
    }
}

// The server's MAX_NAME for a phone's name, in characters.
private const val MAX_NAME = 40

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
