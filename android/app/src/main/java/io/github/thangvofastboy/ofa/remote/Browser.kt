package io.github.thangvofastboy.ofa.remote

import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.Lifecycle
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import android.view.ViewGroup
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import androidx.core.net.toUri
import android.annotation.SuppressLint
import android.content.Intent
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * A web page of the computer, on the phone: pick a server its workspaces run
 * (or type a port), OFA opens it to this phone alone over Tailscale, and it
 * shows here. Closing it closes the computer's side too.
 */
/** Outlives the screen, for the relay close a departing screen sends. */
private val relays = CoroutineScope(SupervisorJob() + Dispatchers.IO)

@Composable
fun BrowserScreen(api: Api, secret: String?, say: (String?) -> Unit, close: () -> Unit) {
    val scope = rememberCoroutineScope()
    val messages = Messages.current()
    var ports by remember { mutableStateOf<Ports?>(null) }
    var page by remember { mutableStateOf<Pair<Int, String>?>(null) }
    var typed by remember { mutableStateOf("") }
    var opening by remember { mutableStateOf(false) }
    val openedTabText = stringResource(R.string.pc_browser_opened_tab)
    val openedSystemText = stringResource(R.string.pc_browser_opened_system)

    fun open(port: Int) {
        // A second tap while the first share is on its way would share twice.
        if (opening) return
        opening = true
        scope.launch {
            try {
                page = port to api.share(port, secret)
            } catch (failure: CancellationException) {
                throw failure
            } catch (failure: Exception) {
                say(messages.describe(failure))
            } finally {
                opening = false
            }
        }
    }

    // The computer stops relaying when the page closes; it would also on its
    // own, later. Sent from a scope that outlives this screen, so leaving it
    // any way (Back, the drawer, a sign-out) still closes the relay.
    fun unshare(port: Int) = relays.launch { runCatching { api.unshare(port, secret) } }

    fun leave() {
        val shared = page?.first
        page = null
        shared?.let(::unshare)
    }

    val showing by rememberUpdatedState(page)
    DisposableEffect(Unit) { onDispose { showing?.first?.let(::unshare) } }

    LaunchedEffect(api) {
        try {
            ports = api.ports(secret)
        } catch (failure: CancellationException) {
            throw failure
        } catch (failure: Exception) {
            say(messages.describe(failure))
        }
    }

    val current = page
    if (current != null) {
        PageView(current.second) { leave() }
        return
    }
    BackHandler(onBack = close)
    LazyColumn(
        Modifier.fillMaxSize().imePadding(),
        contentPadding = PaddingValues(start = 16.dp, top = 12.dp, end = 16.dp, bottom = 16.dp + bottomClearance()),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.browser), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
            }
            Text(stringResource(R.string.browser_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    typed, { typed = it.filter(Char::isDigit).take(5) }, Modifier.weight(1f),
                    placeholder = { Text(stringResource(R.string.port_hint)) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                )
                Spacer(Modifier.size(8.dp))
                GlassIconButton(Icons.Rounded.Public, stringResource(R.string.open_page), {
                    typed.toIntOrNull()?.takeIf { it in 1..65535 }?.let(::open)
                }, size = 48.dp, accent = true)
            }
        }
        val list = ports?.ports.orEmpty()
        if (ports != null && list.isEmpty()) item { Empty(stringResource(R.string.ports_none)) }
        items(list, key = { it.port }) { port ->
            Panel(Modifier.clickable { open(port.port) }) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.Public, null, tint = Palette.accent)
                    Spacer(Modifier.size(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text("localhost:${port.port}", fontWeight = FontWeight.SemiBold)
                        Text(
                            listOfNotNull(port.process.ifEmpty { null }, port.workspace).joinToString(" · "),
                            style = MaterialTheme.typography.labelSmall,
                            color = Palette.muted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    if (ports?.shared?.containsKey(port.port) == true) Dot(Palette.good)
                    IconButton(onClick = {
                        scope.launch {
                            try {
                                val embedded = api.openPcBrowserTab("http://localhost:${port.port}", secret)
                                say(if (embedded) openedTabText else openedSystemText)
                            } catch (failure: CancellationException) {
                                throw failure
                            } catch (failure: Exception) {
                                say(messages.describe(failure))
                            }
                        }
                    }) {
                        Icon(Icons.Rounded.Computer, stringResource(R.string.pc_open_on_pc), tint = Palette.muted)
                    }
                }
            }
        }
    }
}

/** The page itself, with back, forward, reload, open outside, and close. */
@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun PageView(url: String, close: () -> Unit) {
    val context = LocalContext.current
    var web by remember { mutableStateOf<WebView?>(null) }
    var progress by remember { mutableIntStateOf(0) }
    var address by remember { mutableStateOf(url) }
    BackHandler {
        val view = web
        if (view != null && view.canGoBack()) view.goBack() else close()
    }
    DisposableEffect(Unit) { onDispose { web?.destroy() } }
    // A dev server page keeps its timers and sockets running; paused with the app.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                // onPause stops animations; only pauseTimers stops the page's
                // script. Both are process-wide, and this is the only WebView.
                Lifecycle.Event.ON_PAUSE -> web?.run {
                    onPause()
                    pauseTimers()
                }
                Lifecycle.Event.ON_RESUME -> web?.run {
                    resumeTimers()
                    onResume()
                }
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            GlassIconButton(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.back), { web?.goBack() }, size = 36.dp)
            GlassIconButton(Icons.AutoMirrored.Rounded.ArrowForward, stringResource(R.string.forward), { web?.goForward() }, size = 36.dp)
            GlassIconButton(Icons.Rounded.Refresh, stringResource(R.string.refresh), { web?.reload() }, size = 36.dp)
            Text(address, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            GlassIconButton(Icons.AutoMirrored.Rounded.OpenInNew, stringResource(R.string.open_outside), {
                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, address.toUri())) }
            }, size = 36.dp)
            GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
        }
        if (progress in 1..99) LinearProgressIndicator(progress = { progress / 100f }, Modifier.fillMaxWidth())
        AndroidView(
            factory = { context ->
                WebView(context).apply {
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    val origin = url.toUri().let { it.scheme to it.authority }
                    webViewClient = object : WebViewClient() {
                        override fun onPageFinished(view: WebView, finished: String) {
                            address = finished
                        }

                        // Only the shared page loads here, with its script and
                        // storage on; a link elsewhere opens in the phone's browser.
                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                            // A frame inside the page stays in it; only the page itself leaves.
                            if (!request.isForMainFrame) return false
                            val target = request.url
                            if (target.scheme to target.authority == origin) return false
                            runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, target)) }
                            return true
                        }

                        // Android may end the page's renderer (low memory, a runaway
                        // page): the page closes rather than the whole app.
                        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                            (view.parent as? ViewGroup)?.removeView(view)
                            view.destroy()
                            if (web === view) web = null
                            close()
                            return true
                        }
                    }
                    webChromeClient = object : WebChromeClient() {
                        override fun onProgressChanged(view: WebView, newProgress: Int) {
                            progress = newProgress
                        }
                    }
                    loadUrl(url)
                    web = this
                }
            },
            modifier = Modifier.weight(1f).fillMaxWidth().padding(bottom = bottomClearance()),
        )
    }
}
