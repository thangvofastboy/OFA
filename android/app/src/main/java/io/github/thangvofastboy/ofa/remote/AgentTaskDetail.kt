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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

private const val MAX_PROMPT_SHOWN = 4_000

/**
 * One task with its prompt and report, and what can be done to it. `summary` is the list's copy,
 * which carries the state and the flags the actions depend on (`retried`, `pane`, `worktree`); the
 * full copy only adds the prompt and report. The report is another agent's text: it goes through
 * the markdown view only, is labelled untrusted, and nothing in it is ever run.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AgentTaskDetailSheet(
    api: Api,
    secret: String?,
    summary: AgentTask?,
    id: Long,
    children: List<AgentTask>,
    profiles: List<TaskProfile>,
    onDismiss: () -> Unit,
    onChanged: () -> Unit,
    onSay: (String) -> Unit,
    onCopyCode: (String) -> Unit,
    onRetry: (AgentTask) -> Unit,
    onOpenPane: (String) -> Unit,
    onOpenTask: (Long) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var full by remember(id) { mutableStateOf<AgentTask?>(null) }
    var busy by remember { mutableStateOf(false) }
    var confirmCancel by remember { mutableStateOf(false) }
    var changesOpen by remember(id) { mutableStateOf(false) }
    var messageOpen by remember(id) { mutableStateOf(false) }
    var message by remember(id) { mutableStateOf("") }
    // Null approves under the profile the task asked for.
    var approveAs by remember(id) { mutableStateOf<String?>(null) }
    var switching by remember(id) { mutableStateOf(false) }
    var switchTo by remember(id) { mutableStateOf(AUTO_PROFILE) }
    val changedToast = stringResource(R.string.agent_tasks_profile_changed, "%s")
    val describe = taskFailureText()
    val stillWaiting = stringResource(R.string.agent_task_still_waiting)
    val sentToast = stringResource(R.string.agent_tasks_sent)
    // The list refreshes every few seconds: it decides the state and actions, the full copy adds the text.
    val task = summary?.let { s -> s.copy(prompt = full?.prompt ?: s.prompt, report = full?.report ?: s.report) } ?: full

    LaunchedEffect(id, summary?.state) {
        try {
            full = api.agentTask(id, secret)
        } catch (c: CancellationException) {
            throw c
        } catch (e: Exception) {
            onSay(describe(e))
        }
    }

    fun act(call: suspend () -> Unit) {
        busy = true
        scope.launch {
            try {
                call()
                onChanged()
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                onSay(describe(e))
            } finally {
                busy = false
            }
        }
    }

    fun perform(task: AgentTask, action: AgentTaskAction) {
        when (action) {
            AgentTaskAction.APPROVE -> {
                val profile = approveAs.takeIf { canPickProfile(task, profiles) }
                act { if (api.approveTask(id, secret, profile) == AgentTaskState.AWAITING_APPROVAL) onSay(stillWaiting) }
            }
            AgentTaskAction.DENY -> act { api.denyTask(id, secret) }
            AgentTaskAction.OPEN_PANE -> task.pane?.let(onOpenPane)
            AgentTaskAction.REVIEW -> changesOpen = true
            AgentTaskAction.MESSAGE -> messageOpen = true
            AgentTaskAction.RETRY -> onRetry(task)
            AgentTaskAction.CANCEL -> confirmCancel = true
        }
    }

    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding().verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (task == null) {
                Text("#$id", style = MaterialTheme.typography.titleMedium)
            } else {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    AgentTaskStateIcon(task)
                    Text(task.state.label(task.rawState), style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.SemiBold, color = task.state.ink())
                    Text("#${task.id}", style = MaterialTheme.typography.labelMedium, fontFamily = FontFamily.Monospace, color = Palette.muted)
                    agentTaskElapsedMs(task, System.currentTimeMillis())?.let {
                        Text(elapsedText(it), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                    }
                }
                Text(task.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = Palette.text)
                val parent = task.parentId?.let { stringResource(R.string.agent_tasks_parent, it) }
                val agent = listOfNotNull(task.kind.takeIf(String::isNotEmpty), task.model).joinToString(":")
                Text(
                    listOfNotNull(agent.takeIf(String::isNotEmpty), task.effort, task.role, parent, task.branch).joinToString(" · "),
                    style = MaterialTheme.typography.labelMedium,
                    color = Palette.muted,
                )
                shownProfile(task)?.let { shown ->
                    val asked = task.profile?.takeIf { task.launchProfile != null && it != task.launchProfile }
                    Text(
                        listOfNotNull(stringResource(R.string.agent_tasks_profile_line, shown), asked?.let { stringResource(R.string.agent_tasks_profile_asked, it) }).joinToString(" · "),
                        style = MaterialTheme.typography.labelMedium,
                        color = Palette.muted,
                    )
                }
                agentTaskReasonRes(task.reason)?.let { Text(stringResource(it), style = MaterialTheme.typography.labelSmall, color = Palette.warn) }
                if (task.state == AgentTaskState.AWAITING_APPROVAL && canPickProfile(task, profiles)) {
                    ProfilePickRow(
                        label = stringResource(R.string.agent_tasks_approve_as),
                        names = enabledProfiles(profiles),
                        picked = approveAs,
                        keepLabel = stringResource(R.string.agent_tasks_profile_as_asked),
                        onPick = { approveAs = it },
                    )
                }
                ActionGrid(taskActions(task), busy) { perform(task, it) }
                if (canSwitchProfile(task, profiles)) {
                    OutlinedButton(
                        onClick = { switchTo = AUTO_PROFILE; switching = true },
                        enabled = !busy,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    ) { Text(stringResource(R.string.agent_tasks_change_profile)) }
                }
                if (rootRestartHint(task)) {
                    Text(stringResource(R.string.agent_tasks_err_root_retry), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                }
                if (messageOpen && AgentTaskAction.MESSAGE in taskActions(task)) {
                    OutlinedTextField(
                        value = message,
                        onValueChange = { message = it.takeCodePoints(MAX_MESSAGE_CHARS) },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = { Text(stringResource(R.string.agent_tasks_message_hint)) },
                        minLines = 2,
                        maxLines = 6,
                    )
                    Button(
                        onClick = { act { api.messageTask(id, message, secret); message = ""; messageOpen = false; onSay(sentToast) } },
                        enabled = message.isNotBlank() && !busy,
                        shape = RoundedCornerShape(12.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.agent_tasks_send)) }
                }
                task.prompt?.let {
                    Text(stringResource(R.string.agent_tasks_prompt), style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.SemiBold)
                    Text(it.take(MAX_PROMPT_SHOWN), style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace, color = Palette.muted, modifier = Modifier.heightIn(max = 160.dp).verticalScroll(rememberScrollState()))
                }
                Text(stringResource(R.string.agent_tasks_report), style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.SemiBold)
                if (task.report.isNullOrBlank()) {
                    Text(stringResource(R.string.agent_tasks_no_report), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                } else {
                    Text(stringResource(R.string.agent_tasks_report_untrusted), style = MaterialTheme.typography.labelSmall, color = Palette.warn)
                    MarkdownText(text = task.report, onCopyCode = onCopyCode)
                }
                if (children.isNotEmpty()) {
                    Text(stringResource(R.string.agent_tasks_subtasks), style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.SemiBold)
                    children.forEach { child ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 44.dp).clickable { onOpenTask(child.id) },
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            AgentTaskStateIcon(child)
                            Text("#${child.id}", style = MaterialTheme.typography.labelMedium, fontFamily = FontFamily.Monospace, color = Palette.muted)
                            Text(child.title, style = MaterialTheme.typography.bodySmall, color = Palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
            Spacer(Modifier.height(12.dp))
        }
    }

    if (changesOpen) {
        Dialog(onDismissRequest = { changesOpen = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Box(Modifier.fillMaxSize().background(Palette.canvas)) { Readable {
                ChangesScreen(
                    api = api,
                    secret = secret,
                    say = { it?.let(onSay) },
                    load = { api.taskChanges(id, secret) },
                    supportsScope = false,
                    onFeedback = null,
                    close = { changesOpen = false },
                )
            } }
        }
    }

    if (switching) {
        AlertDialog(
            onDismissRequest = { switching = false },
            title = { Text(stringResource(R.string.agent_tasks_change_profile_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.agent_tasks_change_profile_body))
                    ProfilePickRow(
                        label = stringResource(R.string.agent_tasks_profile),
                        names = enabledProfiles(profiles).filterNot { it == task?.launchProfile },
                        picked = switchTo,
                        keepLabel = null,
                        onPick = { it?.let { pick -> switchTo = pick } },
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    switching = false
                    val pick = switchTo
                    act { onSay(changedToast.format(api.switchTaskProfile(id, pick, secret).profile)) }
                }, enabled = !busy) { Text(stringResource(R.string.agent_tasks_change_profile_confirm)) }
            },
            dismissButton = { TextButton(onClick = { switching = false }) { Text(stringResource(R.string.agent_tasks_not_now)) } },
        )
    }

    if (confirmCancel) {
        AlertDialog(
            onDismissRequest = { confirmCancel = false },
            title = { Text(stringResource(R.string.agent_tasks_cancel_title)) },
            text = { Text(stringResource(R.string.agent_tasks_cancel_body)) },
            confirmButton = {
                TextButton(onClick = { confirmCancel = false; act { api.cancelTask(id, secret) } }) {
                    Text(stringResource(R.string.agent_tasks_cancel), color = Palette.bad)
                }
            },
            dismissButton = { TextButton(onClick = { confirmCancel = false }) { Text(stringResource(R.string.agent_tasks_keep)) } },
        )
    }
}

/** At most four cells, two to a row: the first is primary, Cancel is the danger cell. */
@Composable
private fun ActionGrid(actions: List<AgentTaskAction>, busy: Boolean, onClick: (AgentTaskAction) -> Unit) {
    actions.chunked(2).forEachIndexed { rowIndex, pair ->
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            pair.forEachIndexed { index, action ->
                val primary = rowIndex == 0 && index == 0 && action != AgentTaskAction.CANCEL
                val cell = Modifier.weight(1f).heightIn(min = 52.dp)
                val content: @Composable () -> Unit = {
                    Icon(action.icon(), null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.size(6.dp))
                    Text(stringResource(action.labelRes()), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (primary) {
                    Button(
                        onClick = { onClick(action) },
                        enabled = !busy,
                        shape = RoundedCornerShape(12.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                        modifier = cell,
                    ) { content() }
                } else {
                    OutlinedButton(
                        onClick = { onClick(action) },
                        enabled = !busy,
                        shape = RoundedCornerShape(12.dp),
                        colors = if (action == AgentTaskAction.CANCEL) ButtonDefaults.outlinedButtonColors(contentColor = Palette.bad) else ButtonDefaults.outlinedButtonColors(),
                        modifier = cell,
                    ) { content() }
                }
            }
            // A lone last cell keeps half the width, so the grid stays a grid.
            if (pair.size == 1) Spacer(Modifier.weight(1f))
        }
    }
}
