package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Insights
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MonitorTab(
    machines: List<MachineTelemetry>,
    refreshing: Boolean,
    onRefresh: () -> Unit,
    onAddComputer: () -> Unit,
    onOpenComputer: (Server) -> Unit,
    onInspectComputer: (MachineTelemetry) -> Unit,
    onOpenCleanup: (Server) -> Unit = {},
    onRenameComputer: (Server) -> Unit,
    onRemoveComputer: (Server) -> Unit,
    onRetryRefused: (Server) -> Unit,
    onWoken: () -> Unit,
    onOpenAgents: () -> Unit = {},
    onQuickDispatch: (String?) -> Unit = {},
) {
    val summary = remember(machines) { summarizeFleet(machines) }

    PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = onRefresh,
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            contentPadding = readablePadding(horizontal = 12.dp, top = 8.dp, bottom = 12.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(UiPrefs.density.listGapDp.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            if (machines.isEmpty()) {
                item(key = "empty") { EmptySystemCard(onAddComputer) }
            } else {
                item(key = "summary") { SystemSummaryCard(summary) }
                if (summary.online > 0) {
                    item(key = "flow_charts") {
                        FleetProgressFlowCard(
                            machines = machines,
                            summary = summary,
                            onOpenAgents = onOpenAgents,
                            onDispatch = onQuickDispatch,
                        )
                    }
                }
                item(key = "header") {
                    SectionHeader(
                        stringResource(R.string.servers_title),
                        hue = FeatureHue.Monitor.color,
                        trailing = {
                            Text(
                                "${summary.online}/${summary.total}",
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.accent,
                            )
                        },
                    )
                }
                items(machines, key = { it.server.origin }) { machine ->
                    MachineMonitorCard(
                        machine = machine,
                        onOpen = { onOpenComputer(machine.server) },
                        onInspect = { onInspectComputer(machine) },
                        onCleanup = { onOpenCleanup(machine.server) },
                        onRename = { onRenameComputer(machine.server) },
                        onRemove = { onRemoveComputer(machine.server) },
                        onRetryRefused = { onRetryRefused(machine.server) },
                        onWoken = onWoken,
                        onDispatch = { onQuickDispatch(machine.server.origin) },
                    )
                }
            }
        }
    }
}

@Composable
private fun EmptySystemCard(onAddComputer: () -> Unit) {
    HudCard(accentEdge = FeatureHue.Monitor.color) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier
                    .size(46.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(Palette.accentSoft),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Computer, null, tint = FeatureHue.Monitor.color)
            }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.hub_empty_title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(2.dp))
                Text(stringResource(R.string.hub_empty_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        }
        Spacer(Modifier.height(14.dp))
        Button(
            onClick = onAddComputer,
            shape = RoundedCornerShape(14.dp),
            colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
            modifier = Modifier.fillMaxWidth().height(46.dp),
        ) {
            Icon(Icons.Rounded.Add, null, Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.add_server), fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
private fun SystemSummaryCard(summary: SystemSummary) {
    val edge = when {
        summary.blocked > 0 -> Palette.bad
        summary.hotMachines > 0 || summary.waitingProposals > 0 -> Palette.warn
        else -> Palette.accent
    }
    HudCard(accentEdge = edge) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.hub_telemetry_title).uppercase(),
                style = MaterialTheme.typography.labelSmall,
                letterSpacing = 1.sp,
                fontWeight = FontWeight.Bold,
                color = Palette.muted,
                modifier = Modifier.weight(1f),
            )
            StatusPill(
                text = "${summary.online}/${summary.total} ${stringResource(R.string.hub_nodes_online)}",
                color = if (summary.online > 0) Palette.good else Palette.muted,
                dot = true,
            )
        }
        Spacer(Modifier.height(12.dp))
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            HudStat(stringResource(R.string.working), "${summary.working}", if (summary.working > 0) Palette.good else Palette.text, Modifier.weight(1f))
            Box(Modifier.width(1.dp).height(26.dp).background(Palette.outlineVariant))
            HudStat(stringResource(R.string.blocked), "${summary.blocked}", if (summary.blocked > 0) Palette.bad else Palette.text, Modifier.weight(1f))
            Box(Modifier.width(1.dp).height(26.dp).background(Palette.outlineVariant))
            HudStat(stringResource(R.string.waiting), "${summary.waitingProposals}", if (summary.waitingProposals > 0) Palette.warn else Palette.text, Modifier.weight(1f))
        }
        if (summary.hotMachines > 0) {
            Spacer(Modifier.height(10.dp))
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(Palette.warn.copy(alpha = 0.12f))
                    .padding(horizontal = 10.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Warning, null, Modifier.size(16.dp), tint = Palette.warn)
                Spacer(Modifier.width(8.dp))
                Text(
                    stringResource(R.string.hub_hot_machines, summary.hotMachines),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.warn,
                )
            }
        }
    }
}

