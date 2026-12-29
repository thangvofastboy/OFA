package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.ChevronLeft
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.CreateNewFolder
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.HorizontalSplit
import androidx.compose.material.icons.rounded.NotificationsNone
import androidx.compose.material.icons.rounded.NotificationsOff
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material.icons.rounded.VerticalSplit
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Public
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** What the agents screen asks Home to do on the computer. */
class DeskActions(
    val openAgent: (Agent) -> Unit,
    val focusWorkspace: (Workspace) -> Unit,
    val focusTab: (Tab) -> Unit,
    /** Renames a tab; `name` is already [tabName]-checked. */
    val rename: (Tab, String) -> Unit,
    /** Renames a workspace, given as [renamable]'s tab; `name` is already [tabName]-checked. */
    val renameWorkspace: (Tab, String) -> Unit = { _, _ -> },
    /** Renames an agent's pane, given as [renamablePane]'s tab; `name` is already [tabName]-checked. */
    val renamePane: (Tab, String) -> Unit = { _, _ -> },
    /** Opens the worktree notes dialog for a workspace. */
    val worktreeNotes: (Workspace) -> Unit = {},
    val canNotes: Boolean = false,
    /** Starts a worktree from a workspace's repository; the branch is [branchName]-checked, empty for Herdr's. */
    val newWorktree: (Workspace, String) -> Unit = { _, _ -> },
    val run: (Desk) -> Unit,
    /** Opens the dialog to create and focus a new tab (optionally named). */
    val newTab: () -> Unit,
    /** A new tab, then `claude` typed into it. */
    val newAgent: () -> Unit,
    val prompt: (Agent, String) -> Unit,
    /** Stars or unstars an agent on the computer. */
    val favorite: (Agent) -> Unit,
    val duplicateAgent: (Agent) -> Unit = {},
    val closeAgent: (Agent) -> Unit = {},
    val duplicateTab: (Tab) -> Unit = {},
    val closeTab: (Tab) -> Unit = {},
    /** Reads the panes' sub-agents on the computer with the given terminal secret; [subAgentsServer], [subAgentsToken] and [subAgentsSecret] key its stops. */
    val subAgents: suspend (List<String>, String?) -> Map<String, List<ActivityJob>> = { _, _ -> emptyMap() },
    val subAgentsServer: String = "",
    val subAgentsToken: String? = null,
    val subAgentsSecret: String? = null,
    /** Reads the bottom of these agents' screens for the grid, in the order asked; null where the computer is not asked. */
    val peek: (suspend (List<PeekAsk>, String?) -> List<PeekPane>)? = null,
)

/**
 * The workspaces, to manage: each with its tabs and agents, and the actions
 * that open a workspace, a tab or a split. Tapping one switches the computer
 * to it; an agent opens its terminal; the arrow sends it a prompt in place.
 */
@Composable
fun WorkspacesTab(agents: Agents, actions: DeskActions) {
    var prompting by remember { mutableStateOf<Agent?>(null) }
    val askRename = rememberTabRenamer(actions.rename)
    val askWorkspaceRename = rememberTabRenamer(actions.renameWorkspace, R.string.workspace_rename_title)
    val askPaneRename = rememberTabRenamer(actions.renamePane, R.string.pane_rename_title)
    val showHost = agents.hosts.size > 1
    val byWorkspace = remember(agents) { agents.agents.groupBy { it.hostId to it.workspaceId } }
    val tabsBy = remember(agents) { agents.tabs.groupBy { it.hostId to it.workspaceId } }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = readablePadding(horizontal = 12.dp, top = 12.dp, bottom = 12.dp + bottomClearance()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item { CreateRow(actions) }
        item { RenameHint(agents.tabs.size) }
        if (agents.workspaces.isEmpty()) item { Empty(stringResource(R.string.agents_empty)) }
        itemsIndexed(agents.workspaces, key = { index, it -> "${it.hostId.orEmpty()}:${it.id ?: "label:${it.label}:$index"}" }) { _, workspace ->
            WorkspaceCard(
                workspace,
                tabsBy[workspace.hostId to workspace.id].orEmpty(),
                byWorkspace[workspace.hostId to workspace.id].orEmpty(),
                showHost,
                actions,
                askRename,
                askWorkspaceRename,
                askPaneRename,
            ) { prompting = it }
        }
    }
    prompting?.let { agent -> PromptDialog(agent, dismiss = { prompting = null }) { actions.prompt(agent, it) } }
}

