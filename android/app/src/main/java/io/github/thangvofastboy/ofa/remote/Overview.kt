package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Difference
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Timeline
import androidx.compose.ui.graphics.vector.ImageVector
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay

/** What the overview's actions ask of Home, which owns the API and the dialogs. */
class OverviewActions(
    val refreshUsage: () -> Unit,
    val switchProfile: (String) -> Unit,
    val stop: () -> Unit,
    val approve: (Proposal) -> Unit,
    val reject: (Proposal) -> Unit,
    val openBrowser: () -> Unit = {},
    val openChanges: () -> Unit = {},
    val openSwitcher: () -> Unit = {},
    val newAgent: () -> Unit = {},
    val openTerminal: () -> Unit = {},
    val openChatTab: () -> Unit = {},
    val openAgents: () -> Unit = {},
    val assignTask: () -> Unit = {},
    val openCleanup: () -> Unit = {},
    val openPcControl: () -> Unit = {},
    val openDevLoop: (DevLoopSection) -> Unit = {},
    val pullClipboard: () -> Unit = {},
    val pushClipboard: () -> Unit = {},
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OverviewTab(
    overview: Overview?,
    agents: Agents,
    queue: List<Proposal>,
    offline: String?,
    refreshing: Boolean,
    actions: OverviewActions,
    api: Api,
    /** The terminal's secret key, which a check's log needs as the terminal does. */
    secret: String? = null,
    /** Wakes the computer while it cannot be reached; null when it has no way to be woken. */
    wakeBar: (@Composable () -> Unit)? = null,
    retry: (() -> Unit)? = null,
    // A provider, so a new sample recomposes only the health card.
    liveHealth: () -> HealthReading? = { null },
    hiddenTabs: Set<ComputerTab> = Prefs.hiddenTabs,
) {
    val hasLiveHealth by remember(liveHealth) { derivedStateOf { liveHealth() != null } }
    val polledHealth = rememberHealth(api, online = offline == null && !hasLiveHealth)
    val pickOnPhone = overview?.phoneCleanup == CleanupSetting.ConfirmOnPhone
    // The ask, which leaves the picking to the computer, only where the phone may not pick.
    val cleanup = rememberCleanupAsk(api, overview?.cleanupRequest == true && !pickOnPhone)
    val pullRequest = rememberPullRequest(api, online = offline == null)
    val working = agents.workspaces.count { it.status == "working" }
    val blocked = agents.workspaces.count { it.status == "blocked" }
    val count = overview?.waiting ?: queue.size

    PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = actions.refreshUsage,
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            contentPadding = readablePadding(horizontal = 12.dp, top = 8.dp, bottom = 8.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(UiPrefs.density.listGapDp.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            offline?.let { item { Banner(it, retry = retry) } }
            wakeBar?.let { item { it() } }

            // Proposals waiting for approval always stay prominent above customizable cards.
            if (queue.isNotEmpty()) {
                item {
                    Text(
                        stringResource(R.string.tab_queue).uppercase(),
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Bold,
                        color = Palette.muted,
                        modifier = Modifier.padding(start = 2.dp, top = 2.dp),
                    )
                }
                if (overview?.approve != true) item { Banner(stringResource(R.string.approve_off)) }
                items(queue, key = { it.id }) { ProposalCard(it, overview?.approve == true, actions.approve, actions.reject) }
            }

            val hidden = UiPrefs.hiddenCards
            UiPrefs.cardOrder.filterNot { it in hidden }.forEach { card ->
                when (card) {
                    OverviewCard.Summary -> item(key = "card_summary") {
                        HudCard(accentEdge = Palette.accent) {
                            Row(
                                Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    overview?.company ?: stringResource(R.string.company),
                                    style = MaterialTheme.typography.titleMedium,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f, fill = false),
                                )
                                overview?.mode?.let { mode ->
                                    Box(
                                        Modifier
                                            .clip(RoundedCornerShape(50))
                                            .background(Palette.accentSoft)
                                            .padding(horizontal = 10.dp, vertical = 3.dp),
                                    ) {
                                        Text(
                                            mode,
                                            fontSize = 11.sp,
                                            fontWeight = FontWeight.SemiBold,
                                            color = Palette.accent,
                                        )
                                    }
                                }
                            }

                            Spacer(Modifier.height(10.dp))

                            Row(
                                Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceEvenly,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                CompactStat(stringResource(R.string.waiting), "$count", if (count > 0) Palette.warn else Palette.text, Modifier.weight(1f))
                                Box(Modifier.width(1.dp).height(24.dp).background(Palette.outlineVariant))
                                CompactStat(stringResource(R.string.working), "$working", if (working > 0) Palette.good else Palette.text, Modifier.weight(1f))
                                Box(Modifier.width(1.dp).height(24.dp).background(Palette.outlineVariant))
                                CompactStat(stringResource(R.string.blocked), "$blocked", if (blocked > 0) Palette.bad else Palette.text, Modifier.weight(1f))
                            }

                            if (agents.workspaces.isNotEmpty()) {
                                Spacer(Modifier.height(10.dp))
                                AgentBar(working, blocked, agents.workspaces.size - working - blocked)
                            }
                        }
                    }
                    OverviewCard.Progress -> item(key = "card_progress") {
                        MachineProgressCard(
                            agents = agents,
                            waiting = count,
                            onOpenAgents = actions.openAgents,
                            onAssignTask = actions.assignTask,
                        )
                    }
                    OverviewCard.Reports -> item(key = "card_reports") {
                        AnalyticsReportCard(
                            overview = overview,
                            agents = agents,
                            onOpenFullReport = { actions.openDevLoop(DevLoopSection.Reports) },
                        )
                    }
                    OverviewCard.Health -> if (hasLiveHealth || polledHealth != null) {
                        item(key = "card_health") {
                            (liveHealth() ?: polledHealth)?.let { HealthCard(it, offline != null, cleanup, onOpenCleanup = actions.openCleanup) }
                        }
                    }
                    OverviewCard.PullRequest -> pullRequest?.let { item(key = "card_pr") { PullRequestCard(it, offline != null, api, secret) } }
                    OverviewCard.QuickActions -> item(key = "card_actions") {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            QuickActionPill(stringResource(R.string.dispatch_quick_action), Icons.Rounded.RocketLaunch, FeatureHue.Tasks, actions.assignTask)
                            QuickActionPill(stringResource(R.string.new_agent), Icons.Rounded.SmartToy, FeatureHue.Agents, actions.newAgent)
                            if (ComputerTab.Chat !in hiddenTabs) QuickActionPill(stringResource(R.string.tab_chat), Icons.Rounded.Forum, FeatureHue.Chat, actions.openChatTab)
                            if (ComputerTab.Terminal !in hiddenTabs) QuickActionPill(stringResource(R.string.tab_terminal), Icons.Default.Edit, FeatureHue.Terminal, actions.openTerminal)
                            if (Prefs.shows(AppFeature.Browser)) QuickActionPill(stringResource(R.string.browser), Icons.Rounded.Public, AppFeature.Browser.hue, actions.openBrowser)
                            if (Prefs.shows(AppFeature.Changes)) QuickActionPill(stringResource(R.string.changes), Icons.Rounded.Difference, AppFeature.Changes.hue, actions.openChanges)
                            QuickActionPill(stringResource(R.string.dev_section_activity), Icons.Rounded.Timeline, FeatureHue.DevLoop, { actions.openDevLoop(DevLoopSection.Activity) })
                            if (Prefs.shows(AppFeature.Reports)) QuickActionPill(stringResource(R.string.dev_section_reports), Icons.Rounded.BarChart, AppFeature.Reports.hue, { actions.openDevLoop(DevLoopSection.Reports) })
                            if (Prefs.shows(AppFeature.DevTools)) QuickActionPill(stringResource(R.string.dev_tools_title), Icons.Rounded.Build, AppFeature.DevTools.hue, { actions.openDevLoop(DevLoopSection.CostAndAwake) })
                            if (offline == null && Prefs.shows(AppFeature.PcControl)) QuickActionPill(stringResource(R.string.pc_control_title), Icons.Rounded.Computer, AppFeature.PcControl.hue, actions.openPcControl)
                            if (offline == null) {
                                QuickActionPill(stringResource(R.string.clipboard_pull), Icons.Rounded.ContentPaste, FeatureHue.PcControl, actions.pullClipboard)
                                QuickActionPill(stringResource(R.string.clipboard_push), Icons.Rounded.ContentCopy, FeatureHue.PcControl, actions.pushClipboard)
                            }
                            QuickActionPill(stringResource(R.string.quick_switch), Icons.Rounded.SwapHoriz, FeatureHue.General, actions.openSwitcher)
                            QuickActionPill(stringResource(R.string.refresh), Icons.Default.Refresh, FeatureHue.General, actions.refreshUsage)
                            if (offline == null && Prefs.shows(AppFeature.Cleanup)) QuickActionPill(stringResource(R.string.cleanup_title), Icons.Rounded.CleaningServices, AppFeature.Cleanup.hue, actions.openCleanup)
                        }
                    }
                    OverviewCard.Usage -> item(key = "card_usage") { UsageCard(overview?.usage, refreshing, actions.refreshUsage) }
                    OverviewCard.Profiles -> overview?.profiles?.takeIf { it.list.isNotEmpty() }?.let {
                        item(key = "card_profiles") { ProfilesCard(it, actions.switchProfile) }
                    }
                    OverviewCard.Details -> {
                        val hasDetails = overview?.claude != null || overview?.summary != null || overview?.digest != null || overview?.device != null
                        if (hasDetails) {
                            item(key = "card_details") {
                                HudCard {
                                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                        overview.claude?.let { Labelled(stringResource(R.string.claude_session), it) }
                                        overview.summary?.let { Labelled(stringResource(R.string.plan), it) }
                                        overview.digest?.let { Labelled(stringResource(R.string.digest), it) }
                                        overview.device?.let { Labelled(stringResource(R.string.this_phone), it) }
                                    }
                                }
                            }
                        }
                    }
                    OverviewCard.Stop -> item(key = "card_stop") {
                        Button(
                            onClick = actions.stop,
                            colors = ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)),
                            shape = RoundedCornerShape(14.dp),
                            modifier = Modifier.fillMaxWidth().height(44.dp).padding(top = 2.dp),
                        ) {
                            Icon(Icons.Default.Warning, null, Modifier.size(16.dp))
                            Spacer(Modifier.size(8.dp))
                            Text(stringResource(R.string.stop_button), fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
                        }
                    }
                }
            }
        }
    }
}

