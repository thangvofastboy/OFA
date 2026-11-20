package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.IOException

/** How often the computers list asks each computer whether it is there, while it is shown. */
private const val REACH_POLL_MS = 5_000L

/** Where waking one computer stands. */
private enum class Waking { Idle, Waiting, Up, TimedOut, SendFailed }

/**
 * Whether each computer in `servers` answers, by origin, asked every few seconds while the caller is
 * shown and the app is in front. The ask is the wake-details call, so a computer paired before OFA
 * gave them out hands them over here, and `found` is told to keep them. Empty until the first round.
 */
@Composable
internal fun rememberReach(servers: List<Server>, found: (Server, Wake) -> Unit): Map<String, Boolean> {
    var up by remember { mutableStateOf<Map<String, Boolean>>(emptyMap()) }
    val current by rememberUpdatedState(servers)
    val keep by rememberUpdatedState(found)
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            val apis = HashMap<String, Api>()
            while (true) {
                val round = coroutineScope {
                    current.map { server ->
                        async {
                            val api = apis.getOrPut(server.origin + server.token) { Api(server.origin, server.token) }
                            val answer = reach { api.wakeDetails() }
                            if (answer is Reach.Up && answer.wake != null && answer.wake != server.wake) keep(server, answer.wake)
                            server.origin to (answer is Reach.Up)
                        }
                    }.awaitAll().toMap()
                }
                up = round
                delay(REACH_POLL_MS)
            }
        }
    }
    return up
}

/**
 * The wake button for a computer that cannot be reached, with a note that it works on the same LAN
 * only. It sends the magic packet, then waits up to a minute for the computer to answer and calls
 * `woken` once it does. The caller shows it only for a computer [canWake] allows.
 */
@Composable
fun WakeAction(server: Server, woken: () -> Unit, modifier: Modifier = Modifier) {
    val target = remember(server.wake) { server.wake?.target() } ?: return
    val scope = rememberCoroutineScope()
    val api = remember(server) { Api(server.origin, server.token) }
    var state by remember(server.origin) { mutableStateOf(Waking.Idle) }
    val onWoken by rememberUpdatedState(woken)

    fun wake() {
        state = Waking.Waiting
        scope.launch {
            try {
                sendMagic(target)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: IOException) {
                state = Waking.SendFailed
                return@launch
            }
            val up = waitUntilUp(up = { reach { api.wakeDetails() } is Reach.Up })
            state = if (up) Waking.Up else Waking.TimedOut
            if (up) onWoken()
        }
    }

    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlinedButton(onClick = ::wake, enabled = state != Waking.Waiting && state != Waking.Up, shape = RoundedCornerShape(14.dp)) {
                if (state == Waking.Waiting) CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp, color = Palette.accent)
                else Icon(Icons.Rounded.PowerSettingsNew, null, Modifier.size(18.dp), tint = Palette.accent)
                Text(stringResource(R.string.wake), Modifier.padding(start = 8.dp), color = Palette.accent)
            }
            val status = when (state) {
                Waking.Waiting -> R.string.wake_waiting
                Waking.Up -> R.string.wake_up
                Waking.TimedOut -> R.string.wake_timeout
                Waking.SendFailed -> R.string.wake_failed
                Waking.Idle -> null
            }
            status?.let { Text(stringResource(it), style = MaterialTheme.typography.bodySmall, color = Palette.muted, modifier = Modifier.weight(1f)) }
        }
        Text(stringResource(R.string.wake_lan_only), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
    }
}