@Composable
private fun CreateRow(actions: DeskActions) {
    Row(Modifier.horizontalScroll(rememberScrollState()).padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        @Composable
        fun create(label: Int, icon: ImageVector, act: () -> Unit) = GlassChip(
            stringResource(label),
            act,
            leading = { Icon(icon, null, Modifier.size(16.dp), tint = Palette.accent) },
        )
        create(R.string.new_agent, Icons.Rounded.SmartToy, actions.newAgent)
        create(R.string.new_tab, Icons.Rounded.Tab, actions.newTab)
        create(R.string.new_workspace, Icons.Rounded.CreateNewFolder) { actions.run(Desk.Workspace) }
        create(R.string.split_right, Icons.Rounded.VerticalSplit) { actions.run(Desk.SplitRight) }
        create(R.string.split_down, Icons.Rounded.HorizontalSplit) { actions.run(Desk.SplitDown) }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WorkspaceCard(
    workspace: Workspace,
    tabs: List<Tab>,
    agents: List<Agent>,
    showHost: Boolean,
    actions: DeskActions,
    askRename: (Tab) -> Unit,
    askWorkspaceRename: (Tab) -> Unit,
    askPaneRename: (Tab) -> Unit,
    prompt: (Agent) -> Unit,
) {
    val renameLabel = stringResource(R.string.workspace_rename_title)
    var branching by remember { mutableStateOf(false) }
    if (branching) {
        NewWorktreeDialog(workspace, dismiss = { branching = false }) { branch ->
            branching = false
            actions.newWorktree(workspace, branch)
        }
    }
    Panel {
        Row(
            Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).combinedClickable(
                onClick = { actions.focusWorkspace(workspace) },
                onLongClick = renamable(workspace)?.let { tab -> { askWorkspaceRename(tab) } },
                onLongClickLabel = renameLabel,
            ),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        workspace.label,
                        fontWeight = FontWeight.SemiBold,
                        color = if (workspace.focused) Palette.accent else Palette.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (showHost) workspace.hostLabel?.let { StatusPill(it, Palette.accent) }
                }
                workspace.branch?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
            if (actions.canNotes && !workspace.id.isNullOrEmpty()) {
                IconButton({ actions.worktreeNotes(workspace) }) {
                    Icon(Icons.Rounded.Description, stringResource(R.string.pc_worktree_notes), tint = Palette.muted)
                }
            }
            if (canBranch(workspace)) {
                IconButton({ branching = true }) {
                    Icon(Icons.Rounded.AccountTree, stringResource(R.string.new_worktree_action), tint = Palette.muted)
                }
            }
            Badge(workspace.status)
        }
        if (tabs.size > 1) {
            Spacer(Modifier.size(8.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                tabs.forEach { tab ->
                    GlassChip(
                        tab.label.ifEmpty { "${tab.number}" },
                        { actions.focusTab(tab) },
                        selected = tab.focused,
                        leading = { Dot(statusColor(tab.status)) },
                        onLongClick = { askRename(tab) },
                        longClickLabel = stringResource(R.string.tab_rename_title),
                    )
                }
            }
        }
        agents.forEach { agent ->
            Spacer(Modifier.size(8.dp))
            AgentRow(
                agent = agent,
                open = { actions.openAgent(agent) },
                prompt = { prompt(agent) },
                star = { actions.favorite(agent) },
                duplicate = { actions.duplicateAgent(agent) },
                close = { actions.closeAgent(agent) },
                rename = renamablePane(agent)?.let { target -> { askPaneRename(target) } },
            )
        }
    }
}

@Composable
private fun AgentRow(
    agent: Agent,
    open: () -> Unit,
    prompt: () -> Unit,
    star: () -> Unit,
    duplicate: (() -> Unit)? = null,
    close: (() -> Unit)? = null,
    rename: (() -> Unit)? = null,
    unread: Boolean = false,
) {
    val isFocused = agent.focused
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(if (isFocused) Palette.accentSoft else Palette.surfaceContainerLow)
            .border(if (isFocused) BorderStroke(1.dp, Palette.accent.copy(alpha = 0.6f)) else Hairline, shape)
            .clickable(onClick = open)
            .padding(start = 12.dp, top = 8.dp, bottom = 8.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(statusColor(agent.status))
        Spacer(Modifier.size(10.dp))
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    agent.label,
                    fontWeight = if (isFocused || unread) FontWeight.SemiBold else FontWeight.Medium,
                    color = if (isFocused) Palette.accent else Palette.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (unread) Dot(Palette.accent)
            }
            agent.title?.takeIf { it != agent.label }?.let {
                Spacer(Modifier.height(2.dp))
                Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        IconButton(onClick = star) {
            if (agent.favorite) Icon(Icons.Rounded.Star, stringResource(R.string.favorite_remove), tint = Palette.accent)
            else Icon(Icons.Rounded.StarBorder, stringResource(R.string.favorite_add), tint = Palette.muted)
        }
        val context = androidx.compose.ui.platform.LocalContext.current
        val muted = agent.paneId in Prefs.mutedAgents
        var menuOpen by remember { mutableStateOf(false) }
        IconButton(onClick = prompt) { Icon(Icons.AutoMirrored.Filled.Send, stringResource(R.string.send_prompt), tint = Palette.muted) }
        Box {
            IconButton(onClick = { menuOpen = true }) {
                Icon(Icons.Default.MoreVert, stringResource(R.string.more_options), tint = Palette.muted)
            }
            TintedMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                item(
                    R.string.agent_mute,
                    if (muted) Icons.Rounded.NotificationsNone else Icons.Rounded.NotificationsOff,
                    text = if (muted) R.string.agent_unmute else R.string.agent_mute,
                ) { Prefs.toggleMutedAgent(context, agent.paneId) }
                item(R.string.pane_rename_title, Icons.Rounded.Edit, visible = rename != null) { rename?.invoke() }
                item(R.string.duplicate_agent, Icons.Rounded.ContentCopy, visible = duplicate != null) { duplicate?.invoke() }
                item(R.string.close_agent, Icons.Rounded.Close, danger = true, visible = close != null) { close?.invoke() }
            }
        }
        Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, stringResource(R.string.open_terminal), tint = Palette.muted)
        Spacer(Modifier.size(8.dp))
    }
}

