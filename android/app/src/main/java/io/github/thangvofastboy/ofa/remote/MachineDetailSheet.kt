package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import java.util.Locale

private sealed interface ProcessState {
    data object Loading : ProcessState
    data class Ready(val list: ProcessList) : ProcessState
    data object Unsupported : ProcessState
    data object Failed : ProcessState
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MachineDetailSheet(
    machine: MachineTelemetry,
    onOpenControl: () -> Unit,
    onOpenCleanup: () -> Unit = {},
    onDismiss: () -> Unit,
    onWoken: () -> Unit,
) {
    val server = machine.server
    val api = remember(server) { ApiPool.get(server) }
    val cached = remember(server.origin) { ApiPool.cached(server.origin) }
    var processState by remember(server.origin) {
        mutableStateOf<ProcessState>(
            cached?.processes?.let { ProcessState.Ready(it) } ?: ProcessState.Loading,
        )
    }
    var ports by remember(server.origin) { mutableStateOf<Ports?>(null) }
    var portsPrivateNote by remember(server.origin) { mutableStateOf(false) }
    var reloadNonce by remember { mutableIntStateOf(0) }

    LaunchedEffect(api, machine.link, reloadNonce) {
        if (machine.link != MachineLink.Online) return@LaunchedEffect
        if (processState !is ProcessState.Ready) processState = ProcessState.Loading
        coroutineScope {
            val procJob = async {
                try {
                    val list = api.processes()
                    ApiPool.update(origin = server.origin, processes = list, rttMs = api.lastRttMs)
                    ProcessState.Ready(list)
                } catch (c: CancellationException) {
                    throw c
                } catch (e: ApiError) {
                    if (e.status == 404) ProcessState.Unsupported else ProcessState.Failed
                } catch (_: Exception) {
                    ProcessState.Failed
                }
            }
            val portsJob = async {
                try {
                    portsPrivateNote = false
                    api.ports(secret = null)
                } catch (c: CancellationException) {
                    throw c
                } catch (e: ApiError) {
                    if (e.status == 403) portsPrivateNote = true
                    null
                } catch (_: Exception) {
                    null
                }
            }
            processState = procJob.await()
            ports = portsJob.await()
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = Popup.sheetColor,
        shape = Popup.sheetShape,
    ) {
        LazyColumn(
            Modifier.navigationBarsPadding(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item(key = "header") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(server.label, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            listOfNotNull(server.origin.removePrefix("http://"), machine.rttMs?.let { "${it} ms" }).joinToString(" · "),
                            style = MaterialTheme.typography.labelSmall,
                            fontFamily = FontFamily.Monospace,
                            color = Palette.muted,
                        )
                    }
                    IconButton(onClick = { reloadNonce++ }) {
                        Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh), tint = FeatureHue.Monitor.color)
                    }
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Rounded.Close, stringResource(R.string.close), tint = Palette.muted)
                    }
                }
            }

            item(key = "actions") {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        onClick = { onDismiss(); onOpenControl() },
                        shape = RoundedCornerShape(12.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.AutoMirrored.Rounded.OpenInNew, null, Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(stringResource(R.string.machine_open_control), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    if (machine.link == MachineLink.Online) {
                        OutlinedButton(
                            onClick = { onDismiss(); onOpenCleanup() },
                            shape = RoundedCornerShape(12.dp),
                        ) {
                            Icon(Icons.Rounded.CleaningServices, null, Modifier.size(16.dp), tint = FeatureHue.Cleanup.color)
                            Spacer(Modifier.width(6.dp))
                            Text(stringResource(R.string.cleanup_ask), color = Palette.accent, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
                if (machine.link == MachineLink.Offline && canWake(server)) {
                    Spacer(Modifier.height(8.dp))
                    WakeAction(server, woken = onWoken)
                }
            }

            machine.health?.let { health ->
                item(key = "telemetry") {
                    HudCard(accentEdge = FeatureHue.Monitor.color) {
                        SectionHeader(stringResource(R.string.hub_telemetry_title), hue = FeatureHue.Monitor.color)
                        Spacer(Modifier.height(10.dp))
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            HudMetricBar(
                                stringResource(R.string.health_cpu),
                                health.cpu?.let { "${it.toInt()}%" } ?: "—",
                                health.cpu?.div(100.0)?.toFloat(),
                                level(health.cpu, health.warn.cpu),
                                Modifier.weight(1f),
                            )
                            val ramLabel = if (health.memoryUsed != null && health.memoryTotal != null && health.memoryTotal > 0) {
                                "${gigabytes(health.memoryUsed)}/${gigabytes(health.memoryTotal)}G"
                            } else "—"
                            HudMetricBar(
                                stringResource(R.string.health_ram),
                                ramLabel,
                                health.memoryPercent?.div(100.0)?.toFloat(),
                                level(health.memoryPercent, health.warn.memory),
                                Modifier.weight(1f),
                            )
                            HudMetricBar(
                                stringResource(R.string.health_disk),
                                health.diskPercent?.let { "${it.toInt()}%" } ?: "—",
                                health.diskPercent?.div(100.0)?.toFloat(),
                                level(health.diskPercent, health.warn.disk),
                                Modifier.weight(1f),
                            )
                        }
                        if (machine.cpuHistory.size >= 2) {
                            Spacer(Modifier.height(10.dp))
                            Text("CPU %", style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                            Spacer(Modifier.height(4.dp))
                            Sparkline(machine.cpuHistory, Palette.accent)
                        }
                        if (machine.ramHistory.size >= 2) {
                            Spacer(Modifier.height(8.dp))
                            Text("RAM %", style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                            Spacer(Modifier.height(4.dp))
                            Sparkline(machine.ramHistory, Palette.good)
                        }
                        Spacer(Modifier.height(10.dp))
                        val specs = buildList {
                            health.cores?.let { add("${it} cores") }
                            health.load?.takeIf { it.isNotEmpty() }?.let { load ->
                                add("load " + load.joinToString(" / ") { String.format(Locale.US, "%.2f", it) })
                            }
                            health.uptimeSec?.let { add("up ${formatUptime(it)}") }
                            if (health.diskAvailable != null && health.diskTotal != null && health.diskTotal > 0) {
                                add("${gigabytes(health.diskAvailable)}/${gigabytes(health.diskTotal)} GB free")
                            }
                        }
                        if (specs.isNotEmpty()) {
                            Text(
                                specs.joinToString(" · "),
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.muted,
                            )
                        }
                    }
                }
            }

            if (machine.link == MachineLink.Online) {
                item(key = "procs_header") {
                    SectionHeader(
                        stringResource(R.string.machine_processes),
                        hue = FeatureHue.Monitor.color,
                        trailing = (processState as? ProcessState.Ready)?.let { ready ->
                            {
                                Text(
                                    "${ready.list.total} total",
                                    style = MaterialTheme.typography.labelSmall,
                                    fontFamily = FontFamily.Monospace,
                                    color = Palette.muted,
                                )
                            }
                        },
                    )
                }
                when (val ps = processState) {
                    ProcessState.Loading -> item(key = "procs_loading") {
                        Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = Palette.accent)
                        }
                    }
                    ProcessState.Unsupported -> item(key = "procs_old") {
                        Text(stringResource(R.string.needs_update), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                    ProcessState.Failed -> item(key = "procs_err") {
                        Text(stringResource(R.string.machine_processes_failed), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                    is ProcessState.Ready -> {
                        if (ps.list.processes.isEmpty()) {
                            item(key = "procs_empty") {
                                Text(stringResource(R.string.machine_processes_none), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            }
                        } else {
                            items(ps.list.processes, key = { it.pid }) { proc ->
                                Row(
                                    Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(10.dp))
                                        .background(Palette.surfaceContainerLow)
                                        .padding(horizontal = 10.dp, vertical = 8.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Column(Modifier.weight(1f)) {
                                        Text(proc.name, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        Text("PID ${proc.pid}", style = MaterialTheme.typography.labelSmall, fontFamily = FontFamily.Monospace, color = Palette.muted)
                                    }
                                    Text(
                                        String.format(Locale.US, "%.1f%%", proc.cpu),
                                        style = MaterialTheme.typography.labelMedium,
                                        fontFamily = FontFamily.Monospace,
                                        color = if (proc.cpu >= 50.0) Palette.warn else Palette.accent,
                                        modifier = Modifier.width(60.dp),
                                    )
                                    Text(
                                        formatMemory(proc.memory),
                                        style = MaterialTheme.typography.labelMedium,
                                        fontFamily = FontFamily.Monospace,
                                        color = Palette.text,
                                    )
                                }
                            }
                        }
                    }
                }

                val activePorts = ports?.ports.orEmpty()
                if (activePorts.isNotEmpty() || portsPrivateNote) {
                    item(key = "ports_header") {
                        HorizontalDivider(color = Palette.outlineVariant)
                        Spacer(Modifier.height(6.dp))
                        SectionHeader(stringResource(R.string.machine_ports), hue = FeatureHue.Monitor.color)
                    }
                    if (portsPrivateNote) {
                        item(key = "ports_locked") {
                            Text(stringResource(R.string.machine_ports_locked), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                    } else {
                        items(activePorts, key = { it.port }) { p ->
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(Palette.surfaceContainerLow)
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                StatusPill(":${p.port}", Palette.accent)
                                Spacer(Modifier.width(10.dp))
                                Text(p.process.ifEmpty { "—" }, style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                p.workspace?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                            }
                        }
                    }
                }
            }
            item(key = "bottom_pad") { Spacer(Modifier.height(14.dp)) }
        }
    }
}