/** Working, blocked and idle agents as one stacked bar, so the state reads at a glance. */
@Composable
private fun AgentBar(working: Int, blocked: Int, idle: Int) {
    Row(
        Modifier
            .fillMaxWidth()
            .height(8.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(Palette.surfaceContainerHighest),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        listOf(working to Palette.good, blocked to Palette.bad, idle to Palette.line).filter { it.first > 0 }.forEach { (n, color) ->
            Box(Modifier.weight(n.toFloat()).fillMaxSize().clip(RoundedCornerShape(4.dp)).background(color))
        }
    }
}

@Composable
private fun MachineProgressCard(
    agents: Agents,
    waiting: Int,
    onOpenAgents: () -> Unit,
    onAssignTask: () -> Unit,
) {
    val mix = remember(agents.agents) { agentMix(agents.agents.map { it.status }) }
    val flow = remember(mix, waiting) { agentFlow(mix, waiting) }
    val activePct = remember(mix) { percentOf(mix.working + mix.done, mix.total) }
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
                stringResource(R.string.studio_card_progress).uppercase(),
                style = MaterialTheme.typography.labelSmall,
                letterSpacing = 1.sp,
                fontWeight = FontWeight.Bold,
                color = Palette.muted,
                modifier = Modifier.weight(1f),
            )
            GlassChip(
                stringResource(R.string.dispatch_quick_action),
                onClick = onAssignTask,
                leading = { Icon(Icons.Rounded.RocketLaunch, null, Modifier.size(14.dp), tint = Palette.good) },
            )
        }
        Spacer(Modifier.height(10.dp))
        WorkFlowDiagram(nodes = flowNodes, onSelect = { onOpenAgents() })
        if (mix.total > 0) {
            Spacer(Modifier.height(12.dp))
            ProgressDonutChart(
                segments = segments,
                centerValue = "$activePct%",
                centerLabel = "${mix.total} ${stringResource(R.string.tab_agents).lowercase()}",
            )
        }
    }
}

