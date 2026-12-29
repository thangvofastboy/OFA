package io.github.thangvofastboy.ofa.remote

import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.Lifecycle
import java.io.ByteArrayInputStream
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
import android.webkit.HttpAuthHandler
import android.webkit.WebResourceResponse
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
import kotlinx.coroutines.withContext
import androidx.core.content.ContextCompat
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature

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
    var pageProxy by remember { mutableStateOf<TailnetProxy?>(null) }
    // Keeps the node, and so the proxy the page's override names, up while the page shows.
    var nodeHold by remember { mutableStateOf<(() -> Unit)?>(null) }
    var typed by remember { mutableStateOf("") }
    var opening by remember { mutableStateOf(false) }
    val openedTabText = stringResource(R.string.pc_browser_opened_tab)
    val openedSystemText = stringResource(R.string.pc_browser_opened_system)

    fun open(port: Int) {
        // A second tap while the first share is on its way would share twice.
        if (opening) return
        opening = true
        scope.launch {
            // Released in `finally` unless handed to the page: a cancel after the lookup must not leak it.
            var hold: (() -> Unit)? = null
            try {
                val url = api.share(port, secret)
                pageProxy = withContext(Dispatchers.IO) {
                    Tailnet.use {
                        Tailnet.proxyFor(url.toUri().host.orEmpty().removePrefix("[").removeSuffix("]"))
                            ?.also { hold = Tailnet.hold() }
                    }
                }
                nodeHold?.invoke()
                nodeHold = hold
                hold = null
                page = port to url
            } catch (failure: CancellationException) {
                throw failure
            } catch (failure: Exception) {
                say(messages.describe(failure))
            } finally {
                hold?.invoke()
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
        nodeHold?.invoke()
        nodeHold = null
        shared?.let(::unshare)
    }

    val showing by rememberUpdatedState(page)
    DisposableEffect(Unit) {
        onDispose {
            showing?.first?.let(::unshare)
            // Read from the state itself, not a copy updated after composition: a hold set just
            // before the screen left would otherwise be missed and keep the node up for good.
            nodeHold?.invoke()
            nodeHold = null
        }
    }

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
        PageView(current.second, pageProxy) { leave() }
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
        item { PcBrowserTabsSection(api, secret, say) }
    }
}

/**
 * WebView's proxy override is process-wide, so it is set only while this page shows. With
 * reverse bypass only the computer's host goes through the node, and the page's other hosts
 * (fonts, CDNs) use the phone's network; an older WebView sends everything to the node, which
 * reaches only the tailnet.
 */
private val LOOPBACK_RULES = listOf("localhost", "*.localhost", "127.0.0.0/8", "[::1]", "0.0.0.0")

private fun pageProxyConfig(proxy: TailnetProxy, host: String): ProxyConfig {
    // Loopback is sent to the node too, which refuses anything outside the tailnet: a server on
    // this phone must never be asked, or it could ask back with the proxy's realm (WebSockets and
    // service workers pass shouldInterceptRequest by). Chromium skips the proxy for loopback
    // unless its implicit rules are removed.
    val builder = ProxyConfig.Builder().addProxyRule("http://${proxy.host}:${proxy.port}").removeImplicitRules()
    if (WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE_REVERSE_BYPASS)) {
        // Reversed, the "bypass" list is the list of hosts that do use the proxy.
        (listOf(if (':' in host) "[$host]" else host) + LOOPBACK_RULES).forEach(builder::addBypassRule)
        builder.setReverseBypassEnabled(true)
    }
    return builder.build()
}

/** The page itself, with back, forward, reload, open outside, and close. `proxy`: the app's Tailscale node carries it. */
@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun PageView(url: String, proxy: TailnetProxy?, close: () -> Unit) {
    val context = LocalContext.current
    var web by remember { mutableStateOf<WebView?>(null) }
    var progress by remember { mutableIntStateOf(0) }
    var address by remember { mutableStateOf(url) }
    BackHandler {
        val view = web
        if (view != null && view.canGoBack()) view.goBack() else close()
    }
    val overridden = proxy != null && WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)
    DisposableEffect(Unit) {
        onDispose {
            web?.destroy()
            if (overridden && WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
                ProxyController.getInstance().clearProxyOverride(ContextCompat.getMainExecutor(context)) {}
            }
        }
    }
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

                        // Chromium sends loopback past the proxy, and any app on the phone can read
                        // the realm from the proxy's 407. A loopback server could then ask with that
                        // realm and get the password, so while the node carries the page no loopback
                        // request is made at all.
                        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
                            if (proxy != null && isLoopbackHost(request.url.host)) {
                                WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), ByteArrayInputStream(ByteArray(0)))
                            } else {
                                null
                            }

                        // The node's proxy asks for its password. The callback is not told the
                        // port, so the realm, new on every node start, tells it from any other server.
                        override fun onReceivedHttpAuthRequest(view: WebView, handler: HttpAuthHandler, host: String, realm: String) {
                            if (proxy != null && host == proxy.host && realm == proxy.realm) {
                                handler.proceed(proxy.user, proxy.password)
                            } else {
                                super.onReceivedHttpAuthRequest(view, handler, host, realm)
                            }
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
                    if (proxy != null && overridden && WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
                        // The override applies asynchronously; loading before it lands would skip the node.
                        val pageHost = url.toUri().host.orEmpty().removePrefix("[").removeSuffix("]")
                        ProxyController.getInstance().setProxyOverride(pageProxyConfig(proxy, pageHost), ContextCompat.getMainExecutor(context)) {
                            if (web === this) loadUrl(url)
                        }
                    } else {
                        loadUrl(url)
                    }
                    web = this
                }
            },
            modifier = Modifier.weight(1f).fillMaxWidth().padding(bottom = bottomClearance()),
        )
    }
}

/** Whether `host` (from a URL, brackets allowed) names this device: localhost, 127.0.0.0/8, ::1 or 0.0.0.0. */
internal fun isLoopbackHost(host: String?): Boolean {
    val bare = host?.trim()?.removePrefix("[")?.removeSuffix("]")?.trimEnd('.')?.lowercase() ?: return false
    if (bare == "localhost" || bare.endsWith(".localhost")) return true
    if (bare == "::1" || bare == "0:0:0:0:0:0:0:1" || bare == "0.0.0.0" || bare == "::") return true
    if (bare.startsWith("::ffff:")) return isLoopbackHost(bare.removePrefix("::ffff:"))
    val parts = bare.split('.')
    return parts.size == 4 && parts[0] == "127" && parts.all { part -> part.toIntOrNull()?.let { it in 0..255 } == true }
}
