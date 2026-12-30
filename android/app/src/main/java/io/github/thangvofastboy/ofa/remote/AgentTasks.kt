package io.github.thangvofastboy.ofa.remote

import androidx.annotation.StringRes
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale

private const val REFRESH_MS = 5_000L
private const val IDLE_REFRESH_MS = 30_000L

/** The wait before the next list poll: short only while a task is moving on its own, longer after failures. */
internal fun agentTasksDelayMs(states: List<AgentTaskState>, failures: Int): Long {
    val active = states.any {
        it == AgentTaskState.QUEUED || it == AgentTaskState.STARTING || it == AgentTaskState.RUNNING
    }
    // A failed poll says nothing new about the tasks, so it backs off from the short cadence.
    return when {
        failures > 0 -> (REFRESH_MS shl minOf(failures - 1, 3)).coerceAtMost(IDLE_REFRESH_MS)
        active -> REFRESH_MS
        else -> IDLE_REFRESH_MS
    }
}
/** The computer refuses a goal over 4096 UTF-8 bytes (`remote/tasks.rs` MAX_GOAL), not characters. */
internal const val MAX_GOAL_BYTES = 4_096

@StringRes
internal fun AgentTaskState.labelRes(): Int = when (this) {
    AgentTaskState.QUEUED -> R.string.agent_task_state_queued
    AgentTaskState.AWAITING_APPROVAL -> R.string.agent_task_state_awaiting_approval
    AgentTaskState.STARTING -> R.string.agent_task_state_starting
    AgentTaskState.RUNNING -> R.string.agent_task_state_running
    AgentTaskState.DONE -> R.string.agent_task_state_done
    AgentTaskState.FAILED -> R.string.agent_task_state_failed
    AgentTaskState.FINISHED_UNREPORTED -> R.string.agent_task_state_finished_unreported
    AgentTaskState.CANCELLED -> R.string.agent_task_state_cancelled
    AgentTaskState.DENIED -> R.string.agent_task_state_denied
    AgentTaskState.UNKNOWN -> R.string.agent_task_state_unknown
}

/** Null for a reason this phone does not know; the screen then leaves the line out. */
@StringRes
internal fun agentTaskReasonRes(reason: String?): Int? = when (reason) {
    "dependency_failed" -> R.string.agent_task_reason_dependency_failed
    "kind_not_allowed" -> R.string.agent_task_reason_kind_not_allowed
    "launch_lost" -> R.string.agent_task_reason_launch_lost
    "max_depth" -> R.string.agent_task_reason_max_depth
    "max_running" -> R.string.agent_task_reason_max_running
    "max_total" -> R.string.agent_task_reason_max_total
    "parent_ended" -> R.string.agent_task_reason_parent_ended
    "paused" -> R.string.agent_task_reason_paused
    "profile_not_allowed" -> R.string.agent_task_reason_profile_not_allowed
    else -> null
}

@Composable
internal fun AgentTaskState.color() = when (this) {
    AgentTaskState.RUNNING, AgentTaskState.STARTING -> Palette.good
    AgentTaskState.DONE -> Palette.accent
    AgentTaskState.AWAITING_APPROVAL -> Palette.warn
    AgentTaskState.FAILED, AgentTaskState.FINISHED_UNREPORTED -> Palette.bad
    AgentTaskState.CANCELLED, AgentTaskState.DENIED -> Palette.line
    AgentTaskState.QUEUED, AgentTaskState.UNKNOWN -> Palette.muted
}

/** For icons and text: the hairline colour of cancelled and denied would vanish on a card, so they read as muted. */
@Composable
internal fun AgentTaskState.ink() = if (this == AgentTaskState.CANCELLED || this == AgentTaskState.DENIED) Palette.muted else color()

@Composable
internal fun AgentTaskState.label(raw: String): String = stringResource(labelRes(), raw)

/** The longest prefix of this text that fits in [maxBytes] of UTF-8, never splitting a character. */
internal fun String.takeUtf8Bytes(maxBytes: Int): String {
    var bytes = 0
    var end = 0
    while (end < length) {
        val point = codePointAt(end)
        val size = when {
            point < 0x80 -> 1
            point < 0x800 -> 2
            point < 0x10000 -> 3
            else -> 4
        }
        if (bytes + size > maxBytes) break
        bytes += size
        end += Character.charCount(point)
    }
    return substring(0, end)
}

