package io.github.thangvofastboy.ofa.remote

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Difference
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.PauseCircle
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** A different shape per state group, so colour is never the only cue. */
internal fun AgentTaskState.icon(): ImageVector = when (this) {
    AgentTaskState.DONE -> Icons.Rounded.CheckCircle
    AgentTaskState.RUNNING -> Icons.Rounded.Bolt
    AgentTaskState.STARTING, AgentTaskState.QUEUED -> Icons.Rounded.Schedule
    AgentTaskState.AWAITING_APPROVAL -> Icons.Rounded.NotificationsActive
    AgentTaskState.FAILED, AgentTaskState.FINISHED_UNREPORTED -> Icons.Rounded.Warning
    AgentTaskState.CANCELLED, AgentTaskState.DENIED -> Icons.Rounded.Close
    AgentTaskState.UNKNOWN -> Icons.Rounded.Remove
}

@StringRes
internal fun AgentTaskAction.labelRes(): Int = when (this) {
    AgentTaskAction.APPROVE -> R.string.approve
    AgentTaskAction.DENY -> R.string.agent_tasks_deny
    AgentTaskAction.OPEN_PANE -> R.string.agent_tasks_open_pane
    AgentTaskAction.REVIEW -> R.string.agent_tasks_review
    AgentTaskAction.MESSAGE -> R.string.agent_tasks_message
    AgentTaskAction.RETRY -> R.string.agent_tasks_retry
    AgentTaskAction.CANCEL -> R.string.agent_tasks_cancel
}

internal fun AgentTaskAction.icon(): ImageVector = when (this) {
    AgentTaskAction.APPROVE -> Icons.Rounded.Check
    AgentTaskAction.DENY -> Icons.Rounded.Close
    AgentTaskAction.OPEN_PANE -> Icons.Rounded.Keyboard
    AgentTaskAction.REVIEW -> Icons.Rounded.Difference
    AgentTaskAction.MESSAGE -> Icons.Rounded.Send
    AgentTaskAction.RETRY -> Icons.Rounded.Replay
    AgentTaskAction.CANCEL -> Icons.Rounded.Stop
}

@StringRes
internal fun AgentTreeAction.labelRes(): Int = when (this) {
    AgentTreeAction.EDIT_LIMITS -> R.string.agent_tasks_edit_limits
    AgentTreeAction.PAUSE -> R.string.agent_tasks_pause
    AgentTreeAction.RESUME -> R.string.agent_tasks_resume
    AgentTreeAction.TIDY -> R.string.agent_tasks_tidy
    AgentTreeAction.CANCEL -> R.string.agent_tasks_cancel
}

private fun AgentTreeAction.icon(): ImageVector = when (this) {
    AgentTreeAction.EDIT_LIMITS -> Icons.Rounded.Tune
    AgentTreeAction.PAUSE -> Icons.Rounded.PauseCircle
    AgentTreeAction.RESUME -> Icons.Rounded.PlayArrow
    AgentTreeAction.TIDY -> Icons.Rounded.CleaningServices
    AgentTreeAction.CANCEL -> Icons.Rounded.Stop
}

@Composable
internal fun AgentTaskStateIcon(task: AgentTask) {
    Icon(task.state.icon(), task.state.label(task.rawState), tint = task.state.ink(), modifier = Modifier.size(18.dp))
}

@Composable
private fun TaskId(id: Long) {
    Text("#$id", style = MaterialTheme.typography.labelMedium, fontFamily = FontFamily.Monospace, color = Palette.muted)
}

/** A task waiting for approval, pinned above the trees with full-width Deny and Approve. */
@Composable
internal fun AgentApprovalCard(task: AgentTask, busy: Boolean, onOpen: () -> Unit, onApprove: () -> Unit, onDeny: () -> Unit) {
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Palette.warn.copy(alpha = 0.12f))
            .clickable(onClick = onOpen)
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            AgentTaskStateIcon(task)
            TaskId(task.id)
            Text(task.title, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, color = Palette.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        }
        val reason = agentTaskReasonRes(task.reason)?.let { stringResource(it) }
        Text(listOfNotNull(task.kind.takeIf(String::isNotEmpty), shownProfile(task), reason).joinToString(" · "), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = onDeny, enabled = !busy, shape = RoundedCornerShape(12.dp), modifier = Modifier.weight(1f).heightIn(min = 40.dp)) {
                Text(stringResource(R.string.agent_tasks_deny))
            }
            Button(
                onClick = onApprove,
                enabled = !busy,
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                modifier = Modifier.weight(1f).heightIn(min = 40.dp),
            ) { Text(stringResource(R.string.approve)) }
        }
    }
}

