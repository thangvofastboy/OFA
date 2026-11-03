package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** What the agents screen asks Home to do on the computer. */
class DeskActions(
    val openAgent: (Agent) -> Unit,
    val focusWorkspace: (Workspace) -> Unit,
    val focusTab: (Tab) -> Unit,
    val run: (Desk) -> Unit,
    /** A new tab, then `claude` typed into it. */
    val newAgent: () -> Unit,
    val prompt: (Agent, String) -> Unit,
)

/**
 * Each workspace with its tabs and agents. Tapping one switches the computer
 * to it; an agent opens its terminal; the arrow sends it a prompt in place.
 */
@Composable
fun AgentsTab(agents: Agents, actions: DeskActions) {
    var prompting by remember { mutableStateOf<Agent?>(null) }
    val byWorkspace = remember(agents) { agents.agents.groupBy { it.workspaceId } }
    val tabsBy = remember(agents) { agents.tabs.groupBy { it.workspaceId } }
    LazyColumn(contentPadding = PaddingValues(start = 12.dp, top = 12.dp, end = 12.dp, bottom = 12.dp + bottomClearance()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item { CreateRow(actions) }
        if (agents.workspaces.isEmpty()) item { Empty(stringResource(R.string.agents_empty)) }
        items(agents.workspaces, key = { it.id ?: it.label }) { workspace ->
            WorkspaceCard(
                workspace,
                tabsBy[workspace.id].orEmpty(),
                byWorkspace[workspace.id].orEmpty(),
                actions,
            ) { prompting = it }
        }
    }
    prompting?.let { agent -> PromptDialog(agent, dismiss = { prompting = null }) { actions.prompt(agent, it) } }
}

@Composable
private fun CreateRow(actions: DeskActions) {
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        @Composable
        fun create(label: Int, act: () -> Unit) = AssistChip(
            onClick = act,
            label = { Text(stringResource(label)) },
            leadingIcon = { Icon(Icons.Default.Add, null, Modifier.size(16.dp)) },
            colors = AssistChipDefaults.assistChipColors(containerColor = Palette.raised),
        )
        create(R.string.new_agent, actions.newAgent)
        create(R.string.new_tab) { actions.run(Desk.Tab) }
        create(R.string.new_workspace) { actions.run(Desk.Workspace) }
        create(R.string.split_right) { actions.run(Desk.SplitRight) }
        create(R.string.split_down) { actions.run(Desk.SplitDown) }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WorkspaceCard(
    workspace: Workspace,
    tabs: List<Tab>,
    agents: List<Agent>,
    actions: DeskActions,
    prompt: (Agent) -> Unit,
) {
    Panel {
        Row(
            Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).clickable { actions.focusWorkspace(workspace) },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    workspace.label,
                    fontWeight = FontWeight.SemiBold,
                    color = if (workspace.focused) Palette.accent else Palette.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                workspace.branch?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 1) }
            }
            Badge(workspace.status)
        }
        if (tabs.size > 1) {
            Spacer(Modifier.size(8.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                tabs.forEach { tab ->
                    FilterChip(
                        selected = tab.focused,
                        onClick = { actions.focusTab(tab) },
                        label = { Text(tab.label.ifEmpty { "${tab.number}" }, maxLines = 1) },
                        leadingIcon = { Dot(statusColor(tab.status)) },
                    )
                }
            }
        }
        agents.forEach { agent ->
            Spacer(Modifier.size(8.dp))
            AgentRow(agent, open = { actions.openAgent(agent) }, prompt = { prompt(agent) })
        }
    }
}

@Composable
private fun AgentRow(agent: Agent, open: () -> Unit, prompt: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.small)
            .background(if (agent.focused) MaterialTheme.colorScheme.primaryContainer else Palette.raised)
            .clickable(onClick = open)
            .padding(start = 12.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(statusColor(agent.status))
        Spacer(Modifier.size(10.dp))
        Column(Modifier.weight(1f)) {
            Text(agent.label, maxLines = 1, overflow = TextOverflow.Ellipsis)
            agent.title?.takeIf { it != agent.label }?.let {
                Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        IconButton(onClick = prompt) { Icon(Icons.AutoMirrored.Filled.Send, stringResource(R.string.send_prompt), tint = Palette.muted) }
        Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, stringResource(R.string.open_terminal), tint = Palette.muted)
        Spacer(Modifier.size(8.dp))
    }
}

/** A prompt for one agent, typed into its pane where it is; focus stays put. */
@Composable
private fun PromptDialog(agent: Agent, dismiss: () -> Unit, send: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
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
    val byWorkspace = remember(agents) { agents.agents.groupBy { it.workspaceId } }
    val tabsBy = remember(agents) { agents.tabs.groupBy { it.workspaceId } }
    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Palette.card) {
        LazyColumn(Modifier.navigationBarsPadding(), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp)) {
            item {
                Text(stringResource(R.string.quick_switch), style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.size(8.dp))
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    AssistChip(onClick = { actions.run(Desk.PreviousTab); dismiss() }, label = { Text(stringResource(R.string.previous_tab)) })
                    AssistChip(onClick = { actions.run(Desk.NextTab); dismiss() }, label = { Text(stringResource(R.string.next_tab)) })
                }
            }
            items(agents.workspaces, key = { it.id ?: it.label }) { workspace ->
                Column(Modifier.padding(vertical = 8.dp)) {
                    Text(
                        workspace.label,
                        fontWeight = FontWeight.SemiBold,
                        color = if (workspace.focused) Palette.accent else Palette.text,
                        modifier = Modifier.fillMaxWidth().clickable { actions.focusWorkspace(workspace); dismiss() }.padding(vertical = 4.dp),
                    )
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        tabsBy[workspace.id].orEmpty().forEach { tab ->
                            FilterChip(
                                selected = tab.focused,
                                onClick = { actions.focusTab(tab); dismiss() },
                                label = { Text(tab.label.ifEmpty { "${tab.number}" }, maxLines = 1) },
                            )
                        }
                        byWorkspace[workspace.id].orEmpty().forEach { agent ->
                            AssistChip(
                                onClick = { actions.openAgent(agent); dismiss() },
                                label = { Text(agent.label, maxLines = 1) },
                                leadingIcon = { Dot(statusColor(agent.status)) },
                                colors = AssistChipDefaults.assistChipColors(
                                    containerColor = if (agent.focused) MaterialTheme.colorScheme.primaryContainer else Palette.raised,
                                ),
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
        Modifier.clip(CircleShape).background(color.copy(alpha = 0.14f)).padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(color)
        Spacer(Modifier.size(6.dp))
        Text(status, style = MaterialTheme.typography.labelMedium, color = color)
    }
}