/** A prompt for one agent, typed into its pane where it is; focus stays put. */
@Composable
internal fun PromptDialog(agent: Agent, dismiss: () -> Unit, send: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(agent.label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        text = {
            OutlinedTextField(
                text, { text = it }, Modifier.fillMaxWidth(),
                placeholder = { Text(stringResource(R.string.prompt_hint)) },
                minLines = 3,
            )
        },
        dismissButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(onClick = { send(text); dismiss() }, enabled = text.isNotBlank()) { Text(stringResource(R.string.send)) }
        },
    )
}

/** Every workspace, tab and agent in one sheet, to jump to with a tap. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun QuickSwitcher(agents: Agents, actions: DeskActions, dismiss: () -> Unit) {
    val askRename = rememberTabRenamer(actions.rename)
    val showHost = agents.hosts.size > 1
    val byWorkspace = remember(agents) { favoritesFirst(agents.agents).groupBy { it.hostId to it.workspaceId } }
    val tabsBy = remember(agents) { agents.tabs.groupBy { it.hostId to it.workspaceId } }
    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        LazyColumn(Modifier.navigationBarsPadding(), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp)) {
            item {
                Text(stringResource(R.string.quick_switch), style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.size(8.dp))
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GlassChip(
                        stringResource(R.string.previous_tab),
                        { actions.run(Desk.PreviousTab); dismiss() },
                        leading = { Icon(Icons.Rounded.ChevronLeft, null, Modifier.size(16.dp), tint = Palette.accent) },
                    )
                    GlassChip(
                        stringResource(R.string.next_tab),
                        { actions.run(Desk.NextTab); dismiss() },
                        leading = { Icon(Icons.Rounded.ChevronRight, null, Modifier.size(16.dp), tint = Palette.accent) },
                    )
                }
            }
            itemsIndexed(agents.workspaces, key = { index, it -> "${it.hostId.orEmpty()}:${it.id ?: "label:${it.label}:$index"}" }) { _, workspace ->
                Column(Modifier.padding(vertical = 8.dp)) {
                    Row(
                        Modifier.fillMaxWidth().clickable { actions.focusWorkspace(workspace); dismiss() }.padding(vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            workspace.label,
                            fontWeight = FontWeight.SemiBold,
                            color = if (workspace.focused) Palette.accent else Palette.text,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        if (showHost) workspace.hostLabel?.let { StatusPill(it, Palette.accent) }
                    }
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        tabsBy[workspace.hostId to workspace.id].orEmpty().forEach { tab ->
                            GlassChip(
                                tab.label.ifEmpty { "${tab.number}" },
                                { actions.focusTab(tab); dismiss() },
                                selected = tab.focused,
                                onLongClick = { askRename(tab) },
                                longClickLabel = stringResource(R.string.tab_rename_title),
                            )
                        }
                        byWorkspace[workspace.hostId to workspace.id].orEmpty().forEach { agent ->
                            GlassChip(
                                agent.label,
                                { actions.openAgent(agent); dismiss() },
                                selected = agent.focused,
                                leading = { Dot(statusColor(agent.status)) },
                            )
                        }
                    }
                }
            }
        }
    }
}

fun statusColor(status: String) = when (status) {
    "working" -> Palette.good
    "blocked" -> Palette.bad
    "done" -> Palette.accent
    else -> Palette.muted
}

@Composable
private fun Badge(status: String) {
    val color = statusColor(status)
    Row(
        Modifier
            .clip(RoundedCornerShape(50))
            .background(color.copy(alpha = 0.15f))
            .border(1.dp, color.copy(alpha = 0.35f), RoundedCornerShape(50))
            .padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(color)
        Spacer(Modifier.size(6.dp))
        Text(status, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.SemiBold, color = color)
    }
}

/** Every agent in one list, whatever its workspace: open one, or send it a prompt. */
@Composable
fun AgentsTab(agents: Agents, actions: DeskActions, seenDone: Set<String> = emptySet(), grid: GridReturn? = null) {
    var prompting by remember { mutableStateOf<Agent?>(null) }
    val askPaneRename = rememberTabRenamer(actions.renamePane, R.string.pane_rename_title)
    val context = LocalContext.current
    var look by remember { mutableStateOf(TermLook.loadAgentList(context)) }
    fun change(next: AgentListLook) {
        look = next
        TermLook.saveAgentList(context, next)
    }
    val listed = remember(agents, look) { listedAgents(agents.agents, look) }
    val top: @Composable () -> Unit = { AgentsTop(actions, grid?.let { g -> { view: AgentView -> g.show(context, view) } }, grid?.view) }
    val controls: @Composable () -> Unit = { AgentListControls(look, doneCount(agents.agents), ::change) }
    val empty = when {
        agents.agents.isEmpty() -> R.string.agents_none
        listed.isEmpty() -> R.string.agents_none_match
        else -> null
    }
    if (grid != null && grid.view == AgentView.Grid) {
        val flat = remember(listed) { listed.flatMap { it.second } }
        AgentGrid(agents, flat, look, grid, actions) {
            item(key = GridHeader.Top, span = { GridItemSpan(maxLineSpan) }) { top() }
            if (agents.agents.isNotEmpty()) item(key = GridHeader.Controls, span = { GridItemSpan(maxLineSpan) }) { controls() }
            empty?.let { item(key = GridHeader.Empty, span = { GridItemSpan(maxLineSpan) }) { Empty(stringResource(it)) } }
        }
        return
    }
    val showHost = agents.hosts.size > 1
    val subAgents = rememberSubAgents(agents, listed.flatMap { it.second }, actions)
    val workspaceName = remember(agents) { agents.workspaces.associate { (it.hostId to it.id) to it.label } }
    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = readablePadding(horizontal = 12.dp, top = 12.dp, bottom = 12.dp + bottomClearance()),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        item { top() }
        if (agents.agents.isNotEmpty()) {
            item(key = "controls") { controls() }
        }
        empty?.let { item { Empty(stringResource(it)) } }
        // By default those waiting on the user first, then the busy ones, then the rest.
        listed.forEach { (group, members) ->
            if (group != null) item(key = "g:${group.name}") {
                Row(Modifier.padding(start = 6.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(8.dp).background(statusColor(group.status), CircleShape))
                    Spacer(Modifier.size(8.dp))
                    Text(
                        "${stringResource(group.title)} · ${members.size}",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = Palette.muted,
                    )
                }
            }
            val uniqueMembers = members.distinctBy { it.hostId.orEmpty() to it.paneId }
            items(uniqueMembers, key = { "${it.hostId.orEmpty()}:${it.paneId}" }) { agent ->
                Column {
                    val ws = workspaceName[agent.hostId to agent.workspaceId]
                    val subtitle = listOfNotNull(ws, agent.hostLabel.takeIf { showHost }).joinToString(" · ")
                    if (subtitle.isNotEmpty()) {
                        Text(subtitle, style = MaterialTheme.typography.labelSmall, color = Palette.muted, modifier = Modifier.padding(start = 6.dp, bottom = 2.dp))
                    }
                    AgentRow(
                        agent = agent,
                        open = { actions.openAgent(agent) },
                        prompt = { prompting = agent },
                        star = { actions.favorite(agent) },
                        duplicate = { actions.duplicateAgent(agent) },
                        close = { actions.closeAgent(agent) },
                        rename = renamablePane(agent)?.let { target -> { askPaneRename(target) } },
                        unread = isUnreadDone(agent, seenDone),
                    )
                    subAgents.Rows(agent, agents.hosts)
                }
            }
        }
    }
    prompting?.let { agent -> PromptDialog(agent, dismiss = { prompting = null }) { actions.prompt(agent, it) } }
}

