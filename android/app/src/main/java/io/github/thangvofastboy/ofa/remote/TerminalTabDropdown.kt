package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material.icons.rounded.Workspaces
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** One selectable entry in the Terminal tab dropdown, combining tab, agent pane, and workspace metadata. */
data class TerminalTabEntry(
    val key: String,
    val tab: Tab?,
    val agent: Agent?,
    val workspace: Workspace?,
    val number: Int?,
    val primaryTitle: String,
    val secondaryTitle: String?,
    val status: String,
    val focused: Boolean,
    val favorite: Boolean,
    val paneCount: Int,
    val cwd: String?,
    val zoomed: Boolean,
    val hostLabel: String?,
    val workspaceKey: Pair<String?, String?>,
)

/**
 * Builds dropdown entries from Herdr tabs, agents, and workspaces.
 *
 * Tabs without agents remain selectable shell entries; tabs with multiple split agents produce
 * one entry per agent so every pane can still be focused directly; agents without matching tabs
 * are kept as fallback entries for backward compatibility with older OFA hosts.
 */
fun buildTerminalTabEntries(
    tabs: List<Tab>,
    agents: List<Agent>,
    workspaces: List<Workspace>,
    localFavorites: Set<String> = emptySet(),
): List<TerminalTabEntry> {
    val workspaceByKey = workspaces.associateBy { it.hostId to it.id }
    val matchedTabKeys = tabs.map { it.hostId to it.id }.toSet()
    val agentsByTab = agents
        .filter { it.tabId.isNotEmpty() && (it.hostId to it.tabId) in matchedTabKeys }
        .groupBy { it.hostId to it.tabId }

    val raw = buildList {
        tabs.forEach { tab ->
            val wsKey = tab.hostId to tab.workspaceId
            val ws = workspaceByKey[wsKey]
            val tabAgents = favoritesFirst(agentsByTab[tab.hostId to tab.id].orEmpty())
            if (tabAgents.isEmpty()) {
                add(
                    makeEntry(
                        key = "tab:${tab.hostId.orEmpty()}:${tab.id}",
                        tab = tab,
                        agent = null,
                        workspace = ws,
                        localFavorites = localFavorites,
                    ),
                )
            } else {
                // The focused tab whose shell pane, not an agent, has focus still marks a row.
                val markFirst = tab.focused && tabAgents.none { it.focused }
                tabAgents.forEachIndexed { index, agent ->
                    add(
                        makeEntry(
                            forceFocused = markFirst && index == 0,
                            key = "pane:${tab.hostId.orEmpty()}:${tab.id}:${agent.paneId}",
                            tab = tab,
                            agent = agent,
                            workspace = ws,
                            localFavorites = localFavorites,
                        ),
                    )
                }
            }
        }

        val fallbackAgents = favoritesFirst(
            agents.filter { it.tabId.isEmpty() || (it.hostId to it.tabId) !in matchedTabKeys },
        )
        fallbackAgents.forEach { agent ->
            val wsKey = agent.hostId to agent.workspaceId
            add(
                makeEntry(
                    key = "agent:${agent.hostId.orEmpty()}:${agent.paneId}",
                    tab = null,
                    agent = agent,
                    workspace = workspaceByKey[wsKey],
                    localFavorites = localFavorites,
                ),
            )
        }
    }

    // The computer lists its own machine first. Tabs and agents count too: each list is capped
    // on its own, so a host can have tabs but no workspace row.
    val deviceRank = (workspaces.map { it.hostId } + raw.map { it.workspaceKey.first })
        .distinct()
        .withIndex()
        .associate { (index, hostId) -> hostId to index }

    // Focus does not move entries: picking a tab would otherwise reorder the list under the
    // user's finger. The focused row is marked by its colour instead.
    return raw.sortedWith(
        compareBy<TerminalTabEntry>(
            { if (it.favorite) 0 else 1 },
            { if (it.favorite) 0 else deviceRank.getValue(it.workspaceKey.first) },
            { it.workspace?.label?.lowercase() ?: "" },
            // Two workspaces with one name (one repo on two hosts) stay in separate blocks.
            { it.workspaceKey.first.orEmpty() },
            { it.workspaceKey.second.orEmpty() },
            { it.number ?: Int.MAX_VALUE },
        ),
    )
}