@Composable
private fun HudStat(label: String, value: String, tone: androidx.compose.ui.graphics.Color, modifier: Modifier = Modifier) {
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            value,
            style = MaterialTheme.typography.titleLarge,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.Bold,
            color = tone,
        )
        Spacer(Modifier.height(1.dp))
        Text(label, style = MaterialTheme.typography.labelSmall, fontSize = 10.sp, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun FleetProgressFlowCard(
    machines: List<MachineTelemetry>,
    summary: SystemSummary,
    onOpenAgents: () -> Unit,
    onDispatch: (String?) -> Unit,
) {
    val loads = remember(machines) { machineLoads(machines) }
    val mix = remember(loads) {
        loads.fold(AgentMix()) { acc, item -> acc + item.mix }
    }
    val flow = remember(mix, summary.waitingProposals) { agentFlow(mix, summary.waitingProposals) }
    val workingPct = remember(mix) { percentOf(mix.working + mix.done, mix.total) }
    val segments = listOf(
        ChartSegment(stringResource(R.string.working), mix.working, Palette.good),
        ChartSegment(stringResource(R.string.blocked), mix.blocked, Palette.bad),
        ChartSegment(stringResource(R.string.linear_state_done), mix.done, Palette.accent),
        ChartSegment(stringResource(R.string.group_idle), mix.idle, Palette.line),
    )
    val flowNodes = flow.map { sc ->
        when (sc.stage) {
            FlowStage.Queued -> FlowNode("queued", stringResource(R.string.flow_queued), sc.count, Palette.warn, sc.count > 0)
            FlowStage.Running -> FlowNode("running", stringResource(R.string.working), sc.count, Palette.good, sc.count > 0)
            FlowStage.Blocked -> FlowNode("blocked", stringResource(R.string.blocked), sc.count, Palette.bad, sc.count > 0)
            FlowStage.Done -> FlowNode("done", stringResource(R.string.linear_state_done), sc.count, Palette.accent, sc.count > 0)
        }
    }

    HudCard(accentEdge = FeatureHue.Tasks.color) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.charts_work_flow_title).uppercase(),
                style = MaterialTheme.typography.labelSmall,
                letterSpacing = 1.sp,
                fontWeight = FontWeight.Bold,
                color = Palette.muted,
                modifier = Modifier.weight(1f),
            )
            GlassChip(
                stringResource(R.string.dispatch_quick_action),
                onClick = { onDispatch(null) },
                leading = { Icon(Icons.Rounded.RocketLaunch, null, Modifier.size(14.dp), tint = FeatureHue.Tasks.color) },
            )
        }
        Spacer(Modifier.height(10.dp))
        WorkFlowDiagram(
            nodes = flowNodes,
            onSelect = { onOpenAgents() },
        )
        if (mix.total > 0) {
            Spacer(Modifier.height(12.dp))
            ProgressDonutChart(
                segments = segments,
                centerValue = "$workingPct%",
                centerLabel = "${mix.total} ${stringResource(R.string.tab_agents).lowercase()}",
            )
        }
        if (loads.isNotEmpty()) {
            Spacer(Modifier.height(12.dp))
            Text(
                stringResource(R.string.charts_machine_workload),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
                letterSpacing = 0.5.sp,
            )
            Spacer(Modifier.height(6.dp))
            MachineWorkloadChart(
                loads = loads,
                onSelectMachine = { origin -> onDispatch(origin) },
            )
        }
        val otherLabel = stringResource(R.string.reports_runtime_other)
        val fleetRuntimes = remember(machines, otherLabel) {
            val allAgents = machines.filter { it.link == MachineLink.Online }.flatMap { it.agents?.agents.orEmpty() }
            runtimeBreakdown(allAgents, otherLabel)
        }
        if (fleetRuntimes.isNotEmpty()) {
            Spacer(Modifier.height(12.dp))
            Text(
                stringResource(R.string.reports_runtime_breakdown),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
                letterSpacing = 0.5.sp,
            )
            Spacer(Modifier.height(6.dp))
            RuntimeBreakdownChart(fleetRuntimes)
        }
    }
}

