package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.TextButton
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** The refusals the watcher saved in the fleet snapshot; empty when there is none, or it is unreadable. */
internal fun readSavedRefusals(context: Context): Set<RefusalKey> = try {
    decodeFleet(context.getSharedPreferences(FLEET_PREFS, Context.MODE_PRIVATE).getString(FLEET_KEY, null)).refused.toSet()
} catch (_: ClassCastException) {
    emptySet()
}

data class FleetAgent(val server: Server, val agent: Agent)

@Composable
private fun UnreachableRow(server: Server, text: Int, retry: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Palette.surfaceContainerLow).border(BorderStroke(1.dp, Palette.bad.copy(alpha = 0.4f)), shape).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.CloudOff, null, Modifier.size(18.dp), tint = Palette.bad)
        Spacer(Modifier.size(10.dp))
        Text(
            stringResource(text, server.label),
            style = MaterialTheme.typography.bodyMedium,
            color = Palette.muted,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        TextButton(onClick = retry) { Text(stringResource(R.string.fleet_retry)) }
    }
}

/** Filters fleet agents by search query (agent label, title, computer label), optional status group, and optional server origin. */
fun filterFleetAgents(
    entries: List<FleetAgent>,
    query: String,
    status: AgentGroup?,
    serverOrigin: String?,
): List<FleetAgent> {
    val needle = query.trim().lowercase()
    return entries.filter { entry ->
        if (serverOrigin != null && entry.server.origin != serverOrigin) return@filter false
        if (status != null) {
            val group = AgentGroup.entries.firstOrNull { it.status == entry.agent.status } ?: AgentGroup.Idle
            if (group != status) return@filter false
        }
        if (needle.isNotEmpty()) {
            val hit = entry.agent.label.lowercase().contains(needle) ||
                (entry.agent.title?.lowercase()?.contains(needle) == true) ||
                entry.server.label.lowercase().contains(needle)
            if (!hit) return@filter false
        }
        true
    }
}

/**
 * Command-center Fleet Agents & Approvals tab: global proposal queue at top,
 * search + status/node filters, pinned favorites, and quick prompting.
 */