@Composable
private fun AnalyticsReportCard(
    overview: Overview?,
    agents: Agents,
    onOpenFullReport: () -> Unit,
) {
    val otherLabel = stringResource(R.string.reports_runtime_other)
    val mix = remember(agents.agents) { agentMix(agents.agents.map { it.status }) }
    val runtimes = remember(agents.agents, otherLabel) { runtimeBreakdown(agents.agents, otherLabel) }
    val workspaces = remember(agents.workspaces, agents.tabs, agents.agents) {
        workspaceBreakdown(agents.workspaces, agents.tabs, agents.agents)
    }
    val donePct = percentOf(mix.done, mix.total)
    val activePct = percentOf(mix.working, mix.total)
    val hasWindows = overview?.usage?.providers?.any { it.windows.isNotEmpty() } == true

    HudCard(accentEdge = FeatureHue.DevLoop.color) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.reports_title).uppercase(),
                style = MaterialTheme.typography.labelSmall,
                letterSpacing = 1.sp,
                fontWeight = FontWeight.Bold,
                color = Palette.muted,
                modifier = Modifier.weight(1f),
            )
            GlassChip(
                stringResource(R.string.reports_full_action),
                onClick = onOpenFullReport,
                hue = FeatureHue.DevLoop,
                leading = { Icon(Icons.Rounded.BarChart, null, Modifier.size(14.dp), tint = FeatureHue.DevLoop.color) },
            )
        }
        Spacer(Modifier.height(10.dp))
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CompactStat(stringResource(R.string.reports_completion_rate), "$donePct%", Palette.accent, Modifier.weight(1f))
            Box(Modifier.width(1.dp).height(24.dp).background(Palette.outlineVariant))
            CompactStat(stringResource(R.string.reports_utilization), "$activePct%", Palette.good, Modifier.weight(1f))
            Box(Modifier.width(1.dp).height(24.dp).background(Palette.outlineVariant))
            CompactStat(stringResource(R.string.reports_tabs_per_ws), "${agents.tabs.size}/${agents.workspaces.size}", Palette.text, Modifier.weight(1f))
        }
        if (runtimes.isNotEmpty()) {
            Spacer(Modifier.height(12.dp))
            Text(stringResource(R.string.reports_runtime_breakdown), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
            Spacer(Modifier.height(6.dp))
            RuntimeBreakdownChart(runtimes)
        }
        if (workspaces.isNotEmpty()) {
            Spacer(Modifier.height(12.dp))
            Text(stringResource(R.string.reports_workspace_activity), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
            Spacer(Modifier.height(6.dp))
            WorkspaceActivityChart(workspaces)
        }
        if (hasWindows) {
            Spacer(Modifier.height(12.dp))
            Text(stringResource(R.string.reports_usage_quota), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
            Spacer(Modifier.height(6.dp))
            UsageQuotaChart(overview.usage)
        }
        if (runtimes.isEmpty() && workspaces.isEmpty() && !hasWindows) {
            Spacer(Modifier.height(8.dp))
            Text(stringResource(R.string.reports_empty), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
    }
}

@Composable
private fun UsageCard(usage: Usage?, refreshing: Boolean, refresh: () -> Unit) {
    // Ticks once a minute so the countdowns move without asking the computer.
    var now by remember { mutableLongStateOf(System.currentTimeMillis() / 1000) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                // Set first, so a return to the app shows the right countdown at once.
                now = System.currentTimeMillis() / 1000
                delay(60_000)
            }
        }
    }
    Panel {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.usage).uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted, modifier = Modifier.weight(1f))
            if (refreshing) {
                CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
            } else {
                IconButton(onClick = refresh, modifier = Modifier.size(48.dp)) {
                    Icon(Icons.Default.Refresh, stringResource(R.string.refresh), tint = Palette.muted)
                }
            }
        }
        val providers = usage?.providers.orEmpty()
        if (providers.isEmpty()) {
            Text(usage?.error ?: stringResource(R.string.usage_none), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        providers.forEach { provider ->
            Spacer(Modifier.height(8.dp))
            Text(
                listOfNotNull(provider.name, provider.plan).joinToString(" · "),
                fontWeight = FontWeight.SemiBold,
            )
            provider.error?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.bad) }
            provider.windows.forEach { window ->
                Spacer(Modifier.height(6.dp))
                Row {
                    Text(window.title, style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                    val left = window.resetsAt?.let { countdown(it - now) }
                    Text(
                        listOfNotNull("${window.used.toInt()}%", left).joinToString(" · "),
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.muted,
                    )
                }
                Spacer(Modifier.height(4.dp))
                Meter(window.used, Modifier.fillMaxWidth())
            }
        }
    }
}

