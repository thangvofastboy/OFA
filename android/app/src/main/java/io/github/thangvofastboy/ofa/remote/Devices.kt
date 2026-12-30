package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

private const val MAX_DEVICE_ARG = 256

private fun cleanDeviceToken(input: String): String? {
    if (input.any { it.isISOControl() }) return null
    val trimmed = input.trim()
    if (trimmed.isEmpty() || trimmed.length > MAX_DEVICE_ARG) return null
    return trimmed
}

internal fun hostSelectArgs(id: String): List<String>? =
    cleanDeviceToken(id)?.let { listOf("host", "select", it) }

internal fun portForwardArgs(port: Int): List<String>? =
    if (port in 1..65535) listOf("ports", "forward", port.toString()) else null

internal fun portUnforwardArgs(port: Int): List<String>? =
    if (port in 1..65535) listOf("ports", "unforward", port.toString()) else null

internal fun portOpenArgs(port: Int): List<String>? =
    if (port in 1..65535) listOf("ports", "open", port.toString()) else null

internal fun processesListArgs(pane: String): List<String>? =
    cleanDeviceToken(pane)?.let { listOf("processes", "--pane", it) }

internal fun processKillArgs(pane: String, pid: Int): List<String>? {
    val cleanPane = cleanDeviceToken(pane) ?: return null
    if (pid <= 0) return null
    return listOf("processes", "kill", pid.toString(), "--pane", cleanPane)
}

internal fun teleportArgs(host: String, worktree: String? = null): List<String>? {
    val cleanHost = cleanDeviceToken(host) ?: return null
    val cleanWorktree = worktree?.takeIf { it.isNotBlank() }?.let { cleanDeviceToken(it) ?: return null }
    return buildList {
        add("teleport")
        add("--to")
        add(cleanHost)
        if (cleanWorktree != null) add(cleanWorktree)
    }
}

data class HostRow(
    val id: String,
    val label: String,
    val status: String,
    val selected: Boolean,
)

data class PortRow(
    val port: Int,
    val bind: String,
    val process: String?,
    val localUrl: String?,
)

data class ForwardRow(
    val host: String,
    val port: Int,
    val state: String,
    val localUrl: String?,
    val reason: String?,
)

data class PortsView(
    val host: String,
    val workspace: String,
    val listening: List<PortRow>,
    val forwards: List<ForwardRow>,
    val note: String?,
)

data class SystemLoadView(
    val host: String,
    val cpuPercent: Double?,
    val memoryUsed: Long?,
    val memoryTotal: Long?,
    val cores: Int?,
    val load: List<Double>,
    val uptimeSeconds: Long?,
    val diskAvailable: Long?,
    val diskTotal: Long?,
    val note: String?,
)

data class PaneProcessRow(
    val pid: Int,
    val parent: Int?,
    val depth: Int,
    val name: String,
    val command: String,
    val cpu: Double?,
    val memory: Long,
    val foreground: Boolean,
)

data class PaneProcessesView(
    val pane: String,
    val processes: List<PaneProcessRow>,
    val hidden: Int,
    val cpu: Double,
    val memory: Long,
)

internal fun parseHosts(list: JSONArray): List<HostRow> = buildList {
    for (i in 0 until list.length()) {
        val obj = list.optJSONObject(i) ?: continue
        val id = obj.optString("id").takeIf { it.isNotBlank() } ?: continue
        add(
            HostRow(
                id = id,
                label = obj.optString("label", id).ifBlank { id },
                status = obj.optString("status", ""),
                selected = obj.optBoolean("selected", false),
            ),
        )
    }
}

internal fun parsePorts(json: JSONObject): PortsView {
    val listening = json.optJSONArray("listening").orEmptyObjects().mapNotNull { obj ->
        val port = obj.optInt("port", 0)
        if (port <= 0) return@mapNotNull null
        PortRow(
            port = port,
            bind = obj.optString("bind", ":$port"),
            process = obj.optString("process").takeIf { it.isNotBlank() && it != "null" },
            localUrl = obj.optString("local_url").takeIf { it.isNotBlank() && it != "null" },
        )
    }
    val forwards = json.optJSONArray("forwards").orEmptyObjects().mapNotNull { obj ->
        val port = obj.optInt("port", 0)
        if (port <= 0) return@mapNotNull null
        ForwardRow(
            host = obj.optString("host", ""),
            port = port,
            state = obj.optString("state", ""),
            localUrl = obj.optString("local_url").takeIf { it.isNotBlank() && it != "null" },
            reason = obj.optString("reason").takeIf { it.isNotBlank() && it != "null" },
        )
    }
    return PortsView(
        host = json.optString("host", ""),
        workspace = json.optString("workspace", ""),
        listening = listening,
        forwards = forwards,
        note = json.optString("note").takeIf { it.isNotBlank() && it != "null" },
    )
}