private fun makeEntry(
    key: String,
    tab: Tab?,
    agent: Agent?,
    workspace: Workspace?,
    localFavorites: Set<String> = emptySet(),
    forceFocused: Boolean = false,
): TerminalTabEntry {
    val tabLabel = tab?.label?.trim().orEmpty()
    val agentLabel = agent?.label?.trim().orEmpty()
    val paneLabel = tab?.paneLabel?.trim().orEmpty()
    val primaryTitle = when {
        tabLabel.isNotEmpty() -> tabLabel
        agentLabel.isNotEmpty() -> agentLabel
        paneLabel.isNotEmpty() -> paneLabel
        tab != null && tab.number > 0 -> "Tab #${tab.number}"
        else -> "Terminal"
    }
    val agentTask = agent?.title?.trim().orEmpty()
    val secondaryParts = if (agent != null) {
        buildList {
            if (agentLabel.isNotEmpty() && !agentLabel.equals(primaryTitle, ignoreCase = true)) {
                add(agentLabel)
            }
            if (agentTask.isNotEmpty() &&
                !agentTask.equals(primaryTitle, ignoreCase = true) &&
                !agentTask.equals(agentLabel, ignoreCase = true)
            ) {
                add(agentTask)
            }
        }
    } else {
        buildList {
            if (paneLabel.isNotEmpty() && !paneLabel.equals(primaryTitle, ignoreCase = true)) {
                add(paneLabel)
            }
        }
    }
    val secondaryTitle = secondaryParts.joinToString(" · ").takeIf { it.isNotEmpty() }
    val status = agent?.status ?: tab?.status ?: "idle"
    val focused = forceFocused || agent?.focused == true || (agent == null && tab?.focused == true)
    val favKey = favoriteTabStorageKey(tab, agent, key)
    val favorite = if (agent != null) agent.favorite else favKey in localFavorites
    return TerminalTabEntry(
        key = key,
        tab = tab,
        agent = agent,
        workspace = workspace,
        number = tab?.number?.takeIf { it > 0 },
        primaryTitle = primaryTitle,
        secondaryTitle = secondaryTitle,
        status = status,
        focused = focused,
        favorite = favorite,
        paneCount = tab?.paneCount ?: 0,
        cwd = tab?.cwd?.trim()?.takeIf { it.isNotEmpty() },
        zoomed = tab?.zoomed == true,
        hostLabel = agent?.hostLabel ?: tab?.hostLabel ?: workspace?.hostLabel,
        workspaceKey = (tab?.hostId ?: agent?.hostId) to (tab?.workspaceId ?: agent?.workspaceId),
    )
}

fun activeTerminalTabEntry(entries: List<TerminalTabEntry>): TerminalTabEntry? =
    entries.firstOrNull { it.focused }
        ?: entries.firstOrNull { it.workspace?.focused == true }
        ?: entries.firstOrNull()

fun otherBlockedTabCount(entries: List<TerminalTabEntry>, activeKey: String?): Int =
    entries.count { it.key != activeKey && it.status == "blocked" }

/** True when this entry represents a finished tab whose completion has not been acknowledged yet. */
fun isUnreadDoneTerminalTab(entry: TerminalTabEntry, seenDone: Set<String>): Boolean =
    if (entry.agent != null) isUnreadDone(entry.agent, seenDone) else entry.status == "done" && entry.key !in seenDone