/** One root: its header with the `⋯` tree menu, the stacked bar, the gauges while it is open, then its rows. */
@Composable
internal fun AgentTreeCard(
    tree: AgentTaskTree,
    usage: AgentTreeUsage?,
    now: Long,
    busy: Boolean,
    onOpen: (AgentTask) -> Unit,
    onRetry: (AgentTask) -> Unit,
    onAction: (AgentTreeAction) -> Unit,
) {
    val root = tree.root
    var menu by remember { mutableStateOf(false) }
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Palette.surfaceContainer)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                Modifier.weight(1f).heightIn(min = 44.dp).clickable { onOpen(root) },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                AgentTaskStateIcon(root)
                TaskId(root.id)
                Text(root.title, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Bold, color = Palette.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (usage?.paused ?: root.paused) {
                    Icon(Icons.Rounded.PauseCircle, null, tint = Palette.warn, modifier = Modifier.size(16.dp))
                    Text(stringResource(R.string.agent_tasks_paused), style = MaterialTheme.typography.labelSmall, color = Palette.warn)
                }
                agentTaskElapsedMs(root, now)?.let { Text(elapsedText(it), style = MaterialTheme.typography.labelSmall, color = Palette.muted) }
            }
            Box {
                GlassIconButton(Icons.Rounded.MoreVert, stringResource(R.string.agent_tasks_tree_actions), { menu = true }, size = 34.dp)
                SaasMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    treeActions(root, usage).forEach { action ->
                        val tint = if (action == AgentTreeAction.CANCEL) Palette.bad else Palette.text
                        DropdownMenuItem(
                            text = { Text(stringResource(action.labelRes()), color = tint) },
                            leadingIcon = { Icon(action.icon(), null, tint = tint) },
                            enabled = !busy,
                            onClick = { menu = false; onAction(action) },
                        )
                    }
                }
            }
        }
        val segments = agentTaskSegments(tree)
        if (segments.isNotEmpty()) {
            Row(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp))) {
                segments.forEach { (state, count) -> Box(Modifier.weight(count.toFloat()).fillMaxHeight().background(state.color())) }
            }
            Text(
                segments.map { (state, count) -> "$count ${stringResource(state.labelRes(), state.wire)}" }.joinToString(" · "),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
            )
        }
        usage?.let { GaugeChips(agentTreeGauges(tree, it)) }
        tree.rows.drop(1).forEach { row -> TreeRow(row, now, busy, onOpen, onRetry) }
    }
}

@Composable
private fun GaugeChips(gauges: List<AgentGauge>) {
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        gauges.forEach { gauge ->
            val fraction = gauge.limit?.let { "${gauge.value}/$it" } ?: gauge.value.toString()
            val text = when (gauge.kind) {
                AgentGaugeKind.RUNNING -> stringResource(R.string.agent_tasks_gauge_running, fraction)
                AgentGaugeKind.TOTAL -> stringResource(R.string.agent_tasks_gauge_total, fraction)
                AgentGaugeKind.DEPTH -> stringResource(R.string.agent_tasks_gauge_depth, fraction)
                AgentGaugeKind.BUDGET -> gauge.limit?.let { "${budgetText(gauge.value)}/${budgetText(it)}" }
                    ?: stringResource(R.string.agent_tasks_spent, budgetText(gauge.value))
            }
            Text(
                text,
                style = MaterialTheme.typography.labelSmall,
                fontWeight = if (gauge.full) FontWeight.SemiBold else FontWeight.Normal,
                color = if (gauge.full) Palette.warn else Palette.text,
                modifier = Modifier.clip(RoundedCornerShape(50)).background(Palette.surfaceContainerHigh).padding(horizontal = 8.dp, vertical = 3.dp),
            )
        }
    }
}

@Composable
private fun TreeRow(row: AgentTaskRow, now: Long, busy: Boolean, onOpen: (AgentTask) -> Unit, onRetry: (AgentTask) -> Unit) {
    val task = row.task
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 44.dp)
            .clickable { onOpen(task) }
            .padding(start = ((row.level - 1).coerceIn(0, 6) * 14).dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.width(2.dp).height(24.dp).background(Palette.line))
        AgentTaskStateIcon(task)
        TaskId(task.id)
        Text(task.title, style = MaterialTheme.typography.bodySmall, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        shownProfile(task)?.let { ProfileChip(it) }
        when {
            AgentTaskAction.RETRY in taskActions(task) ->
                TextButton(onClick = { onRetry(task) }, enabled = !busy) { Text(stringResource(R.string.agent_tasks_retry)) }
            task.afterId != null && task.state == AgentTaskState.QUEUED ->
                Text(
                    stringResource(R.string.agent_tasks_after, task.afterId),
                    style = MaterialTheme.typography.labelSmall,
                    color = Palette.muted,
                    modifier = Modifier.clip(RoundedCornerShape(50)).background(Palette.surfaceContainerHigh).padding(horizontal = 6.dp, vertical = 2.dp),
                )
            else -> agentTaskElapsedMs(task, now)?.let { Text(elapsedText(it), style = MaterialTheme.typography.labelSmall, color = Palette.muted) }
        }
    }
}

/** The claude-swap profile a task runs under, as a small chip; cut short so a long name keeps the row. */
@Composable
private fun ProfileChip(name: String) {
    Text(
        name,
        style = MaterialTheme.typography.labelSmall,
        color = Palette.muted,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.widthIn(max = 96.dp).clip(RoundedCornerShape(50)).background(Palette.surfaceContainerHigh).padding(horizontal = 6.dp, vertical = 2.dp),
    )
}