internal fun parseSystem(json: JSONObject): SystemLoadView {
    val note = json.optString("note").takeIf { it.isNotBlank() && it != "null" }
    val loadObj = json.optJSONObject("load") ?: return SystemLoadView(
        host = "",
        cpuPercent = null,
        memoryUsed = null,
        memoryTotal = null,
        cores = null,
        load = emptyList(),
        uptimeSeconds = null,
        diskAvailable = null,
        diskTotal = null,
        note = note,
    )
    val loadArr = loadObj.optJSONArray("load")
    val loadTriplet = buildList {
        if (loadArr != null) {
            for (i in 0 until loadArr.length()) {
                val value = loadArr.optDouble(i)
                if (!value.isNaN()) add(value)
            }
        }
    }
    return SystemLoadView(
        host = loadObj.optString("host", ""),
        cpuPercent = loadObj.optDouble("cpu_percent").takeUnless { it.isNaN() },
        memoryUsed = if (loadObj.has("memory_used") && !loadObj.isNull("memory_used")) loadObj.optLong("memory_used") else null,
        memoryTotal = if (loadObj.has("memory_total") && !loadObj.isNull("memory_total")) loadObj.optLong("memory_total") else null,
        cores = if (loadObj.has("cores") && !loadObj.isNull("cores")) loadObj.optInt("cores") else null,
        load = loadTriplet,
        uptimeSeconds = if (loadObj.has("uptime_seconds") && !loadObj.isNull("uptime_seconds")) loadObj.optLong("uptime_seconds") else null,
        diskAvailable = if (loadObj.has("disk_available") && !loadObj.isNull("disk_available")) loadObj.optLong("disk_available") else null,
        diskTotal = if (loadObj.has("disk_total") && !loadObj.isNull("disk_total")) loadObj.optLong("disk_total") else null,
        note = note,
    )
}

internal fun parseProcesses(json: JSONObject): PaneProcessesView {
    val rows = json.optJSONArray("processes").orEmptyObjects().mapNotNull { obj ->
        val pid = obj.optInt("pid", 0)
        if (pid <= 0) return@mapNotNull null
        PaneProcessRow(
            pid = pid,
            parent = if (obj.has("parent") && !obj.isNull("parent")) obj.optInt("parent") else null,
            depth = obj.optInt("depth", 0).coerceAtLeast(0),
            name = obj.optString("name", "process"),
            command = obj.optString("command", ""),
            cpu = obj.optDouble("cpu").takeUnless { it.isNaN() },
            memory = obj.optLong("memory", 0L).coerceAtLeast(0L),
            foreground = obj.optBoolean("foreground", false),
        )
    }
    return PaneProcessesView(
        pane = json.optString("pane", ""),
        processes = rows,
        hidden = json.optInt("hidden", 0).coerceAtLeast(0),
        cpu = json.optDouble("cpu", 0.0).takeUnless { it.isNaN() } ?: 0.0,
        memory = json.optLong("memory", 0L).coerceAtLeast(0L),
    )
}

private fun JSONArray?.orEmptyObjects(): List<JSONObject> {
    if (this == null) return emptyList()
    return buildList {
        for (i in 0 until length()) {
            optJSONObject(i)?.let(this::add)
        }
    }
}

private fun formatDeviceBytes(bytes: Long): String {
    val mib = bytes.toDouble() / (1024.0 * 1024.0)
    return if (mib >= 1024.0) "%.1f GiB".format(mib / 1024.0) else "%.1f MiB".format(mib)
}

private enum class DevicesSection { Hosts, Ports, Processes }

