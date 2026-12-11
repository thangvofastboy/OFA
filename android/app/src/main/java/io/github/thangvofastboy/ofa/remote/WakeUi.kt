package io.github.thangvofastboy.ofa.remote

import android.os.SystemClock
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.IOException

/** Where waking one computer stands. `Sent`: the packet went, but this phone cannot ask whether it worked. */
private enum class Waking { Idle, Waiting, Up, TimedOut, SendFailed, Sent }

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
            // A refusal ends the wait as well: asking again would only add to the computer's lockout.
            var last: Reach = Reach.Down
            waitUntilUp(up = { reach { api.wakeDetails() }.also { last = it } != Reach.Down })
            state = when {
                last.answered -> Waking.Up
                last == Reach.Unasked -> Waking.Sent
                else -> Waking.TimedOut
            }
            if (last.answered) onWoken()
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
                Waking.Sent -> R.string.wake_sent
                Waking.Idle -> null
            }
            status?.let { Text(stringResource(it), style = MaterialTheme.typography.bodySmall, color = Palette.muted, modifier = Modifier.weight(1f)) }
        }
        Text(stringResource(R.string.wake_lan_only), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
    }
}
