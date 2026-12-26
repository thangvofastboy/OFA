package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri

/** How long the node stays up for a login the user opened, past the idle stop in Saver. */
private const val LOGIN_KEEP_MS = 30 * 60_000L

private fun openLogin(context: Context, url: String) {
    // The login page hides OFA; in Saver the node would otherwise stop before the login completes.
    Tailnet.keepAlive(LOGIN_KEEP_MS)
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, url.toUri()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
}

/** The Settings card for the app's own Tailscale node: switch, state, login (link or auth key), logout. */
@Composable
internal fun TailnetSettings() {
    val context = LocalContext.current
    val status by Tailnet.status.collectAsState()
    var enabled by remember { mutableStateOf(Tailnet.enabled(context)) }
    var key by remember { mutableStateOf("") }
    // The login page opens only on the user's tap: a node whose key expired asks for one on its own.
    var openWhenReady by remember { mutableStateOf(false) }
    val loggedIn = remember(status) { Tailnet.loggedIn(context) }
    var showDevices by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) { Tailnet.refresh() }
    LaunchedEffect(status.loginUrl, openWhenReady) {
        val url = status.loginUrl ?: return@LaunchedEffect
        if (openWhenReady) {
            openWhenReady = false
            openLogin(context, url)
        }
    }

    Toggle(SettingRow.TailnetTitle, enabled && Tailnet.supported) { on ->
        if (!Tailnet.supported) return@Toggle
        enabled = on
        Tailnet.setEnabled(context, on)
    }
    if (!Tailnet.supported) {
        Text(stringResource(R.string.tailnet_unsupported), style = MaterialTheme.typography.bodySmall, color = Palette.warn)
        return
    }
    if (!enabled) return
    // Outside the Running branch, so the sheet stays and says so when the node stops while it is open.
    if (showDevices) TailnetDevicesSheet { showDevices = false }

    Spacer(Modifier.size(10.dp))
    val line = when {
        status.phase == TailnetPhase.Running ->
            stringResource(R.string.tailnet_connected, status.name ?: "-", status.ip ?: "-")
        (status.loginUrl != null || status.phase == TailnetPhase.NeedsLogin) && loggedIn -> stringResource(R.string.tailnet_needs_login)
        status.phase == TailnetPhase.Starting -> stringResource(R.string.tailnet_starting)
        loggedIn -> stringResource(R.string.tailnet_stopped)
        else -> stringResource(R.string.tailnet_logged_out)
    }
    Text(line, style = MaterialTheme.typography.bodyMedium)
    status.failure?.let {
        Text(stringResource(R.string.tailnet_failed, it), style = MaterialTheme.typography.bodySmall, color = Palette.bad)
    }
    status.error?.let {
        Text(stringResource(R.string.tailnet_error, it), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
    }
    Spacer(Modifier.size(10.dp))

    if (status.phase == TailnetPhase.Running) {
        OutlinedButton(onClick = { showDevices = true }, modifier = Modifier.fillMaxWidth()) {
            Icon(Icons.Rounded.Devices, null, Modifier.size(18.dp))
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.tailnet_devices))
        }
        Spacer(Modifier.size(8.dp))
        OutlinedButton(onClick = { Tailnet.logout() }, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.tailnet_logout))
        }
        return
    }
    OutlinedTextField(
        key,
        { key = it.trim() },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.tailnet_auth_key)) },
        singleLine = true,
        visualTransformation = PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
    )
    Spacer(Modifier.size(10.dp))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Button(
            onClick = {
                val url = status.loginUrl
                if (key.isEmpty() && url != null) {
                    openLogin(context, url)
                } else {
                    openWhenReady = key.isEmpty()
                    // The key goes to the node and is not kept: the node keeps its own login.
                    Tailnet.login(key)
                    key = ""
                }
            },
            modifier = Modifier.weight(1f),
        ) { Text(stringResource(R.string.tailnet_login)) }
        if (loggedIn) {
            OutlinedButton(onClick = { Tailnet.logout() }, modifier = Modifier.weight(1f)) {
                Text(stringResource(R.string.tailnet_logout))
            }
        }
    }
}