@Composable
fun FleetAgentsTab(
    machines: List<MachineTelemetry>,
    onOpenAgent: (Server, String) -> Unit,
    onDecide: (Server, Proposal, Boolean) -> Unit,
    onPrompt: (Server, Agent, String) -> Unit,
    onRetry: () -> Unit,
    onOpenChat: ((Server, String) -> Unit)? = null,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var statusFilter by remember { mutableStateOf<AgentGroup?>(null) }
    var serverFilter by remember { mutableStateOf<String?>(null) }
    var prompting by remember { mutableStateOf<FleetAgent?>(null) }

    val proposals = remember(machines) {
        machines.filter { it.link == MachineLink.Online }
            .flatMap { m -> m.queue.map { p -> Triple(m.server, m.overview?.approve == true, p) } }
    }
    val allEntries = remember(machines) {
        machines.filter { it.link == MachineLink.Online }
            .flatMap { m -> m.agents?.agents.orEmpty().map { a -> FleetAgent(m.server, a) } }
    }
    val unreachable = remember(machines) { machines.filter { it.link == MachineLink.Offline }.map { it.server } }
    val refused = remember(machines) { machines.filter { it.link == MachineLink.Refused }.map { it.server } }

    val pinnedSet = Favorites.pinned
    val pendingMap = Favorites.pending
    val filtered = remember(allEntries, query, statusFilter, serverFilter) {
        filterFleetAgents(allEntries, query, statusFilter, serverFilter)
    }
    val (pinnedEntries, regularEntries) = remember(filtered, pinnedSet, pendingMap) {
        filtered.partition { Favorites.isFavorite(it.server.origin, it.agent) }
    }
    fun toggleFleetFavorite(entry: FleetAgent, next: Boolean) {
        Favorites.setPending(entry.server.origin, entry.agent.paneId, next)
        scope.launch {
            try {
                ApiPool.get(entry.server).favorite(entry.agent.paneId, next)
                Favorites.setLocal(context, entry.server.origin, entry.agent.paneId, next)
                Favorites.clearPending(entry.server.origin, entry.agent.paneId)
            } catch (failure: ApiError) {
                if (failure.status == 404 || failure.status == 405) {
                    Favorites.setLocal(context, entry.server.origin, entry.agent.paneId, next)
                }
                Favorites.clearPending(entry.server.origin, entry.agent.paneId)
            } catch (_: Exception) {
                Favorites.clearPending(entry.server.origin, entry.agent.paneId)
            }
        }
    }
    val regularGroups = remember(regularEntries) {
        val by = regularEntries.groupBy { entry -> AgentGroup.entries.firstOrNull { it.status == entry.agent.status } ?: AgentGroup.Idle }
        AgentGroup.entries.mapNotNull { group -> by[group]?.let { group to it } }
    }

    LazyColumn(
        contentPadding = PaddingValues(start = 12.dp, top = 8.dp, end = 12.dp, bottom = 12.dp + bottomClearance()),
        verticalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        if (proposals.isNotEmpty()) {
            item(key = "queue_hdr") {
                SectionHeader(
                    stringResource(R.string.tab_queue),
                    trailing = { StatusPill("${proposals.size}", Palette.warn) },
                )
            }
            items(proposals, key = { "q:${it.first.origin}|${it.third.id}" }) { (server, canApprove, proposal) ->
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Row(Modifier.padding(start = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        StatusPill(server.label, Palette.accent)
                        if (!canApprove) {
                            Spacer(Modifier.width(8.dp))
                            Text(stringResource(R.string.approve_off), style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    ProposalCard(
                        proposal = proposal,
                        canApprove = canApprove,
                        approve = { onDecide(server, it, true) },
                        reject = { onDecide(server, it, false) },
                    )
                }
            }
        }

        item(key = "search") {
            OutlinedTextField(
                value = query,
                onValueChange = { query = it },
                modifier = Modifier.fillMaxWidth(),
                placeholder = { Text(stringResource(R.string.agents_search_hint)) },
                leadingIcon = { Icon(Icons.Rounded.Search, null, tint = Palette.muted) },
                trailingIcon = if (query.isNotEmpty()) {
                    { IconButton(onClick = { query = "" }) { Icon(Icons.Rounded.Close, stringResource(R.string.close), tint = Palette.muted) } }
                } else null,
                singleLine = true,
                shape = RoundedCornerShape(14.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = Palette.accent,
                    unfocusedBorderColor = Palette.outlineVariant,
                    focusedContainerColor = Palette.surfaceContainer,
                    unfocusedContainerColor = Palette.surfaceContainer,
                ),
            )
        }

        item(key = "filters") {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    GlassChip(stringResource(R.string.filter_all), { statusFilter = null }, selected = statusFilter == null)
                    AgentGroup.entries.forEach { group ->
                        GlassChip(
                            stringResource(group.title),
                            { statusFilter = if (statusFilter == group) null else group },
                            selected = statusFilter == group,
                            leading = { Dot(statusColor(group.status)) },
                        )
                    }
                }
                if (machines.size > 1) {
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        GlassChip(stringResource(R.string.all_computers_short), { serverFilter = null }, selected = serverFilter == null)
                        machines.forEach { m ->
                            GlassChip(
                                m.server.label,
                                { serverFilter = if (serverFilter == m.server.origin) null else m.server.origin },
                                selected = serverFilter == m.server.origin,
                            )
                        }
                    }
                }
            }
        }

        items(refused, key = { "refused:${it.origin}" }) { server ->
            UnreachableRow(server, R.string.fleet_refused, onRetry)
        }
        items(unreachable, key = { "offline:${it.origin}" }) { server ->
            UnreachableRow(server, R.string.fleet_unreachable, onRetry)
        }

        if (filtered.isEmpty() && unreachable.isEmpty() && refused.isEmpty()) {
            item(key = "empty") { Empty(stringResource(R.string.agents_none)) }
        }

        if (pinnedEntries.isNotEmpty()) {
            item(key = "pinned_hdr") {
                SectionHeader(
                    stringResource(R.string.pinned_agents),
                    trailing = { StatusPill("${pinnedEntries.size}", Palette.warn) },
                )
            }
            items(pinnedEntries, key = { "pin:${it.server.origin}|${it.agent.paneId}" }) { entry ->
                FleetCommandRow(
                    entry = entry,
                    pinned = true,
                    onTogglePin = { toggleFleetFavorite(entry, false) },
                    onOpen = { onOpenAgent(entry.server, entry.agent.paneId) },
                    onOpenChat = onOpenChat?.let { open -> { open(entry.server, entry.agent.paneId) } },
                    onPrompt = { prompting = entry },
                )
            }
        }

        regularGroups.forEach { (group, members) ->
            item(key = "grp:${group.name}") {
                Row(Modifier.padding(start = 4.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Dot(statusColor(group.status))
                    Spacer(Modifier.size(8.dp))
                    Text(
                        "${stringResource(group.title)} · ${members.size}",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = Palette.muted,
                    )
                }
            }
            items(members, key = { "${it.server.origin}|${it.agent.paneId}" }) { entry ->
                FleetCommandRow(
                    entry = entry,
                    pinned = false,
                    onTogglePin = { toggleFleetFavorite(entry, true) },
                    onOpen = { onOpenAgent(entry.server, entry.agent.paneId) },
                    onOpenChat = onOpenChat?.let { open -> { open(entry.server, entry.agent.paneId) } },
                    onPrompt = { prompting = entry },
                )
            }
        }
    }

    prompting?.let { entry ->
        PromptDialog(entry.agent, dismiss = { prompting = null }) { text ->
            onPrompt(entry.server, entry.agent, text)
        }
    }
}

@Composable
private fun FleetCommandRow(
    entry: FleetAgent,
    pinned: Boolean,
    onTogglePin: () -> Unit,
    onOpen: () -> Unit,
    onOpenChat: (() -> Unit)? = null,
    onPrompt: () -> Unit,
) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Palette.surfaceContainerLow)
            .border(Hairline, shape)
            .clickable(onClick = onOpen)
            .padding(start = 12.dp, top = 8.dp, bottom = 8.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(statusColor(entry.agent.status))
        Spacer(Modifier.size(10.dp))
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    entry.agent.label,
                    fontWeight = FontWeight.Medium,
                    color = Palette.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                StatusPill(entry.server.label, Palette.accent)
            }
            entry.agent.title?.takeIf { it != entry.agent.label }?.let {
                Spacer(Modifier.height(2.dp))
                Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        IconButton(onClick = onTogglePin, modifier = Modifier.size(48.dp)) {
            Icon(
                if (pinned) Icons.Rounded.Star else Icons.Rounded.StarBorder,
                stringResource(if (pinned) R.string.unpin_agent else R.string.pin_agent),
                Modifier.size(18.dp),
                tint = if (pinned) Palette.warn else Palette.muted,
            )
        }
        if (onOpenChat != null) {
            IconButton(onClick = onOpenChat, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.Forum, stringResource(R.string.tab_chat), Modifier.size(18.dp), tint = Palette.accent)
            }
        }
        IconButton(onClick = onPrompt, modifier = Modifier.size(48.dp)) {
            Icon(Icons.AutoMirrored.Filled.Send, stringResource(R.string.send_prompt), Modifier.size(18.dp), tint = Palette.muted)
        }
        Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, stringResource(R.string.open_terminal), tint = Palette.muted)
        Spacer(Modifier.size(4.dp))
    }
}