/**
 * The hidden side panel, as the computer's left sidebar: each workspace with
 * its tabs and agents, a tap away. It also leads back to the list of computers.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Sidebar(agents: Agents, actions: DeskActions, computers: () -> Unit, browser: (() -> Unit)?, close: () -> Unit) {
    val askRename = rememberTabRenamer(actions.rename)
    val showHost = agents.hosts.size > 1
    val byWorkspace = remember(agents) { agents.agents.groupBy { it.hostId to it.workspaceId } }
    val tabsBy = remember(agents) { agents.tabs.groupBy { it.hostId to it.workspaceId } }
    LazyColumn(
        Modifier.statusBarsPadding().navigationBarsPadding(),
        contentPadding = PaddingValues(12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        item { RenameHint(agents.tabs.size) }
        item {
            Row(
                Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).clickable { close(); computers() }.padding(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Computer, null, tint = Palette.accent)
                Spacer(Modifier.size(12.dp))
                Text(stringResource(R.string.servers_title), fontWeight = FontWeight.SemiBold)
            }
            if (browser != null) Row(
                Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).clickable { close(); browser() }.padding(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Public, null, tint = Palette.accent)
                Spacer(Modifier.size(12.dp))
                Text(stringResource(R.string.browser), fontWeight = FontWeight.SemiBold)
            }
            Spacer(Modifier.size(6.dp))
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GlassChip(stringResource(R.string.new_workspace), { actions.run(Desk.Workspace); close() }, leading = { Icon(Icons.Rounded.CreateNewFolder, null, Modifier.size(16.dp), tint = Palette.accent) })
                GlassChip(stringResource(R.string.new_tab), { actions.newTab(); close() }, leading = { Icon(Icons.Rounded.Tab, null, Modifier.size(16.dp), tint = Palette.accent) })
            }
        }
        itemsIndexed(agents.workspaces, key = { index, it -> "${it.hostId.orEmpty()}:${it.id ?: "label:${it.label}:$index"}" }) { _, workspace ->
            Column(Modifier.padding(top = 8.dp)) {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(MaterialTheme.shapes.small)
                        .background(if (workspace.focused) MaterialTheme.colorScheme.primaryContainer else Palette.card)
                        .clickable { actions.focusWorkspace(workspace); close() }
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Dot(statusColor(workspace.status))
                    Spacer(Modifier.size(10.dp))
                    Column(Modifier.weight(1f)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(
                                workspace.label,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            if (showHost) workspace.hostLabel?.let { StatusPill(it, Palette.accent) }
                        }
                        workspace.branch?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    }
                }
                tabsBy[workspace.hostId to workspace.id].orEmpty().forEach { tab ->
                    SideRow(
                        Icons.Rounded.Tab,
                        tab.label.ifEmpty { "${tab.number}" },
                        tab.focused,
                        statusColor(tab.status),
                        hold = { askRename(tab) },
                        holdLabel = stringResource(R.string.tab_rename_title),
                    ) {
                        actions.focusTab(tab)
                        close()
                    }
                }
                byWorkspace[workspace.hostId to workspace.id].orEmpty().forEach { agent ->
                    SideRow(Icons.Rounded.SmartToy, agent.label, agent.focused, statusColor(agent.status)) {
                        actions.openAgent(agent)
                        close()
                    }
                }
            }
        }
    }
}

@Composable
private fun SideRow(
    icon: ImageVector,
    label: String,
    focused: Boolean,
    status: androidx.compose.ui.graphics.Color,
    hold: (() -> Unit)? = null,
    holdLabel: String? = null,
    open: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 18.dp, top = 2.dp)
            .clip(MaterialTheme.shapes.small)
            .background(if (focused) Palette.raised else androidx.compose.ui.graphics.Color.Transparent)
            .combinedClickable(onClick = open, onLongClick = hold, onLongClickLabel = holdLabel)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, Modifier.size(16.dp), tint = Palette.muted)
        Spacer(Modifier.size(10.dp))
        Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f), color = if (focused) Palette.text else Palette.muted)
        Dot(status)
    }
}

/** The agents along the top of the terminal: tap one to show its terminal. */
@Composable
fun AgentStrip(agents: List<Agent>, tabs: List<Tab>, open: (Agent) -> Unit, holdLabel: String? = null, hold: ((Agent) -> Unit)? = null) {
    val uniqueAgents = remember(agents) { agents.distinctBy { it.hostId.orEmpty() to it.paneId } }
    if (uniqueAgents.isEmpty()) return
    androidx.compose.foundation.lazy.LazyRow(
        contentPadding = PaddingValues(horizontal = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.padding(vertical = 6.dp),
    ) {
        items(uniqueAgents, key = { "${it.hostId.orEmpty()}:${it.paneId}" }) { agent ->
            GlassChip(
                chipLabel(agent, tabs),
                { open(agent) },
                selected = agent.focused,
                leading = { Dot(statusColor(agent.status)) },
                onLongClick = hold?.let { { it(agent) } },
                longClickLabel = holdLabel,
            )
        }
    }
}

/** An agent's chip: its tab's name with the agent after it, or the agent alone when the tab has none. */
fun chipLabel(agent: Agent, tabs: List<Tab>): String {
    val tab = tabs.firstOrNull { it.id == agent.tabId && it.id.isNotEmpty() && it.hostId == agent.hostId }?.label?.trim().orEmpty()
    return when {
        tab.isEmpty() || tab.equals(agent.label, ignoreCase = true) -> agent.label
        else -> "$tab · ${agent.label}"
    }
}

/** New agent, and the List/Grid switch where the tab has a grid. */
@Composable
private fun AgentsTop(actions: DeskActions, switch: ((AgentView) -> Unit)?, view: AgentView?) {
    Row(Modifier.padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        GlassChip(
            stringResource(R.string.new_agent),
            actions.newAgent,
            leading = { Icon(Icons.Rounded.SmartToy, null, Modifier.size(16.dp), tint = FeatureHue.Agents.color) },
        )
        Spacer(Modifier.weight(1f))
        if (switch != null) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                AgentView.entries.forEach { option ->
                    GlassChip(stringResource(option.label), { switch(option) }, selected = view == option)
                }
            }
        }
    }
}