internal fun budgetText(micro: Long) = String.format(Locale.US, "$%.2f", micro / 1_000_000.0)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AgentTasksPanel(
    machines: List<MachineTelemetry>,
    secrets: MutableMap<String, String>,
    onSay: (String) -> Unit,
    onCopyCode: (String) -> Unit,
    onOpenAgent: (Server, String) -> Unit = { _, _ -> },
) {
    var pickedOrigin by remember { mutableStateOf<String?>(null) }
    val machine = machines.firstOrNull { it.server.origin == pickedOrigin } ?: machines.firstOrNull()
    var list by remember(machine?.server?.origin) { mutableStateOf<AgentTaskList?>(null) }
    var error by remember(machine?.server?.origin) { mutableStateOf<String?>(null) }
    // Only a pull shows the spinner: the background poll must not drop it over the list every few seconds.
    var refreshing by remember { mutableStateOf(false) }
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    var nonce by remember { mutableIntStateOf(0) }
    var openId by remember { mutableStateOf<Long?>(null) }
    var newOpen by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var retrying by remember { mutableStateOf<AgentTask?>(null) }
    // Null re-runs under the profile the task asked for.
    var retryAs by remember { mutableStateOf<String?>(null) }
    var cancelling by remember { mutableStateOf<AgentTask?>(null) }
    // The limits the sheet was opened on, kept as `was` while it is open: the list poll never changes them.
    var editing by remember { mutableStateOf<Pair<AgentTask, AgentTaskLimits>?>(null) }
    val scope = rememberCoroutineScope()
    val failedTemplate = stringResource(R.string.agent_tasks_failed, "%s")
    val startedToast = stringResource(R.string.agent_tasks_started)
    val stillWaiting = stringResource(R.string.agent_task_still_waiting)
    val tidyAsked = stringResource(R.string.agent_tasks_tidy_asked)
    val retriedToast = stringResource(R.string.agent_tasks_retried)
    val savedToast = stringResource(R.string.agent_tasks_limits_saved)
    val describe = taskFailureText()

    if (machine == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(stringResource(R.string.agent_tasks_empty), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
        }
        return
    }
    val api = remember(machine.server) { ApiPool.get(machine.server) }
    val secret = secrets[machine.server.origin]

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(api, nonce) {
        // Polls only while the screen is shown, not for as long as a service keeps the process alive.
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
        var failures = 0
        while (true) {
            try {
                list = api.agentTasks(secret)
                error = null
                failures = 0
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                failures += 1
                error = failedTemplate.format(e.message ?: e::class.java.simpleName)
            } finally {
                refreshing = false
                now = System.currentTimeMillis()
            }
            delay(agentTasksDelayMs(list?.tasks.orEmpty().map { it.state }, failures))
        }
        }
    }

    /** Runs one action, then reloads the list; a refusal is said in the phone's words where it has them. */
    fun act(call: suspend () -> Unit) {
        busy = true
        scope.launch {
            try {
                call()
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                onSay(describe(e))
                // The computer's limits moved: the sheet's `was` is stale, so it closes and reloads.
                if ((e as? ApiError)?.code == "limits_changed") editing = null
            } finally {
                busy = false
                nonce++
            }
        }
    }

    fun onTree(root: AgentTask, action: AgentTreeAction) {
        when (action) {
            AgentTreeAction.EDIT_LIMITS -> list?.trees?.get(root.id)?.limits?.let { editing = root to it }
            AgentTreeAction.PAUSE -> act { api.pauseTask(root.id, secret) }
            AgentTreeAction.RESUME -> act { api.resumeTask(root.id, secret) }
            AgentTreeAction.TIDY -> act { api.askTaskTidy(root.id, secret); onSay(tidyAsked) }
            AgentTreeAction.CANCEL -> cancelling = root
        }
    }

    val tasks = list?.tasks.orEmpty()
    val trees = remember(list) { agentTaskTrees(tasks) }
    val waiting = remember(list) { tasks.filter { it.state == AgentTaskState.AWAITING_APPROVAL } }
    PullToRefreshBox(isRefreshing = refreshing, onRefresh = { refreshing = true; nonce++ }, modifier = Modifier.fillMaxSize()) {
        LazyColumn(
            contentPadding = readablePadding(horizontal = 10.dp, top = 6.dp, bottom = 12.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            item(key = "bar") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (machines.size > 1) machines.forEach {
                            GlassChip(label = it.server.alias ?: it.server.name, onClick = { pickedOrigin = it.server.origin }, selected = it.server.origin == machine.server.origin)
                        }
                    }
                    GlassIconButton(Icons.Rounded.Add, stringResource(R.string.agent_tasks_new), { newOpen = true }, size = 34.dp)
                }
            }
            error?.let { item(key = "err") { Banner(it, retry = { nonce++ }) } }
            if (error == null && list != null && trees.isEmpty()) {
                item(key = "empty") { Text(stringResource(R.string.agent_tasks_empty), color = Palette.muted, style = MaterialTheme.typography.bodySmall) }
            }
            // A waiting task shows here and in its tree, so keys carry a prefix.
            items(waiting, key = { "ap:${it.id}" }) { task ->
                AgentApprovalCard(
                    task = task,
                    busy = busy,
                    onOpen = { openId = task.id },
                    onApprove = { act { if (api.approveTask(task.id, secret) == AgentTaskState.AWAITING_APPROVAL) onSay(stillWaiting) } },
                    onDeny = { act { api.denyTask(task.id, secret) } },
                )
            }
            items(trees, key = { "tree:${it.root.id}" }) { tree ->
                AgentTreeCard(
                    tree = tree,
                    usage = list?.trees?.get(tree.root.id),
                    now = now,
                    busy = busy,
                    onOpen = { openId = it.id },
                    onRetry = { retryAs = null; retrying = it },
                    onAction = { onTree(tree.root, it) },
                )
            }
        }
    }

    openId?.let { id ->
        val task = tasks.firstOrNull { it.id == id }
        AgentTaskDetailSheet(
            api = api,
            secret = secret,
            summary = task,
            id = id,
            children = tasks.filter { it.parentId == id },
            profiles = list?.profiles.orEmpty(),
            onDismiss = { openId = null },
            onChanged = { nonce++ },
            onSay = onSay,
            onCopyCode = onCopyCode,
            onRetry = { retryAs = null; retrying = it },
            onOpenPane = { pane -> openId = null; onOpenAgent(machine.server, pane) },
            onOpenTask = { openId = it },
        )
    }
    retrying?.let { task ->
        AlertDialog(
            onDismissRequest = { retrying = null },
            title = { Text(stringResource(R.string.agent_tasks_retry_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.agent_tasks_retry_body, task.title))
                    val profiles = list?.profiles.orEmpty()
                    if (canPickProfile(task, profiles)) {
                        ProfilePickRow(
                            label = stringResource(R.string.agent_tasks_retry_as),
                            names = enabledProfiles(profiles),
                            picked = retryAs,
                            keepLabel = stringResource(R.string.agent_tasks_profile_as_asked),
                            onPick = { retryAs = it },
                        )
                    }
                }
            },
            confirmButton = {
                val profile = retryAs.takeIf { canPickProfile(task, list?.profiles.orEmpty()) }
                TextButton(onClick = { retrying = null; act { api.retryTask(task.id, secret, profile); onSay(retriedToast) } }) {
                    Text(stringResource(R.string.agent_tasks_retry))
                }
            },
            dismissButton = { TextButton(onClick = { retrying = null }) { Text(stringResource(R.string.agent_tasks_not_now)) } },
        )
    }
    cancelling?.let { root ->
        AlertDialog(
            onDismissRequest = { cancelling = null },
            title = { Text(stringResource(R.string.agent_tasks_cancel_title)) },
            text = { Text(stringResource(R.string.agent_tasks_cancel_body)) },
            confirmButton = {
                TextButton(onClick = { cancelling = null; act { api.cancelTask(root.id, secret) } }) {
                    Text(stringResource(R.string.agent_tasks_cancel), color = Palette.bad)
                }
            },
            dismissButton = { TextButton(onClick = { cancelling = null }) { Text(stringResource(R.string.agent_tasks_keep)) } },
        )
    }
    editing?.let { (root, was) ->
        AgentTaskLimitsSheet(
            was = was,
            // The live row, so a root that starts or ends while the sheet is open gates the raise.
            running = tasks.firstOrNull { it.id == root.id }?.state == AgentTaskState.RUNNING,
            profiles = list?.profiles.orEmpty(),
            busy = busy,
            onDismiss = { editing = null },
            onSave = { new -> act { api.editTaskLimits(root.id, was, new, secret); editing = null; onSay(savedToast) } },
        )
    }
    if (newOpen) {
        NewAgentTaskSheet(
            limits = list?.limits,
            kinds = list?.kinds.orEmpty(),
            profiles = list?.profiles.orEmpty(),
            workspaces = machine.agents?.workspaces.orEmpty().filter { it.id != null },
            onDismiss = { newOpen = false },
            onStart = { goal, kind, workspace, limits, profile ->
                try {
                    api.agentTaskStart(goal, kind, workspace.id.orEmpty(), workspace.hostId, limits, secret, profile)
                    newOpen = false
                    onSay(startedToast)
                    nonce++
                } catch (c: CancellationException) {
                    throw c
                } catch (e: Exception) {
                    onSay(failedTemplate.format(e.message ?: e::class.java.simpleName))
                }
            },
        )
    }
}