@Composable
private fun MachineMonitorCard(
    machine: MachineTelemetry,
    onOpen: () -> Unit,
    onInspect: () -> Unit,
    onCleanup: () -> Unit = {},
    onRename: () -> Unit,
    onRemove: () -> Unit,
    onRetryRefused: () -> Unit,
    onWoken: () -> Unit,
    onDispatch: () -> Unit,
) {
    val server = machine.server
    val host = remember(server) { parseTarget(server.origin)?.host.orEmpty() }
    val tailnet = remember(host) { onTailnet(host) }
    val statusTone = when (machine.link) {
        MachineLink.Online -> if (machine.health != null && isHot(machine.health)) Palette.warn else Palette.good
        MachineLink.Checking -> Palette.accent
        MachineLink.Offline, MachineLink.Refused -> Palette.bad
    }

    HudCard(accentEdge = statusTone, onClick = onOpen) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Dot(statusTone)
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        server.label,
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (tailnet) StatusPill("TS", Palette.good)
                    machine.rttMs?.takeIf { machine.link == MachineLink.Online }?.let {
                        StatusPill("${it}ms", Palette.accent)
                    }
                }
                Spacer(Modifier.height(2.dp))
                Text(
                    server.origin.removePrefix("http://"),
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    color = Palette.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (machine.link == MachineLink.Online) {
                IconButton(onClick = onDispatch, modifier = Modifier.size(48.dp)) {
                    Icon(Icons.Rounded.RocketLaunch, stringResource(R.string.dispatch_quick_action), Modifier.size(18.dp), tint = FeatureHue.Tasks.color)
                }
            }
            IconButton(onClick = onInspect, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.Insights, stringResource(R.string.machine_details), Modifier.size(18.dp), tint = FeatureHue.Monitor.color)
            }
            IconButton(onClick = onRename, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.Edit, stringResource(R.string.rename), Modifier.size(18.dp), tint = Palette.muted)
            }
            IconButton(onClick = onRemove, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.DeleteOutline, stringResource(R.string.remove), Modifier.size(18.dp), tint = Palette.muted)
            }
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = Palette.muted)
        }

        when (machine.link) {
            MachineLink.Checking -> {
                Spacer(Modifier.height(10.dp))
                Text(stringResource(R.string.hub_probing), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
            MachineLink.Refused -> {
                Spacer(Modifier.height(10.dp))
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.CloudOff, null, Modifier.size(16.dp), tint = Palette.bad)
                    Spacer(Modifier.width(8.dp))
                    Text(
                        stringResource(R.string.fleet_refused, server.label),
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.warn,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(onClick = onRetryRefused) { Text(stringResource(R.string.fleet_retry)) }
                }
            }
            MachineLink.Offline -> {
                Spacer(Modifier.height(10.dp))
                Text(stringResource(R.string.computer_offline), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                if (canWake(server)) {
                    Spacer(Modifier.height(8.dp))
                    WakeAction(server, woken = onWoken)
                }
            }
            MachineLink.Online -> {
                val health = machine.health
                if (health != null) {
                    Spacer(Modifier.height(12.dp))
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        val cpu = health.cpu
                        HudMetricBar(
                            label = stringResource(R.string.health_cpu),
                            value = cpu?.let { "${it.toInt()}%" } ?: "—",
                            fraction = cpu?.div(100.0)?.toFloat(),
                            level = level(cpu, health.warn.cpu),
                            modifier = Modifier.weight(1f),
                        )
                        val ramPct = health.memoryPercent
                        val ramLabel = if (health.memoryUsed != null && health.memoryTotal != null && health.memoryTotal > 0) {
                            "${gigabytes(health.memoryUsed)}/${gigabytes(health.memoryTotal)}G"
                        } else "—"
                        HudMetricBar(
                            label = stringResource(R.string.health_ram),
                            value = ramLabel,
                            fraction = ramPct?.div(100.0)?.toFloat(),
                            level = level(ramPct, health.warn.memory),
                            modifier = Modifier.weight(1f),
                        )
                        val diskPct = health.diskPercent
                        HudMetricBar(
                            label = stringResource(R.string.health_disk),
                            value = diskPct?.let { "${it.toInt()}%" } ?: "—",
                            fraction = diskPct?.div(100.0)?.toFloat(),
                            level = level(diskPct, health.warn.disk),
                            modifier = Modifier.weight(1f),
                        )
                    }
                    if (UiPrefs.showSparklines && machine.cpuHistory.size >= 2) {
                        Spacer(Modifier.height(10.dp))
                        Sparkline(samples = machine.cpuHistory, color = Palette.accent)
                    }
                }
                val running = machine.agents?.agents?.count { it.status == "working" } ?: 0
                val blocked = machine.agents?.agents?.count { it.status == "blocked" } ?: 0
                val waiting = machine.overview?.waiting ?: machine.queue.size
                val meta = buildList {
                    health?.cores?.let { add("${it}c") }
                    health?.uptimeSec?.let { add("up ${formatUptime(it)}") }
                    add("$running ${stringResource(R.string.working).lowercase()}")
                    if (blocked > 0) add("$blocked ${stringResource(R.string.blocked).lowercase()}")
                    if (waiting > 0) add("$waiting ${stringResource(R.string.waiting).lowercase()}")
                }
                if (meta.isNotEmpty()) {
                    Spacer(Modifier.height(8.dp))
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            meta.joinToString(" · "),
                            style = MaterialTheme.typography.labelSmall,
                            fontFamily = FontFamily.Monospace,
                            color = Palette.muted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Row(
                            Modifier
                                .clip(RoundedCornerShape(6.dp))
                                .clickable(onClick = onCleanup)
                                .padding(horizontal = 6.dp, vertical = 2.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(Icons.Rounded.CleaningServices, null, Modifier.size(12.dp), tint = FeatureHue.Cleanup.color)
                            Spacer(Modifier.width(4.dp))
                            Text(stringResource(R.string.cleanup_short), style = MaterialTheme.typography.labelSmall, color = Palette.accent)
                        }
                        Spacer(Modifier.width(4.dp))
                        Text(
                            stringResource(R.string.machine_details),
                            style = MaterialTheme.typography.labelSmall,
                            color = Palette.accent,
                            modifier = Modifier.clip(RoundedCornerShape(6.dp)).clickable(onClick = onInspect).padding(horizontal = 6.dp, vertical = 2.dp),
                        )
                    }
                }
            }
        }
    }
}