/** Hosts, system load, ports, teleport, pane processes (with remote-confirmed kill), and local cleanup shortcut. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DevicesScreen(
    api: Api,
    secret: String?,
    agents: Agents,
    say: (String) -> Unit,
    onOpenCleanup: () -> Unit,
    onClose: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var section by rememberSaveable { mutableStateOf(DevicesSection.Hosts) }
    var refreshTick by remember { mutableIntStateOf(0) }
    var busy by remember { mutableStateOf(false) }
    var hosts by remember { mutableStateOf<List<HostRow>>(emptyList()) }
    var system by remember { mutableStateOf<SystemLoadView?>(null) }
    var ports by remember { mutableStateOf<PortsView?>(null) }
    var procView by remember { mutableStateOf<PaneProcessesView?>(null) }
    var paneInput by rememberSaveable { mutableStateOf(agents.agents.firstOrNull()?.paneId.orEmpty()) }
    var portInput by rememberSaveable { mutableStateOf("") }
    var teleportHost by rememberSaveable { mutableStateOf("") }
    var teleportWorktree by rememberSaveable { mutableStateOf("") }
    var confirmStep by remember { mutableStateOf<ConfirmStep>(ConfirmStep.Idle) }
    val startedText = stringResource(R.string.devices_kill_started)
    val doneText = stringResource(R.string.relay_done)
    val sentText = stringResource(R.string.relay_started)
    var loading by remember { mutableStateOf(true) }
    var loadNote by remember { mutableStateOf<String?>(null) }

    fun runSimple(words: List<String>, onDone: (Relayed.Ran) -> Unit = {}) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                when (val reply = runControl(api, words, secret)) {
                    is Relayed.Ran -> {
                        say(relayedNote(reply) ?: doneText)
                        onDone(reply)
                    }
                    is Relayed.Started -> say(sentText)
                    else -> relayedNote(reply)?.let(say)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                error.message?.let(say)
            } finally {
                busy = false
            }
        }
    }

    fun runConfirm(words: List<String>, ticket: String? = null) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val reply = runControl(api, words, secret, ticket)
                if (reply is Relayed.Started) {
                    confirmStep = ConfirmStep.Idle
                    say(startedText)
                    refreshTick++
                } else {
                    val (next, note) = nextConfirmStep(words, reply)
                    confirmStep = next
                    note?.let(say)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                error.message?.let(say)
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(section, refreshTick) {
        loading = true
        loadNote = null
        suspend fun load(words: List<String>): Relayed.Ran? {
            val reply = runControl(api, words, secret)
            if (reply !is Relayed.Ran) relayedNote(reply)?.let { loadNote = it }
            return reply as? Relayed.Ran
        }
        try {
            when (section) {
                DevicesSection.Hosts -> {
                    val h = load(listOf("host", "list"))
                    if (h != null) h.list?.let { hosts = parseHosts(it) }
                    val s = load(listOf("system"))
                    if (s != null) system = parseSystem(s.output)
                }
                DevicesSection.Ports -> {
                    val p = load(listOf("ports", "list"))
                    if (p != null) ports = parsePorts(p.output)
                }
                DevicesSection.Processes -> {
                    val args = processesListArgs(paneInput)
                    if (args != null) {
                        val r = load(args)
                        if (r != null) procView = parseProcesses(r.output)
                    }
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            loadNote = error.message
            error.message?.let(say)
        } finally {
            loading = false
        }
    }

    val quickPanes = remember(agents) {
        agents.agents.map { it.paneId }.distinct().take(6)
    }

    BackHandler(onBack = onClose)
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onClose) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.back))
            }
            Text(
                stringResource(R.string.devices_hosts_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = { refreshTick++ }) {
                Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh))
            }
        }

        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf(
                DevicesSection.Hosts to R.string.devices_tab_hosts,
                DevicesSection.Ports to R.string.devices_tab_ports,
                DevicesSection.Processes to R.string.devices_tab_processes,
            ).forEach { (item, label) ->
                GlassChip(stringResource(label), { section = item }, selected = section == item)
            }
        }

        LoadStatus(loading, loadNote)

        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (section) {
                DevicesSection.Hosts -> {
                    item {
                        DevicesCard(stringResource(R.string.devices_system_load)) {
                            val load = system
                            if (load == null) {
                                Text(emptyListText(loading), color = Palette.muted)
                            } else {
                                load.host.takeIf { it.isNotBlank() }?.let {
                                    Text(it, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
                                }
                                val parts = buildList {
                                    load.cpuPercent?.let { add("CPU %.1f%%".format(it)) }
                                    if (load.memoryUsed != null && load.memoryTotal != null) {
                                        add("${formatDeviceBytes(load.memoryUsed)} / ${formatDeviceBytes(load.memoryTotal)}")
                                    }
                                    if (load.load.isNotEmpty()) {
                                        add("load ${load.load.joinToString(" ") { "%.2f".format(it) }}")
                                    }
                                }
                                if (parts.isNotEmpty()) {
                                    Text(parts.joinToString(" · "), style = MaterialTheme.typography.bodySmall, color = Palette.text)
                                }
                                load.note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
                            }
                        }
                    }
                    item {
                        DevicesCard(stringResource(R.string.devices_tab_hosts)) {
                            if (hosts.isEmpty()) {
                                Text(emptyListText(loading), color = Palette.muted)
                            } else {
                                hosts.forEach { host ->
                                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                        Column(Modifier.weight(1f)) {
                                            Text(host.label, fontWeight = if (host.selected) FontWeight.Bold else FontWeight.Normal)
                                            Text("${host.id} · ${host.status}", style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                                        }
                                        if (!host.selected) {
                                            TextButton(
                                                onClick = {
                                                    hostSelectArgs(host.id)?.let { args ->
                                                        runSimple(args) { refreshTick++ }
                                                    }
                                                },
                                                enabled = !busy,
                                            ) { Text(stringResource(R.string.devices_select)) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    item {
                        DevicesCard(stringResource(R.string.devices_teleport)) {
                            OutlinedTextField(
                                value = teleportHost,
                                onValueChange = { teleportHost = it },
                                label = { Text(stringResource(R.string.devices_teleport_host_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                value = teleportWorktree,
                                onValueChange = { teleportWorktree = it },
                                label = { Text(stringResource(R.string.devices_teleport_worktree_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Text(stringResource(R.string.devices_pc_confirm_note), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            OutlinedButton(
                                onClick = { teleportArgs(teleportHost, teleportWorktree)?.let { runSimple(it) } },
                                enabled = !busy && teleportArgs(teleportHost, teleportWorktree) != null,
                            ) { Text(stringResource(R.string.devices_teleport)) }
                        }
                    }
                    item {
                        DevicesCard(stringResource(R.string.cleanup_title)) {
                            Text(stringResource(R.string.devices_cleanup_local_note), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            OutlinedButton(onClick = onOpenCleanup) { Text(stringResource(R.string.cleanup_title)) }
                        }
                    }
                }
                DevicesSection.Ports -> {
                    item {
                        DevicesCard(stringResource(R.string.devices_forward_port)) {
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                                OutlinedTextField(
                                    value = portInput,
                                    onValueChange = { portInput = it.filter { ch -> ch.isDigit() }.take(5) },
                                    label = { Text(stringResource(R.string.port_hint)) },
                                    singleLine = true,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                                    modifier = Modifier.weight(1f),
                                )
                                Button(
                                    onClick = { portInput.toIntOrNull()?.let(::portForwardArgs)?.let { runSimple(it) } },
                                    enabled = !busy && portInput.toIntOrNull()?.let { it in 1..65535 } == true,
                                ) { Text(stringResource(R.string.devices_forward)) }
                            }
                            Text(stringResource(R.string.devices_pc_confirm_note), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                    }
                    val view = ports
                    if (view == null || (view.listening.isEmpty() && view.forwards.isEmpty())) {
                        item {
                            DevicesCard(stringResource(R.string.devices_tab_ports)) {
                                Text(view?.note ?: if (loading) emptyListText(true) else stringResource(R.string.ports_none), color = Palette.muted)
                            }
                        }
                    } else {
                        if (view.listening.isNotEmpty()) {
                            item { Text(stringResource(R.string.devices_listening), style = MaterialTheme.typography.labelMedium, color = Palette.muted) }
                            items(withUniqueKeys(view.listening) { "l_${it.port}_${it.bind}" }, key = { it.first }) { (_, row) ->
                                DevicesCard(row.bind) {
                                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                        Text(row.process ?: row.localUrl.orEmpty(), modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        TextButton(onClick = { portOpenArgs(row.port)?.let { runSimple(it) } }, enabled = !busy) {
                                            Text(stringResource(R.string.devices_open))
                                        }
                                        TextButton(onClick = { portForwardArgs(row.port)?.let { runSimple(it) } }, enabled = !busy) {
                                            Text(stringResource(R.string.devices_forward))
                                        }
                                    }
                                }
                            }
                        }
                        if (view.forwards.isNotEmpty()) {
                            item { Text(stringResource(R.string.devices_forwards), style = MaterialTheme.typography.labelMedium, color = Palette.muted) }
                            items(withUniqueKeys(view.forwards) { "f_${it.host}_${it.port}" }, key = { it.first }) { (_, row) ->
                                DevicesCard("${row.host}:${row.port}") {
                                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                        Text(listOfNotNull(row.state, row.localUrl, row.reason).joinToString(" · "), modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                                        TextButton(onClick = { portUnforwardArgs(row.port)?.let { args -> runSimple(args) { refreshTick++ } } }, enabled = !busy) {
                                            Text(stringResource(R.string.devices_stop_forward))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                DevicesSection.Processes -> {
                    item {
                        DevicesCard(stringResource(R.string.devices_tab_processes)) {
                            if (quickPanes.isNotEmpty()) {
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    quickPanes.forEach { pane ->
                                        GlassChip(pane, { paneInput = pane; refreshTick++ }, selected = paneInput == pane)
                                    }
                                }
                            }
                            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                                OutlinedTextField(
                                    value = paneInput,
                                    onValueChange = { paneInput = it },
                                    label = { Text(stringResource(R.string.devices_pane_hint)) },
                                    singleLine = true,
                                    modifier = Modifier.weight(1f),
                                )
                                Button(
                                    onClick = { refreshTick++ },
                                    enabled = !busy && processesListArgs(paneInput) != null,
                                ) { Text(stringResource(R.string.devices_load_processes)) }
                            }
                        }
                    }
                    val list = procView
                    if (list == null || list.processes.isEmpty()) {
                        item {
                            DevicesCard(stringResource(R.string.devices_tab_processes)) {
                                Text(emptyListText(loading), color = Palette.muted)
                            }
                        }
                    } else {
                        item {
                            val count = stringResource(R.string.devices_proc_count, list.processes.size + list.hidden)
                            Text(
                                "${list.pane} · $count · ${"%.1f%%".format(list.cpu)} CPU · ${formatDeviceBytes(list.memory)}",
                                style = MaterialTheme.typography.bodySmall,
                                color = Palette.muted,
                            )
                        }
                        items(withUniqueKeys(list.processes) { "p_${it.pid}" }, key = { it.first }) { (_, row) ->
                            DevicesCard("${if (row.foreground) "*" else ""}${row.name} (${row.pid})") {
                                val cpuText = row.cpu?.let { "%.1f%%".format(it) } ?: "–"
                                Text("$cpuText · ${formatDeviceBytes(row.memory)}", style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                                if (row.command.isNotBlank() && row.command != row.name) {
                                    Text(
                                        row.command,
                                        style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                                        maxLines = 2,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                if (row.depth > 0) {
                                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                                        TextButton(
                                            onClick = {
                                                processKillArgs(list.pane, row.pid)?.let { runConfirm(it) }
                                            },
                                            enabled = !busy,
                                            colors = ButtonDefaults.textButtonColors(contentColor = Palette.bad),
                                        ) { Text(stringResource(R.string.devices_kill)) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            item { Spacer(Modifier.size(64.dp)) }
        }
    }

    RemoteConfirmDialog(
        step = confirmStep,
        busy = busy,
        onConfirm = { ask -> runConfirm(ask.words, ask.confirm.ticket) },
        onReask = { reask -> runConfirm(reask.words) },
        onDismiss = { confirmStep = ConfirmStep.Idle },
    )
}

@Composable
private fun DevicesCard(title: String, content: @Composable () -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = Palette.raised,
        shape = RoundedCornerShape(14.dp),
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = Palette.text)
            content()
        }
    }
}