/** `2h 15m`, `3d 4h`, or `<1m`, for the time left in a window. */
fun countdown(seconds: Long): String {
    if (seconds < 60) return "<1m"
    val minutes = seconds / 60
    val hours = minutes / 60
    val days = hours / 24
    return when {
        days > 0 -> "${days}d ${hours % 24}h"
        hours > 0 -> "${hours}h ${minutes % 60}m"
        else -> "${minutes}m"
    }
}

@Composable
fun Dot(color: Color) {
    Box(Modifier.size(8.dp).clip(CircleShape).background(color))
}

@Composable
fun Panel(modifier: Modifier = Modifier, accentEdge: Color? = null, content: @Composable () -> Unit) {
    HudCard(modifier = modifier, accentEdge = accentEdge, content = { content() })
}

@Composable
private fun QuickActionPill(
    label: String,
    icon: ImageVector,
    hue: FeatureHue,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier
            .clip(shape)
            .background(Palette.surfaceContainerHigh)
            .border(1.dp, hue.edge(Palette.theme), shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, Modifier.size(15.dp), tint = hue.color)
        Spacer(Modifier.width(6.dp))
        Text(label, fontSize = 12.sp, fontWeight = FontWeight.Medium, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun CompactStat(label: String, value: String, tone: Color, modifier: Modifier = Modifier) {
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = tone)
        Spacer(Modifier.height(1.dp))
        Text(label, style = MaterialTheme.typography.labelSmall, fontSize = 10.sp, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Labelled(label: String, text: String) {
    Text(label.uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
    Spacer(Modifier.height(4.dp))
    Text(text, style = MaterialTheme.typography.bodyMedium)
}
