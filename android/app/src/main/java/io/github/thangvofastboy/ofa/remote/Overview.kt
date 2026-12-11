package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.rounded.Difference
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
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
    /** Wakes the computer while it cannot be reached; null when it has no way to be woken. */
    wakeBar: (@Composable () -> Unit)? = null,
    retry: (() -> Unit)? = null,
    liveHealth: HealthReading? = null,
) {
    val polledHealth = rememberHealth(api, online = offline == null && liveHealth == null)
    val health = liveHealth ?: polledHealth
    val cleanup = rememberCleanupAsk(api, overview?.cleanupRequest == true)
    var prRefresh by remember { mutableIntStateOf(0) }
    val pullRequest = rememberPullRequest(api, online = offline == null, refreshSignal = prRefresh)
    val working = agents.workspaces.count { it.status == "working" }
    val blocked = agents.workspaces.count { it.status == "blocked" }
    val count = overview?.waiting ?: queue.size

    PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = actions.refreshUsage,
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            contentPadding = PaddingValues(start = 12.dp, top = 8.dp, end = 12.dp, bottom = 8.dp + bottomClearance()),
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
                    OverviewCard.Health -> health?.let { item(key = "card_health") { HealthCard(it, offline != null, cleanup) } }
                    OverviewCard.PullRequest -> pullRequest?.let { item(key = "card_pr") { PullRequestCard(it, offline != null, api = api, onMerged = { prRefresh++ }) } }
                    OverviewCard.QuickActions -> item(key = "card_actions") {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            QuickActionPill(stringResource(R.string.dispatch_quick_action), Icons.Rounded.RocketLaunch, actions.assignTask)
                            QuickActionPill(stringResource(R.string.new_agent), Icons.Rounded.SmartToy, actions.newAgent)
                            QuickActionPill(stringResource(R.string.tab_chat), Icons.Rounded.Forum, actions.openChatTab)
                            QuickActionPill(stringResource(R.string.tab_terminal), Icons.Default.Edit, actions.openTerminal)
                            QuickActionPill(stringResource(R.string.browser), Icons.Rounded.Public, actions.openBrowser)
                            QuickActionPill(stringResource(R.string.changes), Icons.Rounded.Difference, actions.openChanges)
                            QuickActionPill(stringResource(R.string.quick_switch), Icons.Rounded.SwapHoriz, actions.openSwitcher)
                            QuickActionPill(stringResource(R.string.refresh), Icons.Default.Refresh, actions.refreshUsage)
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
    HudCard(accentEdge = Palette.accent) {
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
private fun UsageCard(usage: Usage?, refreshing: Boolean, refresh: () -> Unit) {
    // Ticks once a minute so the countdowns move without asking the computer.
    var now by remember { mutableLongStateOf(System.currentTimeMillis() / 1000) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(60_000)
            now = System.currentTimeMillis() / 1000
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
                Meter(window.used / 100f)
            }
        }
    }
}

/** A thin bar, amber past 70% and red past 90%, as the status bar colors usage. */
@Composable
private fun Meter(fraction: Float) {
    val color = when {
        fraction >= 0.9f -> Palette.bad
        fraction >= 0.7f -> Palette.warn
        else -> Palette.good
    }
    Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(50)).background(Palette.surfaceContainerHighest)) {
        Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).fillMaxHeight().clip(RoundedCornerShape(50)).background(color))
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
private fun ProfilesCard(profiles: Profiles, switch: (String) -> Unit) {
    Panel {
        Text(stringResource(R.string.profiles).uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        profiles.list.forEach { profile ->
            val current = profile.name == profiles.current
            Spacer(Modifier.height(6.dp))
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.small)
                    .background(if (current) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
                    .clickable(enabled = !current && !profile.disabled) { switch(profile.name) }
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        profile.name,
                        fontWeight = if (current) FontWeight.SemiBold else null,
                        color = if (profile.disabled) Palette.muted else Palette.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val quota = listOfNotNull(
                        profile.fiveHour?.let { "5h ${it.toInt()}%" },
                        profile.sevenDay?.let { "7d ${it.toInt()}%" },
                        profile.note,
                    )
                    if (quota.isNotEmpty()) {
                        Text(quota.joinToString(" · "), style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1)
                    }
                }
                if (current) Icon(Icons.Default.Check, null, tint = Palette.accent)
            }
        }
    }
}

@Composable
fun Dot(color: Color) {
    Box(Modifier.size(8.dp).clip(CircleShape).background(color))
}

@Composable
fun Panel(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    HudCard(modifier = modifier, content = { content() })
}

@Composable
private fun QuickActionPill(
    label: String,
    icon: ImageVector,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier
            .clip(shape)
            .background(Palette.surfaceContainerHigh)
            .border(Hairline, shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, Modifier.size(15.dp), tint = Palette.accent)
        Spacer(Modifier.width(6.dp))
        Text(label, fontSize = 12.sp, fontWeight = FontWeight.Medium, color = Palette.text, maxLines = 1)
    }
}

@Composable
private fun CompactStat(label: String, value: String, tone: Color, modifier: Modifier = Modifier) {
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = tone)
        Spacer(Modifier.height(1.dp))
        Text(label, style = MaterialTheme.typography.labelSmall, fontSize = 10.sp, color = Palette.muted, maxLines = 1)
    }
}

@Composable
private fun Labelled(label: String, text: String) {
    Text(label.uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
    Spacer(Modifier.height(4.dp))
    Text(text, style = MaterialTheme.typography.bodyMedium)
}