/** Smart tabs keep favorites, active (`working`/`blocked`) agents, and unread `done` tabs. */
fun isSmartTerminalTab(entry: TerminalTabEntry, seenDone: Set<String>): Boolean =
    entry.favorite ||
        entry.status == "working" ||
        entry.status == "blocked" ||
        (entry.status == "done" && isUnreadDoneTerminalTab(entry, seenDone))

fun filterTerminalTabEntries(
    entries: List<TerminalTabEntry>,
    smartOnly: Boolean,
    seenDone: Set<String>,
): List<TerminalTabEntry> =
    if (!smartOnly) entries else entries.filter { isSmartTerminalTab(it, seenDone) }

fun otherUnreadDoneTabCount(entries: List<TerminalTabEntry>, activeKey: String?, seenDone: Set<String>): Int =
    entries.count { it.key != activeKey && isUnreadDoneTerminalTab(it, seenDone) }

/** Compresses `/Users/name/...` or `/home/name/...` paths so they stay readable in narrow dropdowns. */
fun shortenTabPath(raw: String?): String? {
    val path = raw?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val normalized = when {
        path == "/Users" || path == "/home" -> path
        path.startsWith("/Users/") -> {
            val rest = path.removePrefix("/Users/")
            val slash = rest.indexOf('/')
            if (slash < 0) "~" else "~" + rest.substring(slash)
        }
        path.startsWith("/home/") -> {
            val rest = path.removePrefix("/home/")
            val slash = rest.indexOf('/')
            if (slash < 0) "~" else "~" + rest.substring(slash)
        }
        else -> path
    }
    val parts = normalized.split('/').filter { it.isNotEmpty() }
    if (parts.size <= 3) return normalized
    return if (normalized.startsWith("~")) {
        "~/…/${parts[parts.lastIndex - 1]}/${parts.last()}"
    } else {
        "…/${parts[parts.lastIndex - 1]}/${parts.last()}"
    }
}

@Composable
private fun localizedStatus(status: String): String = when (status) {
    "working" -> stringResource(R.string.working)
    "blocked" -> stringResource(R.string.blocked)
    "done" -> stringResource(R.string.done)
    else -> stringResource(R.string.status_idle)
}

private fun formatWorkspaceBranch(workspace: Workspace?): String? {
    val label = workspace?.label?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val branch = workspace.branch?.trim()?.takeIf { it.isNotEmpty() }
    return if (branch != null) "$label ($branch)" else label
}

