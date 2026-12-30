package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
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

/** A poll's wait: its usual cadence, or the longer backoff after `failures` failed tries in a row. */
internal fun backoffDelayMs(usualMs: Long, failures: Int): Long =
    if (failures <= 0) usualMs else maxOf(usualMs, sseReconnectDelayMs(failures))

/** Whether the older-server poll fetches its lists again; `lastMs` is null until one fetch worked. */
internal fun legacyListsDue(lastMs: Long?, nowMs: Long, everyMs: Long): Boolean =
    lastMs == null || nowMs - lastMs >= everyMs

/** The pause before reopening a feed that ended cleanly without one event, so a feed that closes at once cannot spin. */
internal const val RECONNECT_MS = 1_000L

/** How long one `unavailable` from the computer waits for a good event before the banner shows. */
internal const val UNAVAILABLE_GRACE_MS = 2_000L

/** Whether the computer has been silent long enough since `silentSince` for the "not answering" banner. */
internal fun bannerDue(silentSince: Long?, now: Long): Boolean =
    silentSince != null && now - silentSince >= UNAVAILABLE_GRACE_MS

/** How long a feed must have lasted for its clean end to be OFA's lifetime limit, not a refusal. */
internal const val LASTED_MS = 5_000L

/** The wait before reopening a feed that ended cleanly after `lastedMs`: at once unless it ended almost at once. */
internal fun cleanEndDelayMs(lastedMs: Long): Long = if (lastedMs >= LASTED_MS) 0L else RECONNECT_MS

/** How the live feed treats a failure. */
internal enum class FeedFailure { SignedOut, Legacy, Shown, Transient }

/** A 5xx is a passing failure, as a dropped connection is: retried with backoff, shown only when it repeats. */
internal fun feedFailure(failure: Exception): FeedFailure = when {
    failure !is ApiError -> FeedFailure.Transient
    failure.status == 401 -> FeedFailure.SignedOut
    failure.status == 404 -> FeedFailure.Legacy
    failure.status in 500..599 -> FeedFailure.Transient
    else -> FeedFailure.Shown
}

/**
 * Which default-network callbacks mean the feed's socket may be dead, from plain values so it is
 * testable: the network came back after a loss, the default moved to another network (Wi-Fi to
 * mobile arrives as `onAvailable` of the new one, without `onLost`), or the default network lost
 * an address or changed interface. A bare `onAvailable` of the network already in use, the link
 * properties Android reports right after each `onAvailable`, and an added address (IPv6 arriving
 * after a Wi-Fi join) do not restart a healthy feed.
 */
internal class NetworkChanges(hadNetwork: Boolean) {
    private var network: Long? = null
    private var lost = !hadNetwork
    private var link: Pair<String?, Set<String>>? = null

    fun available(handle: Long): Boolean {
        val changed = lost || (network != null && network != handle)
        if (network != handle) link = null
        network = handle
        lost = false
        return changed
    }

    fun lost() {
        lost = true
    }

    /** `addresses` are the network's host addresses as plain strings. */
    fun linkChanged(handle: Long, iface: String?, addresses: Set<String>): Boolean {
        if (handle != network) return false
        val before = link
        link = iface to addresses
        return before != null && (before.first != iface || !addresses.containsAll(before.second))
    }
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
                // Callbacks arrive on one ConnectivityManager thread, in order.
                private val changes = NetworkChanges(hadInitial)

                private fun restored() {
                    mainHandler.post { latestOnRestored() }
                }

                override fun onAvailable(network: Network) {
                    if (changes.available(network.networkHandle)) restored()
                }

                override fun onLost(network: Network) {
                    changes.lost()
                }

                override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
                    val addresses = properties.linkAddresses.mapNotNullTo(HashSet()) { it.address.hostAddress }
                    if (changes.linkChanged(network.networkHandle, properties.interfaceName, addresses)) restored()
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