/** The filter chips, the sort chips, and how many agents finished. */
@Composable
private fun AgentListControls(look: AgentListLook, done: Int, change: (AgentListLook) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AgentFilter.entries.forEach { filter ->
                GlassChip(stringResource(filter.label), { change(look.copy(filter = filter)) }, selected = look.filter == filter)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                AgentSort.entries.forEach { sort ->
                    GlassChip(stringResource(sort.label), { change(look.copy(sort = sort)) }, selected = look.sort == sort)
                }
            }
            if (done > 0) {
                Spacer(Modifier.size(8.dp))
                Box(Modifier.size(8.dp).background(Palette.accent, CircleShape))
                Spacer(Modifier.size(6.dp))
                Text(
                    stringResource(R.string.agents_done_count, done),
                    style = MaterialTheme.typography.labelMedium,
                    color = Palette.accent,
                )
            }
        }
    }
}

/** How the Agents tab groups agents, in the order it shows them. */
enum class AgentGroup(val status: String, val title: Int) {
    Waiting("blocked", R.string.group_waiting),
    Working("working", R.string.group_working),
    Done("done", R.string.group_done),
    Idle("idle", R.string.group_idle),
}

/** `agents` by group, waiting first, starred first in each, empty groups left out; an unknown status counts as idle. */
fun agentGroups(agents: List<Agent>): List<Pair<AgentGroup, List<Agent>>> {
    val by = favoritesFirst(agents).groupBy { agent -> AgentGroup.entries.firstOrNull { it.status == agent.status } ?: AgentGroup.Idle }
    return AgentGroup.entries.mapNotNull { group -> by[group]?.let { group to it } }
}