@OptIn(ExperimentalFoundationApi::class, ExperimentalLayoutApi::class)
@Composable
fun TerminalTabDropdown(
    agents: List<Agent>,
    tabs: List<Tab>,
    workspaces: List<Workspace>,
    showHost: Boolean,
    termBg: Color,
    termInk: Color,
    termMuted: Color,
    termBorder: Color,
    openAgent: (Agent) -> Unit,
    focusTab: (Tab) -> Unit,
    renameTab: (Tab, String) -> Unit,
    newTab: () -> Unit,
    modifier: Modifier = Modifier,
    origin: String = "",
    seenDone: Set<String> = emptySet(),
    onMarkSeenDone: (String) -> Unit = {},
    onToggleFavoriteAgent: (Agent) -> Unit = {},
    onDuplicateTab: ((Tab) -> Unit)? = null,
    onCloseTab: ((Tab) -> Unit)? = null,
    onDuplicateAgent: ((Agent) -> Unit)? = null,
    onCloseAgent: ((Agent) -> Unit)? = null,
    hostIds: List<String> = emptyList(),
) {
    val context = LocalContext.current.applicationContext
    val favStore = remember { FavoriteTabStore(context) }
    var localFavorites by remember(origin) { mutableStateOf(favStore.load(origin)) }
    val smartOnly = Prefs.smartTerminalTabs

    val entries = remember(tabs, agents, workspaces, localFavorites) {
        buildTerminalTabEntries(tabs, agents, workspaces, localFavorites)
    }
    val smartEntries = remember(entries, seenDone) {
        filterTerminalTabEntries(entries, smartOnly = true, seenDone = seenDone)
    }
    val displayedEntries = if (smartOnly) smartEntries else entries
    val active = remember(entries) { activeTerminalTabEntry(entries) }
    val activeIndex = remember(entries, active) {
        if (active == null) -1 else entries.indexOfFirst { it.key == active.key }
    }
    val otherWaiting = remember(entries, active) { otherBlockedTabCount(entries, active?.key) }
    val otherUnreadDone = remember(entries, active, seenDone) { otherUnreadDoneTabCount(entries, active?.key, seenDone) }
    val multiWorkspace = remember(entries) {
        entries.map { it.workspaceKey }.distinct().size > 1
    }
    // Empty with one device, which draws no device headers or stripes.
    val hues = remember(entries, hostIds) { deviceStripes(hostIds, entries) }
    val askRename = rememberTabRenamer(renameTab)
    var expanded by remember { mutableStateOf(false) }

    Box(modifier = modifier.padding(horizontal = 6.dp, vertical = 3.dp)) {
        if (active == null) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.small)
                    .background(termInk.copy(alpha = 0.05f))
                    .border(1.dp, termBorder, MaterialTheme.shapes.small)
                    .clickable { newTab() }
                    .padding(horizontal = 10.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Tab, null, Modifier.size(14.dp), tint = termMuted)
                Spacer(Modifier.width(6.dp))
                Text(
                    stringResource(R.string.terminal_tabs_empty),
                    style = MaterialTheme.typography.bodySmall,
                    color = termMuted,
                    modifier = Modifier.weight(1f),
                )
            }
        } else {
            val activeSubtitle = buildActiveSubtitle(
                active = active,
                showHost = showHost,
                shellLabel = stringResource(R.string.terminal_tabs_shell),
                panesLabel = if (active.paneCount > 1) stringResource(R.string.terminal_tabs_panes, active.paneCount) else null,
            )
            val triggerShape = MaterialTheme.shapes.small
            val triggerBorder = if (expanded) Palette.accent.copy(alpha = 0.72f) else termBorder
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(triggerShape)
                    .background(termInk.copy(alpha = 0.06f))
                    .border(1.dp, triggerBorder, triggerShape)
                    .combinedClickable(
                        onClick = { expanded = !expanded },
                        onLongClick = active.tab?.let { tab -> { askRename(tab) } },
                        onLongClickLabel = stringResource(R.string.tab_rename_title),
                    )
                    .padding(horizontal = 8.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Dot(statusColor(active.status))
                Spacer(Modifier.width(6.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(0.dp)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        if (active.number != null) {
                            Text(
                                "#${active.number}",
                                style = MaterialTheme.typography.labelSmall,
                                fontSize = 10.sp,
                                fontFamily = FontFamily.Monospace,
                                color = termMuted,
                            )
                        }
                        Text(
                            active.primaryTitle,
                            style = MaterialTheme.typography.bodySmall,
                            fontWeight = FontWeight.SemiBold,
                            color = termInk,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        if (active.favorite) {
                            Icon(Icons.Rounded.Star, null, Modifier.size(12.dp), tint = Palette.warn)
                        }
                        if (active.status == "blocked" || active.status == "working" || active.status == "done") {
                            MiniStatusPill(localizedStatus(active.status), statusColor(active.status))
                        }
                        if (otherWaiting > 0) {
                            MiniStatusPill(
                                stringResource(R.string.terminal_tabs_waiting_other, otherWaiting),
                                Palette.bad,
                            )
                        }
                        if (otherUnreadDone > 0) {
                            MiniStatusPill(
                                stringResource(R.string.terminal_tabs_unread_other, otherUnreadDone),
                                Palette.good,
                            )
                        }
                    }
                    if (activeSubtitle.isNotEmpty()) {
                        Text(
                            activeSubtitle,
                            style = MaterialTheme.typography.labelSmall,
                            fontSize = 10.sp,
                            color = termMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                if (smartOnly) {
                    Spacer(Modifier.width(4.dp))
                    Icon(
                        Icons.Rounded.AutoAwesome,
                        stringResource(R.string.terminal_tabs_smart),
                        Modifier.size(12.dp),
                        tint = Palette.accent,
                    )
                }
                if (entries.size > 1 && activeIndex >= 0) {
                    Spacer(Modifier.width(4.dp))
                    Text(
                        if (smartOnly) "${smartEntries.size}/${entries.size}" else "${activeIndex + 1}/${entries.size}",
                        style = MaterialTheme.typography.labelSmall,
                        fontSize = 10.sp,
                        fontFamily = FontFamily.Monospace,
                        color = termMuted,
                    )
                }
                Spacer(Modifier.width(2.dp))
                Icon(
                    if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                    stringResource(R.string.terminal_tabs_select),
                    Modifier.size(16.dp),
                    tint = termMuted,
                )
            }
        }

        // The list keeps its order, so the focused row may sit below the fold: scroll to it on open.
        val menuScroll = rememberScrollState()
        var focusedRowY by remember { mutableStateOf<Int?>(null) }
        var scrolledOnOpen by remember { mutableStateOf(false) }
        LaunchedEffect(expanded, focusedRowY) {
            val y = focusedRowY
            when {
                !expanded -> {
                    // A stale position from the last open would win over the new focused row.
                    scrolledOnOpen = false
                    focusedRowY = null
                }
                y != null && !scrolledOnOpen -> {
                    scrolledOnOpen = true
                    // Only when the row is low or off screen, and leave it a third down so the
                    // filter bar and its workspace header stay in view.
                    val viewport = menuScroll.viewportSize
                    if (y > viewport * 2 / 3) menuScroll.scrollTo((y - viewport / 3).coerceAtLeast(0))
                }
            }
        }
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            scrollState = menuScroll,
            shape = Popup.shape,
            containerColor = Popup.color,
            border = Hairline,
            shadowElevation = 8.dp,
            modifier = Modifier.widthIn(min = 300.dp, max = 372.dp).heightIn(max = 460.dp),
        ) {
            TabFilterToggleBar(
                smartOnly = smartOnly,
                smartCount = smartEntries.size,
                allCount = entries.size,
                onSetSmart = { Prefs.setSmartTerminalTabs(context, it) },
            )
            HorizontalDivider(thickness = 0.5.dp, color = Palette.outlineVariant)
            if (smartOnly && displayedEntries.isEmpty()) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        stringResource(R.string.terminal_tabs_smart_empty),
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.muted,
                    )
                    TextButton(onClick = { Prefs.setSmartTerminalTabs(context, false) }) {
                        Text(stringResource(R.string.terminal_tabs_show_all))
                    }
                }
            } else {
                val favoriteCount = displayedEntries.count { it.favorite }
                val headers = rowHeaders(displayedEntries, multiDevice = hues.isNotEmpty(), multiWorkspace = multiWorkspace)
                displayedEntries.forEachIndexed { index, entry ->
                    val header = headers[index]
                    if (header.favorites) FavoritesSectionHeader(count = favoriteCount)
                    val device = entry.workspaceKey.first
                    val hue = hues[device]
                    if (header.device && hue != null) {
                        val label = entry.hostLabel?.takeIf { it.isNotBlank() } ?: device.orEmpty()
                        DeviceSectionHeader(label, hue, hasTopDivider = index > 0)
                    }
                    if (header.workspace) {
                        WorkspaceSectionHeader(
                            workspace = entry.workspace,
                            hostLabel = entry.hostLabel.takeIf { showHost && hue == null },
                            hasTopDivider = index > 0 && !header.device,
                        )
                    }
                    val unread = isUnreadDoneTerminalTab(entry, seenDone)
                    TabDropdownRow(
                        modifier = if (entry.focused) {
                            Modifier.onPlaced { focusedRowY = it.positionInParent().y.toInt() }
                        } else {
                            Modifier
                        },
                        entry = entry,
                        stripe = hues[entry.workspaceKey.first]?.color,
                        unread = unread,
                        showWorkspace = entry.favorite || !multiWorkspace,
                        showHost = showHost && (entry.favorite || !multiWorkspace),
                        onSelect = {
                            expanded = false
                            when {
                                entry.agent != null -> openAgent(entry.agent)
                                entry.tab != null -> {
                                    if (entry.status == "done") onMarkSeenDone(entry.key)
                                    focusTab(entry.tab)
                                }
                            }
                        },
                        onToggleFavorite = {
                            if (entry.agent != null) {
                                onToggleFavoriteAgent(entry.agent)
                            } else {
                                localFavorites = favStore.toggle(origin, favoriteTabStorageKey(entry))
                            }
                        },
                        onRename = entry.tab?.let { tab ->
                            {
                                expanded = false
                                askRename(tab)
                            }
                        },
                        onDuplicate = when {
                            entry.agent != null && onDuplicateAgent != null -> {
                                { expanded = false; onDuplicateAgent(entry.agent) }
                            }
                            entry.tab != null && onDuplicateTab != null -> {
                                { expanded = false; onDuplicateTab(entry.tab) }
                            }
                            else -> null
                        },
                        onClose = when {
                            entry.agent != null && onCloseAgent != null -> {
                                { expanded = false; onCloseAgent(entry.agent) }
                            }
                            entry.tab != null && onCloseTab != null -> {
                                { expanded = false; onCloseTab(entry.tab) }
                            }
                            else -> null
                        },
                        isAgentAction = entry.agent != null,
                    )
                    if (index < displayedEntries.lastIndex) {
                        HorizontalDivider(
                            modifier = Modifier.padding(horizontal = 12.dp),
                            thickness = 0.5.dp,
                            color = Palette.outlineVariant.copy(alpha = 0.6f),
                        )
                    }
                }
            }
            HorizontalDivider(thickness = 1.dp, color = Palette.outlineVariant)
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable {
                        expanded = false
                        newTab()
                    }
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Add, null, Modifier.size(18.dp), tint = Palette.accent)
                Spacer(Modifier.width(8.dp))
                Text(
                    stringResource(R.string.new_tab_action),
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Medium,
                    color = Palette.accent,
                )
            }
        }
    }
}

