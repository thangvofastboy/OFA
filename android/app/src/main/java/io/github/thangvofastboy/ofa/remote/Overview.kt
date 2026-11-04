package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import kotlinx.coroutines.delay

/** What the overview's actions ask of Home, which owns the API and the dialogs. */
class OverviewActions(
    val refreshUsage: () -> Unit,
    val switchProfile: (String) -> Unit,
    val stop: () -> Unit,
    val approve: (Proposal) -> Unit,
    val reject: (Proposal) -> Unit,
)

@Composable
fun OverviewTab(
    overview: Overview?,
    agents: Agents,
    queue: List<Proposal>,
    offline: String?,
    refreshing: Boolean,
    actions: OverviewActions,
) {
    val working = agents.workspaces.count { it.status == "working" }
    val blocked = agents.workspaces.count { it.status == "blocked" }
    LazyColumn(contentPadding = PaddingValues(start = 16.dp, top = 16.dp, end = 16.dp, bottom = 16.dp + bottomClearance()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        offline?.let { item { Banner(it) } }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Stat(stringResource(R.string.company), overview?.company ?: "—", Palette.text, Modifier.weight(1f))
                Stat(stringResource(R.string.mode), overview?.mode ?: "—", Palette.accent, Modifier.weight(1f))
            }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                val count = overview?.waiting ?: queue.size
                Stat(stringResource(R.string.waiting), "$count", if (count > 0) Palette.warn else Palette.text, Modifier.weight(1f))
                Stat(stringResource(R.string.working), "$working", if (working > 0) Palette.good else Palette.text, Modifier.weight(1f))
                Stat(stringResource(R.string.blocked), "$blocked", if (blocked > 0) Palette.bad else Palette.text, Modifier.weight(1f))
            }
        }
        if (agents.workspaces.isNotEmpty()) item { AgentBar(working, blocked, agents.workspaces.size - working - blocked) }
        // Proposals waiting for approval, here rather than in a tab of their own.
        if (queue.isNotEmpty()) {
            item { Text(stringResource(R.string.tab_queue).uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted) }
            if (overview?.approve != true) item { Banner(stringResource(R.string.approve_off)) }
            items(queue, key = { it.id }) { ProposalCard(it, overview?.approve == true, actions.approve, actions.reject) }
        }
        item { UsageCard(overview?.usage, refreshing, actions.refreshUsage) }
        overview?.profiles?.takeIf { it.list.isNotEmpty() }?.let { item { ProfilesCard(it, actions.switchProfile) } }
        // Claude Code's model, effort and the context its last reply held.
        overview?.claude?.let { item { Panel { Labelled(stringResource(R.string.claude_session), it) } } }
        overview?.summary?.let { item { Panel { Labelled(stringResource(R.string.plan), it) } } }
        overview?.digest?.let { item { Panel { Labelled(stringResource(R.string.digest), it) } } }
        overview?.device?.let { item { Panel { Labelled(stringResource(R.string.this_phone), it) } } }
        // At the end, away from where a thumb rests, and always behind a confirmation.
        item {
            Button(
                onClick = actions.stop,
                colors = ButtonDefaults.buttonColors(containerColor = Palette.bad),
                modifier = Modifier.fillMaxWidth().padding(top = 12.dp),
            ) {
                Icon(Icons.Default.Warning, null)
                Spacer(Modifier.size(8.dp))
                Text(stringResource(R.string.stop_button))
            }
        }
    }
}

/** Working, blocked and idle agents as one stacked bar, so the state reads at a glance. */
@Composable
private fun AgentBar(working: Int, blocked: Int, idle: Int) {
    Row(Modifier.fillMaxWidth().height(10.dp).clip(RoundedCornerShape(5.dp)).background(Palette.raised)) {
        listOf(working to Palette.good, blocked to Palette.bad, idle to Palette.line).filter { it.first > 0 }.forEach { (n, color) ->
            Box(Modifier.weight(n.toFloat()).fillMaxSize().background(color))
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
                IconButton(onClick = refresh, modifier = Modifier.size(32.dp)) {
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
    Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(Palette.raised)) {
        Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).fillMaxHeight().background(color))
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
    Card(
        modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = Palette.card),
        border = Hairline,
    ) { Column(Modifier.padding(16.dp)) { content() } }
}

@Composable
private fun Stat(label: String, value: String, tone: Color, modifier: Modifier) {
    Panel(modifier) {
        Text(label.uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        Spacer(Modifier.height(6.dp))
        Text(value, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = tone, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Labelled(label: String, text: String) {
    Text(label.uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
    Spacer(Modifier.height(4.dp))
    Text(text, style = MaterialTheme.typography.bodyMedium)
}
