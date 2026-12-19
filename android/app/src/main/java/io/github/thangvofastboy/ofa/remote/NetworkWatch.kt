package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext

/** Progressive backoff between failed SSE stream attempts, capped at 8 seconds. */
fun sseReconnectDelayMs(failures: Int): Long = when {
    failures <= 1 -> 400L
    failures == 2 -> 1_200L
    failures == 3 -> 2_500L
    failures == 4 -> 5_000L
    else -> 8_000L
}

/**
 * Watches Android's default network (Wi-Fi <-> 4G/5G switches, Tailscale VPN coming up, or
 * link recovery) and calls [onRestored] on the main thread when connectivity returns or changes.
 */
@Composable
fun NetworkReconnectEffect(onRestored: () -> Unit) {
    val context = LocalContext.current.applicationContext
    val latestOnRestored by rememberUpdatedState(onRestored)
    val mainHandler = remember { Handler(Looper.getMainLooper()) }

    DisposableEffect(context) {
        val cm = runCatching {
            context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
        }.getOrNull()
        if (cm == null) {
            onDispose { }
        } else {
            val hadInitial = runCatching { cm.activeNetwork != null }.getOrDefault(false)
            val callback = object : ConnectivityManager.NetworkCallback() {
                private var skipInitial = hadInitial
                private var lostSinceAvailable = false

                override fun onAvailable(network: Network) {
                    if (skipInitial) {
                        skipInitial = false
                        return
                    }
                    lostSinceAvailable = false
                    mainHandler.post { latestOnRestored() }
                }

                override fun onLost(network: Network) {
                    lostSinceAvailable = true
                }
            }
            val registered = runCatching {
                cm.registerDefaultNetworkCallback(callback)
                true
            }.getOrDefault(false)
            onDispose {
                if (registered) {
                    runCatching { cm.unregisterNetworkCallback(callback) }
                }
            }
        }
    }
}