private fun buildActiveSubtitle(
    active: TerminalTabEntry,
    showHost: Boolean,
    shellLabel: String,
    panesLabel: String?,
): String = buildList {
    formatWorkspaceBranch(active.workspace)?.let { add(it) }
    val detail = active.secondaryTitle ?: if (active.agent == null) shellLabel else null
    if (!detail.isNullOrEmpty()) add(detail)
    shortenTabPath(active.cwd)?.let { add(it) }
    if (!panesLabel.isNullOrEmpty()) add(panesLabel)
    if (showHost) active.hostLabel?.let { add(it) }
}.joinToString(" · ")

@Composable
private fun TabFilterToggleBar(
    smartOnly: Boolean,
    smartCount: Int,
    allCount: Int,
    onSetSmart: (Boolean) -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 7.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TabModeChip(
            label = "${stringResource(R.string.terminal_tabs_smart)} ($smartCount)",
            selected = smartOnly,
            icon = { Icon(Icons.Rounded.AutoAwesome, null, Modifier.size(13.dp), tint = if (smartOnly) Palette.accent else Palette.muted) },
            onClick = { onSetSmart(true) },
            modifier = Modifier.weight(1f),
        )
        TabModeChip(
            label = "${stringResource(R.string.terminal_tabs_all)} ($allCount)",
            selected = !smartOnly,
            icon = { Icon(Icons.Rounded.Tab, null, Modifier.size(13.dp), tint = if (!smartOnly) Palette.accent else Palette.muted) },
            onClick = { onSetSmart(false) },
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
private fun TabModeChip(
    label: String,
    selected: Boolean,
    icon: @Composable () -> Unit,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val bg = if (selected) Palette.accent.copy(alpha = 0.14f) else Palette.surfaceContainerLow
    val border = if (selected) Palette.accent.copy(alpha = 0.55f) else Palette.outlineVariant
    Row(
        modifier
            .clip(RoundedCornerShape(50))
            .background(bg)
            .border(1.dp, border, RoundedCornerShape(50))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon()
        Spacer(Modifier.width(5.dp))
        Text(
            label,
            style = MaterialTheme.typography.labelSmall,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            color = if (selected) Palette.accent else Palette.muted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun FavoritesSectionHeader(count: Int) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(Palette.warn.copy(alpha = 0.08f))
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(Icons.Rounded.Star, null, Modifier.size(13.dp), tint = Palette.warn)
        Text(
            stringResource(R.string.terminal_tabs_favorites),
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.SemiBold,
            color = Palette.warn,
            modifier = Modifier.weight(1f),
        )
        MiniBadge("$count", Palette.warn)
    }
}

@Composable
private fun WorkspaceSectionHeader(
    workspace: Workspace?,
    hostLabel: String?,
    hasTopDivider: Boolean,
) {
    if (hasTopDivider) {
        HorizontalDivider(thickness = 1.dp, color = Palette.outlineVariant)
    }
    Row(
        Modifier
            .fillMaxWidth()
            .background(Palette.canvas.copy(alpha = 0.55f))
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(Icons.Rounded.Workspaces, null, Modifier.size(13.dp), tint = Palette.accent)
        Text(
            formatWorkspaceBranch(workspace) ?: stringResource(R.string.terminal_tabs_select),
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.SemiBold,
            color = Palette.muted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (!hostLabel.isNullOrBlank()) {
            MiniBadge(hostLabel, Palette.muted)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TabDropdownRow(
    modifier: Modifier = Modifier,
    entry: TerminalTabEntry,
    unread: Boolean,
    showWorkspace: Boolean,
    showHost: Boolean,
    onSelect: () -> Unit,
    onToggleFavorite: () -> Unit,
    onRename: (() -> Unit)?,
    onDuplicate: (() -> Unit)? = null,
    onClose: (() -> Unit)? = null,
    isAgentAction: Boolean = false,
    stripe: Color? = null,
) {
    val rowBg = if (entry.focused) Palette.accent.copy(alpha = 0.12f) else Color.Transparent
    Row(
        modifier
            .fillMaxWidth()
            .background(rowBg)
            .drawBehind { if (stripe != null) drawStartStripe(stripe) }
            .clickable(onClick = onSelect)
            .padding(start = 12.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(Modifier.padding(top = 5.dp)) { Dot(statusColor(entry.status)) }
        Spacer(Modifier.width(9.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                if (entry.number != null) {
                    Text(
                        "#${entry.number}",
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        color = Palette.muted,
                    )
                }
                Text(
                    entry.primaryTitle,
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = if (entry.focused) FontWeight.Bold else FontWeight.SemiBold,
                    color = if (entry.focused) Palette.accent else Palette.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                MiniStatusPill(localizedStatus(entry.status), statusColor(entry.status))
                if (unread) {
                    MiniStatusPill(stringResource(R.string.terminal_tabs_unread), Palette.good)
                }
                if (entry.focused) {
                    Icon(Icons.Default.Check, null, Modifier.size(15.dp), tint = Palette.accent)
                }
            }

            val roleOrTitle = entry.secondaryTitle ?: if (entry.agent == null) stringResource(R.string.terminal_tabs_shell) else null
            if (!roleOrTitle.isNullOrEmpty()) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    Icon(
                        if (entry.agent != null) Icons.Rounded.SmartToy else Icons.Rounded.Tab,
                        null,
                        Modifier.size(12.dp),
                        tint = Palette.muted,
                    )
                    Text(
                        roleOrTitle,
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.muted,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            val shortPath = shortenTabPath(entry.cwd)
            val wsText = if (showWorkspace) formatWorkspaceBranch(entry.workspace) else null
            val hasMeta = wsText != null || shortPath != null || entry.paneCount > 1 || entry.zoomed || (showHost && entry.hostLabel != null)
            if (hasMeta) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    if (wsText != null) {
                        MiniBadge(wsText, Palette.muted)
                    }
                    if (shortPath != null) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                            Icon(Icons.Rounded.FolderOpen, null, Modifier.size(11.dp), tint = Palette.muted)
                            Text(
                                shortPath,
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.muted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    if (entry.paneCount > 1) {
                        MiniBadge(stringResource(R.string.terminal_tabs_panes, entry.paneCount), Palette.muted)
                    }
                    if (entry.zoomed) {
                        MiniBadge(stringResource(R.string.terminal_tabs_zoomed), Palette.accent)
                    }
                    if (showHost && entry.hostLabel != null) {
                        MiniBadge(entry.hostLabel, Palette.accent)
                    }
                }
            }
        }
        IconButton(onClick = onToggleFavorite, modifier = Modifier.size(30.dp)) {
            Icon(
                if (entry.favorite) Icons.Rounded.Star else Icons.Rounded.StarBorder,
                stringResource(if (entry.favorite) R.string.terminal_tabs_unfavorite else R.string.terminal_tabs_favorite),
                Modifier.size(16.dp),
                tint = if (entry.favorite) Palette.warn else Palette.muted,
            )
        }
        if (onRename != null || onDuplicate != null || onClose != null) {
            var actionsOpen by remember { mutableStateOf(false) }
            Box {
                IconButton(onClick = { actionsOpen = true }, modifier = Modifier.size(30.dp)) {
                    Icon(Icons.Default.MoreVert, stringResource(R.string.more_options), Modifier.size(16.dp), tint = Palette.muted)
                }
                SaasMenu(expanded = actionsOpen, onDismissRequest = { actionsOpen = false }) {
                    if (onRename != null) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.tab_rename_title)) },
                            leadingIcon = { Icon(Icons.Default.Edit, null, tint = Palette.muted) },
                            onClick = { actionsOpen = false; onRename() },
                        )
                    }
                    if (onDuplicate != null) {
                        DropdownMenuItem(
                            text = { Text(stringResource(if (isAgentAction) R.string.duplicate_agent else R.string.duplicate_tab)) },
                            leadingIcon = { Icon(Icons.Rounded.ContentCopy, null, tint = Palette.muted) },
                            onClick = { actionsOpen = false; onDuplicate() },
                        )
                    }
                    if (onClose != null) {
                        DropdownMenuItem(
                            text = { Text(stringResource(if (isAgentAction) R.string.close_agent else R.string.close_tab), color = Palette.bad) },
                            leadingIcon = { Icon(Icons.Rounded.Close, null, tint = Palette.bad) },
                            onClick = { actionsOpen = false; onClose() },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun MiniStatusPill(text: String, color: Color) {
    Text(
        text,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.SemiBold,
        color = color,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier
            .clip(RoundedCornerShape(50))
            .background(color.copy(alpha = 0.14f))
            .padding(horizontal = 6.dp, vertical = 1.dp),
    )
}

@Composable
private fun MiniBadge(text: String, color: Color) {
    Text(
        text,
        style = MaterialTheme.typography.labelSmall,
        color = color,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier
            .clip(RoundedCornerShape(4.dp))
            .background(color.copy(alpha = 0.10f))
            .padding(horizontal = 5.dp, vertical = 1.dp),
    )
}