/** Turns a failed task call into text: the phone's own words for a known refusal code, else the computer's message. */
@Composable
internal fun taskFailureText(): (Throwable) -> String {
    val resources = LocalContext.current.resources
    val template = stringResource(R.string.agent_tasks_action_failed, "%s")
    return { e ->
        (e as? ApiError)?.code?.let(::agentTaskErrorRes)?.let { resources.getString(it) }
            ?: template.format(e.message ?: e::class.java.simpleName)
    }
}

/** The limits the computer's own dialog shows, so confirming here is confirming those. */
@Composable
internal fun AgentTaskLimitsText(limits: AgentTaskLimits?) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(stringResource(R.string.agent_tasks_limits_title), style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.SemiBold, color = Palette.text)
        if (limits == null) {
            Text(stringResource(R.string.agent_tasks_limits_unknown), style = MaterialTheme.typography.labelSmall, color = Palette.warn)
            return
        }
        Text(stringResource(R.string.agent_tasks_limits_line, limits.maxRunning, limits.maxTotal, limits.maxDepth), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        Text(
            if (limits.allowedKinds.isEmpty()) stringResource(R.string.agent_tasks_limits_none)
            else stringResource(R.string.agent_tasks_limits_kinds, limits.allowedKinds.joinToString(", ")),
            style = MaterialTheme.typography.labelSmall,
            color = Palette.muted,
        )
        if (limits.allowedProfiles.isNotEmpty()) {
            Text("${stringResource(R.string.agent_tasks_limit_profiles)}: ${limits.allowedProfiles.joinToString(", ")}", style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        }
        limits.budgetMicroUsd?.let {
            Text(stringResource(R.string.agent_tasks_limits_budget, budgetText(it)), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun NewAgentTaskSheet(
    limits: AgentTaskLimits?,
    kinds: List<String>,
    profiles: List<TaskProfile>,
    workspaces: List<Workspace>,
    onDismiss: () -> Unit,
    onStart: suspend (goal: String, kind: String, workspace: Workspace, limits: AgentTaskLimits?, profile: String?) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val kindChoices = kinds.ifEmpty { listOf("claude", "codex") }
    var goal by remember { mutableStateOf("") }
    var kind by remember { mutableStateOf(kindChoices.first()) }
    var workspace by remember { mutableStateOf(workspaces.firstOrNull { it.focused } ?: workspaces.firstOrNull()) }
    var busy by remember { mutableStateOf(false) }
    val chips = remember(limits, profiles) { allowedProfileChips(limits?.allowedProfiles.orEmpty(), profiles) }
    var allowed by remember(limits) { mutableStateOf(limits?.allowedProfiles.orEmpty().toSet()) }
    var supervisor by remember { mutableStateOf(AUTO_PROFILE) }
    val allowedList = orderedSelection(chips, allowed)
    // The supervisor's profile matters only for a Claude agent; other kinds send none.
    val claude = kind.equals("claude", ignoreCase = true)
    val sentLimits = limits?.let { if (profiles.isEmpty()) it else it.copy(allowedProfiles = allowedList) }
    val sentProfile = supervisorPick(supervisor, allowedList).takeIf { profiles.isNotEmpty() && claude }
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(stringResource(R.string.agent_tasks_new), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            OutlinedTextField(
                value = goal,
                onValueChange = { goal = it.takeUtf8Bytes(MAX_GOAL_BYTES) },
                modifier = Modifier.fillMaxWidth(),
                placeholder = { Text(stringResource(R.string.agent_tasks_goal_hint)) },
                minLines = 3,
                maxLines = 8,
            )
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.agent_tasks_kind), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                kindChoices.forEach { GlassChip(label = it, onClick = { kind = it }, selected = it == kind) }
            }
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.agent_tasks_workspace), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                workspaces.forEach { GlassChip(label = it.label, onClick = { workspace = it }, selected = it == workspace) }
            }
            if (profiles.isNotEmpty()) {
                if (claude) {
                    ProfilePickRow(
                        label = stringResource(R.string.agent_tasks_profile),
                        names = enabledProfiles(profiles).filter { allowedList.isEmpty() || it in allowedList },
                        picked = supervisorPick(supervisor, allowedList),
                        keepLabel = null,
                        onPick = { it?.let { pick -> supervisor = pick } },
                    )
                }
                AllowedProfilesRow(chips, allowed) { name -> allowed = if (name in allowed) allowed - name else allowed + name }
            }
            AgentTaskLimitsText(sentLimits)
            Button(
                onClick = { busy = true; scope.launch { try { workspace?.let { onStart(goal.trim(), kind, it, sentLimits, sentProfile) } } finally { busy = false } } },
                enabled = goal.isNotBlank() && !busy && limits != null && workspace != null,
                shape = RoundedCornerShape(14.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                modifier = Modifier.fillMaxWidth().height(48.dp),
            ) { Text(stringResource(R.string.agent_tasks_start), fontWeight = FontWeight.SemiBold) }
            Spacer(Modifier.height(12.dp))
        }
    }
}
