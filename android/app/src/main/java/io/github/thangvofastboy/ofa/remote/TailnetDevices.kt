package io.github.thangvofastboy.ofa.remote

import android.os.Build
import android.text.format.DateUtils
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray

private const val DEVICES_POLL_MS = 10_000L

// A cancelled read keeps blocking in Go until its timeout: the next one, from this sheet or a reopened one, waits for it.
private val reading = Mutex()

/** One device of the tailnet, as the node's `Peers` reports it. `lastSeen` is Unix seconds, 0 when unknown or online. */
data class TailnetDevice(
    val name: String,
    val dns: String,
    val os: String,
    val ips: List<String>,
    val online: Boolean,
    val lastSeen: Long,
    val self: Boolean,
)

/** The node's device list, in its order. Throws [org.json.JSONException] when `json` is not an array. */
internal fun parseDevices(json: String): List<TailnetDevice> {
    val array = JSONArray(json)
    return (0 until array.length()).mapNotNull { i ->
        val o = array.optJSONObject(i) ?: return@mapNotNull null
        val ips = o.optJSONArray("ips")
        TailnetDevice(
            name = o.optString("name"),
            dns = o.optString("dns"),
            os = o.optString("os"),
            ips = (0 until (ips?.length() ?: 0)).mapNotNull { ips?.optString(it)?.takeIf(String::isNotEmpty) },
            online = o.optBoolean("online"),
            lastSeen = o.optLong("lastSeen"),
            self = o.optBoolean("self"),
        )
    }
}

enum class OsKind { Phone, Computer, Other }

internal fun osKind(os: String): OsKind = when (os.lowercase()) {
    "android", "ios" -> OsKind.Phone
    "linux", "windows", "macos" -> OsKind.Computer
    else -> OsKind.Other
}

/** The tailnet's devices, read every few seconds while open and the app is in the foreground. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TailnetDevicesSheet(dismiss: () -> Unit) {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val running = Tailnet.status.collectAsState().value.phase == TailnetPhase.Running
    var devices by remember { mutableStateOf<List<TailnetDevice>?>(null) }
    var failed by remember { mutableStateOf(false) }
    var refreshKey by remember { mutableIntStateOf(0) }
    val copied = stringResource(R.string.copied)

    LaunchedEffect(refreshKey, running) {
        if (!running) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                val read = reading.withLock { withContext(Dispatchers.IO) { runCatching { Tailnet.devices() } } }
                read.onSuccess { devices = it }
                failed = read.isFailure
                delay(DEVICES_POLL_MS)
            }
        }
    }

    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        val list = devices
        LazyColumn(
            Modifier.navigationBarsPadding(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item(key = "header") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(stringResource(R.string.tailnet_devices_title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                        if (running && list != null) {
                            Text(
                                stringResource(R.string.tailnet_devices_online, list.count { it.online }, list.size),
                                style = MaterialTheme.typography.labelSmall,
                                color = Palette.muted,
                            )
                        }
                    }
                    IconButton(onClick = { refreshKey++ }, enabled = running) {
                        Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh), tint = Palette.accent)
                    }
                }
            }
            when {
                !running -> item(key = "state") { StateLine(stringResource(R.string.tailnet_devices_not_running)) }
                list == null && failed -> item(key = "state") { StateLine(stringResource(R.string.tailnet_devices_error), Palette.bad) }
                list == null -> item(key = "state") { CircularProgressIndicator(Modifier.padding(8.dp).size(24.dp)) }
                else -> {
                    items(list) { device ->
                        DeviceRow(device) { ip ->
                            copyText(context, ip)
                            // Android 13 and later confirm a copy themselves.
                            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) Toast.makeText(context, copied, Toast.LENGTH_SHORT).show()
                        }
                    }
                    if (list.none { !it.self }) item(key = "empty") { StateLine(stringResource(R.string.tailnet_devices_empty)) }
                    if (failed) item(key = "failed") { StateLine(stringResource(R.string.tailnet_devices_error), Palette.bad) }
                }
            }
        }
    }
}

@Composable
private fun StateLine(text: String, color: Color = Palette.muted) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = color)
}

@Composable
private fun DeviceRow(device: TailnetDevice, copy: (String) -> Unit) {
    val presence = when {
        device.online -> stringResource(R.string.tailnet_device_online)
        device.lastSeen > 0 -> stringResource(
            R.string.tailnet_device_seen,
            DateUtils.getRelativeTimeSpanString(device.lastSeen * 1000, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS),
        )
        else -> stringResource(R.string.tailnet_device_offline)
    }
    val icon = when (osKind(device.os)) {
        OsKind.Phone -> Icons.Rounded.Smartphone
        OsKind.Computer -> Icons.Rounded.Computer
        OsKind.Other -> Icons.Rounded.Devices
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.padding(top = 8.dp).size(8.dp).background(if (device.online) Palette.good else Palette.muted, CircleShape))
        Icon(icon, null, Modifier.size(22.dp), tint = Palette.muted)
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    device.name,
                    Modifier.weight(1f, fill = false),
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (device.self) Text(stringResource(R.string.tailnet_device_self), style = MaterialTheme.typography.labelSmall, color = Palette.accent)
            }
            Text(
                listOf(device.os, presence).filter(String::isNotEmpty).joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
            )
            for (ip in device.ips) {
                Text(
                    ip,
                    Modifier.clickable { copy(ip) }.heightIn(min = 40.dp).wrapContentHeight(Alignment.CenterVertically),
                    style = MaterialTheme.typography.labelMedium,
                    fontFamily = FontFamily.Monospace,
                    color = Palette.accent,
                )
            }
        }
    }
}
