package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Assignment
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TasksTab(
    machines: List<MachineTelemetry>,
    secrets: MutableMap<String, String>,
    waitingProposals: Int,
    onOpenAgents: () -> Unit,
    onOpenChat: (Server, String) -> Unit,
    onSay: (String) -> Unit,
    dispatchHistory: DispatchHistoryState? = null,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val history = dispatchHistory ?: rememberDispatchHistory(context, machines)
    val linearStore = remember { LinearStore(context.applicationContext) }
    var apiKey by remember { mutableStateOf<String?>(null) }
    var keyLoaded by remember { mutableStateOf(false) }
    var savedTeamId by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(linearStore) {
        val (loadedKey, loadedTeam) = withContext(Dispatchers.IO) {
            linearStore.loadKey() to linearStore.selectedTeamId()
        }
        savedTeamId = loadedTeam
        apiKey = loadedKey
        keyLoaded = true
    }

    val linearApi = remember(apiKey) { apiKey?.let(::LinearApi) }
    var workspace by remember(apiKey) { mutableStateOf<LinearWorkspace?>(null) }
    var selectedTeamId by remember(apiKey, savedTeamId) { mutableStateOf(savedTeamId) }
    var loadedTeamId by remember(apiKey) { mutableStateOf<String?>(null) }
    var issues by remember(apiKey) { mutableStateOf<List<LinearIssue>>(emptyList()) }
    var loading by remember { mutableStateOf(false) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var reloadNonce by remember { mutableIntStateOf(0) }

    var query by remember { mutableStateOf("") }
    var stateFilter by remember { mutableStateOf<String?>(null) }
    var mineOnly by remember { mutableStateOf(false) }

    var detailIssue by remember { mutableStateOf<LinearIssue?>(null) }
    var newIssueOpen by remember { mutableStateOf(false) }
    var dispatchPayload by remember { mutableStateOf<DispatchPayload?>(null) }

    val dispatchedToast = stringResource(R.string.dispatch_sent_toast)
    val invalidKeyMsg = stringResource(R.string.linear_key_invalid)

    LaunchedEffect(linearApi, reloadNonce) {
        val api = linearApi ?: return@LaunchedEffect
        loading = true
        errorText = null
        try {
            val ws = api.fetchWorkspace()
            workspace = ws
            val chosen = ws.teams.firstOrNull { it.id == selectedTeamId } ?: ws.teams.firstOrNull()
            if (chosen != null) {
                selectedTeamId = chosen.id
                withContext(Dispatchers.IO) { linearStore.setSelectedTeamId(chosen.id) }
                issues = api.fetchIssues(chosen.id)
                loadedTeamId = chosen.id
            } else {
                issues = emptyList()
                loadedTeamId = null
            }
        } catch (c: CancellationException) {
            throw c
        } catch (e: Exception) {
            errorText = e.message ?: "Linear error"
        } finally {
            loading = false
        }
    }

    LaunchedEffect(linearApi, selectedTeamId) {
        val api = linearApi ?: return@LaunchedEffect
        val teamId = selectedTeamId ?: return@LaunchedEffect
        if (workspace == null || teamId == loadedTeamId) return@LaunchedEffect
        loading = true
        errorText = null
        try {
            withContext(Dispatchers.IO) { linearStore.setSelectedTeamId(teamId) }
            issues = api.fetchIssues(teamId)
            loadedTeamId = teamId
        } catch (c: CancellationException) {
            throw c
        } catch (e: Exception) {
            errorText = e.message ?: "Linear error"
        } finally {
            loading = false
        }
    }

    if (!keyLoaded) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp, color = Palette.accent)
        }
        return
    }

    val selectedTeam = remember(workspace, selectedTeamId) {
        workspace?.teams?.firstOrNull { it.id == selectedTeamId }
    }
    val progress = remember(issues) { summarizeLinearIssues(issues) }
    val filteredIssues = remember(issues, query, stateFilter, mineOnly, workspace?.viewer?.name) {
        filterLinearIssues(issues, query, stateFilter, mineOnly, workspace?.viewer?.name)
    }

    PullToRefreshBox(
        isRefreshing = loading,
        onRefresh = { reloadNonce++ },
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            contentPadding = PaddingValues(start = 12.dp, top = 8.dp, end = 12.dp, bottom = 12.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            if (linearApi == null) {
                item(key = "connect") {
                    LinearConnectCard(
                        onSave = { raw ->
                            val valid = validLinearKey(raw)
                            if (valid == null) {
                                onSay(invalidKeyMsg)
                            } else {
                                scope.launch {
                                    withContext(Dispatchers.IO) { linearStore.saveKey(valid) }
                                    apiKey = valid
                                }
                            }
                        },
                    )
                }
                item(key = "quick_task_card") {
                    HudCard(accentEdge = Palette.good) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.RocketLaunch, null, tint = Palette.good)
                            Spacer(Modifier.width(10.dp))
                            Column(Modifier.weight(1f)) {
                                Text(stringResource(R.string.dispatch_custom_cta), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold)
                                Text(stringResource(R.string.dispatch_custom_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            }
                        }
                        Spacer(Modifier.height(10.dp))
                        Button(
                            onClick = { dispatchPayload = DispatchPayload.Custom() },
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Icon(Icons.AutoMirrored.Rounded.Send, null, Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(stringResource(R.string.dispatch_custom_cta))
                        }
                        if (waitingProposals > 0) {
                            Spacer(Modifier.height(6.dp))
                            OutlinedButton(onClick = onOpenAgents, shape = RoundedCornerShape(12.dp), modifier = Modifier.fillMaxWidth()) {
                                Text(stringResource(R.string.tasks_review_queue, waitingProposals), color = Palette.warn)
                            }
                        }
                    }
                }
                if (history.records.isNotEmpty()) {
                    item(key = "tracker_offline") {
                        DispatchTrackerCard(
                            records = history.records,
                            machines = machines,
                            onOpenChat = onOpenChat,
                            onClear = history.clear,
                        )
                    }
                }
            } else {
                // Connected Linear Header Actions
                item(key = "actions") {
                    Row(
                        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (selectedTeam != null) {
                            GlassChip(
                                stringResource(R.string.linear_new_issue),
                                onClick = { newIssueOpen = true },
                                leading = { Icon(Icons.Rounded.Add, null, Modifier.size(16.dp), tint = Palette.accent) },
                            )
                        }
                        GlassChip(
                            stringResource(R.string.dispatch_custom_cta),
                            onClick = { dispatchPayload = DispatchPayload.Custom() },
                            leading = { Icon(Icons.Rounded.RocketLaunch, null, Modifier.size(15.dp), tint = Palette.good) },
                        )
                        GlassChip(
                            stringResource(R.string.refresh),
                            onClick = { reloadNonce++ },
                            leading = { Icon(Icons.Rounded.Refresh, null, Modifier.size(15.dp), tint = Palette.accent) },
                        )
                        GlassChip(
                            stringResource(R.string.linear_disconnect),
                            onClick = {
                                scope.launch {
                                    withContext(Dispatchers.IO) { linearStore.clearKey() }
                                    apiKey = null
                                    workspace = null
                                    issues = emptyList()
                                }
                            },
                            leading = { Icon(Icons.Rounded.LinkOff, null, Modifier.size(15.dp), tint = Palette.bad) },
                        )
                    }
                }

                // Team selector chips
                val teams = workspace?.teams.orEmpty()
                if (teams.isNotEmpty()) {
                    item(key = "teams") {
                        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            teams.forEach { team ->
                                GlassChip(
                                    "${team.key} · ${team.name}",
                                    onClick = { selectedTeamId = team.id },
                                    selected = team.id == selectedTeamId,
                                )
                            }
                        }
                    }
                }

                errorText?.let { err -> item(key = "err") { Banner(err, retry = { reloadNonce++ }) } }

                // Linear Progress HUD Card
                item(key = "progress") {
                    LinearProgressCard(
                        team = selectedTeam,
                        progress = progress,
                        issues = issues,
                        viewerName = workspace?.viewer?.name,
                        selectedStageType = stateFilter,
                        onSelectStage = { st -> stateFilter = if (stateFilter == st) null else st },
                    )
                }

                if (history.records.isNotEmpty()) {
                    item(key = "tracker_online") {
                        DispatchTrackerCard(
                            records = history.records,
                            machines = machines,
                            onOpenChat = onOpenChat,
                            onClear = history.clear,
                        )
                    }
                }

                // Search & Filters
                item(key = "search") {
                    OutlinedTextField(
                        value = query,
                        onValueChange = { query = it },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = { Text(stringResource(R.string.linear_search_hint)) },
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
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        GlassChip(stringResource(R.string.filter_all), { stateFilter = null }, selected = stateFilter == null)
                        GlassChip(stringResource(R.string.linear_state_started), { stateFilter = if (stateFilter == "started") null else "started" }, selected = stateFilter == "started")
                        GlassChip(stringResource(R.string.linear_state_todo), { stateFilter = if (stateFilter == "unstarted") null else "unstarted" }, selected = stateFilter == "unstarted")
                        GlassChip(stringResource(R.string.linear_state_backlog), { stateFilter = if (stateFilter == "backlog") null else "backlog" }, selected = stateFilter == "backlog")
                        GlassChip(stringResource(R.string.linear_state_done), { stateFilter = if (stateFilter == "completed") null else "completed" }, selected = stateFilter == "completed")
                        if (!workspace?.viewer?.name.isNullOrBlank()) {
                            GlassChip(stringResource(R.string.linear_filter_mine), { mineOnly = !mineOnly }, selected = mineOnly)
                        }
                    }
                }

                if (filteredIssues.isEmpty() && !loading) {
                    item(key = "empty_issues") { Empty(stringResource(R.string.linear_empty)) }
                }

                items(filteredIssues, key = { it.id }) { issue ->
                    LinearIssueCard(
                        issue = issue,
                        onClick = { detailIssue = issue },
                        onDispatch = {
                            val inProg = selectedTeam?.states?.let { earliestStateOfType(it, "started") }
                            dispatchPayload = DispatchPayload.Issue(issue, inProg)
                        },
                    )
                }
            }
        }
    }

    detailIssue?.let { issue ->
        LinearIssueDetailSheet(
            issue = issue,
            states = selectedTeam?.states.orEmpty(),
            onChangeState = { nextState ->
                val api = linearApi ?: return@LinearIssueDetailSheet
                scope.launch {
                    try {
                        if (api.updateIssueState(issue.id, nextState.id)) {
                            issues = issues.map { if (it.id == issue.id) it.copy(state = nextState) else it }
                            detailIssue = issue.copy(state = nextState)
                        }
                    } catch (c: CancellationException) {
                        throw c
                    } catch (e: Exception) {
                        onSay(e.message ?: "Linear error")
                    }
                }
            },
            onComment = { body ->
                val api = linearApi ?: return@LinearIssueDetailSheet
                scope.launch {
                    try {
                        api.addComment(issue.id, body)
                        onSay(context.getString(R.string.linear_comment_sent))
                    } catch (c: CancellationException) {
                        throw c
                    } catch (e: Exception) {
                        onSay(e.message ?: "Linear error")
                    }
                }
            },
            onDispatch = {
                val inProg = selectedTeam?.states?.let { earliestStateOfType(it, "started") }
                detailIssue = null
                dispatchPayload = DispatchPayload.Issue(issue, inProg)
            },
            onDismiss = { detailIssue = null },
        )
    }

    if (newIssueOpen && selectedTeam != null && linearApi != null) {
        NewLinearIssueDialog(
            team = selectedTeam,
            onCreate = { title, desc, priority ->
                scope.launch {
                    try {
                        val created = linearApi.createIssue(selectedTeam.id, title, desc, priority)
                        issues = listOf(created) + issues
                        newIssueOpen = false
                    } catch (c: CancellationException) {
                        throw c
                    } catch (e: Exception) {
                        onSay(e.message ?: "Linear error")
                    }
                }
            },
            onDismiss = { newIssueOpen = false },
        )
    }

    dispatchPayload?.let { payload ->
        DispatchSheet(
            payload = payload,
            machines = machines,
            secrets = secrets,
            linearApi = linearApi,
            onRecord = history.add,
            onDispatched = { server, paneId, movedIssueId, newState ->
                if (movedIssueId != null && newState != null) {
                    issues = issues.map { if (it.id == movedIssueId) it.copy(state = newState) else it }
                }
                onSay(dispatchedToast.format(server.label))
                if (paneId != null) onOpenChat(server, paneId)
            },
            onDismiss = { dispatchPayload = null },
            onError = onSay,
        )
    }
}

@Composable
private fun LinearConnectCard(onSave: (String) -> Unit) {
    var key by remember { mutableStateOf("") }
    HudCard(accentEdge = Palette.accent) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.AutoMirrored.Rounded.Assignment, null, tint = Palette.accent)
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.linear_connect_title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Text(stringResource(R.string.linear_connect_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        }
        Spacer(Modifier.height(12.dp))
        OutlinedTextField(
            value = key,
            onValueChange = { key = it },
            modifier = Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.linear_api_key)) },
            placeholder = { Text("lin_api_...") },
            leadingIcon = { Icon(Icons.Rounded.Key, null, tint = Palette.accent) },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
        )
        Spacer(Modifier.height(10.dp))
        Button(
            onClick = { onSave(key) },
            enabled = key.isNotBlank(),
            shape = RoundedCornerShape(12.dp),
            colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
            modifier = Modifier.fillMaxWidth().height(48.dp),
        ) {
            Text(stringResource(R.string.linear_connect_action), fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
private fun LinearProgressCard(
    team: LinearTeam?,
    progress: LinearProgress,
    issues: List<LinearIssue>,
    viewerName: String?,
    selectedStageType: String?,
    onSelectStage: (String) -> Unit,
) {
    val flowStages = remember(progress) { linearFlow(progress) }
    val priorityCounts = remember(issues) { openByPriority(issues) }
    val hasPrioritized = remember(priorityCounts) { (1..4).any { priorityCounts[it] > 0 } }
    val segments = listOf(
        ChartSegment(stringResource(R.string.linear_state_done), progress.done, Palette.good),
        ChartSegment(stringResource(R.string.linear_state_started), progress.inProgress, Palette.accent),
        ChartSegment(stringResource(R.string.linear_state_todo), progress.todo, Palette.warn),
        ChartSegment(stringResource(R.string.linear_state_backlog), progress.backlog, Palette.line),
    )
    val flowNodes = flowStages.map { (stage, count) ->
        when (stage) {
            LinearFlowStage.Backlog -> FlowNode(stage.stateType, stringResource(R.string.linear_state_backlog), count, Palette.muted, count > 0)
            LinearFlowStage.Todo -> FlowNode(stage.stateType, stringResource(R.string.linear_state_todo), count, Palette.warn, count > 0)
            LinearFlowStage.InProgress -> FlowNode(stage.stateType, stringResource(R.string.linear_state_started), count, Palette.accent, count > 0)
            LinearFlowStage.Done -> FlowNode(stage.stateType, stringResource(R.string.linear_state_done), count, Palette.good, count > 0)
        }
    }

    HudCard(accentEdge = Palette.accent) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(
                    team?.let { "${it.key} · ${it.name}" } ?: "Linear",
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val cycle = team?.activeCycle
                val meta = listOfNotNull(
                    viewerName,
                    cycle?.let { "Cycle ${it.number} (${(it.progress * 100).toInt()}%)" },
                ).joinToString(" · ")
                if (meta.isNotEmpty()) {
                    Text(meta, style = MaterialTheme.typography.labelSmall, fontFamily = FontFamily.Monospace, color = Palette.muted)
                }
            }
            StatusPill("${progress.completionPercent}%", Palette.good)
        }
        Spacer(Modifier.height(10.dp))
        WorkFlowDiagram(
            nodes = flowNodes,
            selectedKey = selectedStageType,
            onSelect = onSelectStage,
        )
        if (progress.total > 0) {
            Spacer(Modifier.height(12.dp))
            ProgressDonutChart(
                segments = segments,
                centerValue = "${progress.completionPercent}%",
                centerLabel = "${progress.done}/${progress.total}",
            )
        }
        if (hasPrioritized) {
            Spacer(Modifier.height(10.dp))
            PriorityBreakdownChart(priorityCounts)
        }
    }
}

private fun stateTone(type: String) = when (type) {
    "completed" -> Palette.good
    "started" -> Palette.accent
    "canceled" -> Palette.bad
    "unstarted" -> Palette.warn
    else -> Palette.muted
}

@Composable
private fun LinearIssueCard(issue: LinearIssue, onClick: () -> Unit, onDispatch: () -> Unit) {
    val tone = stateTone(issue.state.type)
    HudCard(accentEdge = tone, onClick = onClick) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            StatusPill(issue.identifier, Palette.accent)
            StatusPill(issue.state.name, tone, dot = true)
            if (issue.priority in 1..4) {
                StatusPill(priorityLabel(issue.priority), if (issue.priority <= 2) Palette.bad else Palette.warn)
            }
            Spacer(Modifier.weight(1f))
            IconButton(onClick = onDispatch, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.RocketLaunch, stringResource(R.string.dispatch_send), Modifier.size(18.dp), tint = Palette.accent)
            }
        }
        Spacer(Modifier.height(6.dp))
        Text(issue.title, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
        val meta = buildList {
            issue.assigneeName?.let { add(it) }
            addAll(issue.labels.take(3))
        }
        if (meta.isNotEmpty()) {
            Spacer(Modifier.height(6.dp))
            Text(meta.joinToString(" · "), style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LinearIssueDetailSheet(
    issue: LinearIssue,
    states: List<LinearWorkflowState>,
    onChangeState: (LinearWorkflowState) -> Unit,
    onComment: (String) -> Unit,
    onDispatch: () -> Unit,
    onDismiss: () -> Unit,
) {
    var comment by remember { mutableStateOf("") }
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        LazyColumn(
            Modifier.navigationBarsPadding(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item(key = "hdr") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    StatusPill(issue.identifier, Palette.accent)
                    Spacer(Modifier.width(8.dp))
                    StatusPill(issue.state.name, stateTone(issue.state.type), dot = true)
                    Spacer(Modifier.weight(1f))
                    IconButton(onClick = onDismiss) { Icon(Icons.Rounded.Close, stringResource(R.string.close), tint = Palette.muted) }
                }
                Spacer(Modifier.height(6.dp))
                Text(issue.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            }
            issue.description?.takeIf { it.isNotBlank() }?.let { desc ->
                item(key = "desc") {
                    HudCard {
                        Text(desc, style = MaterialTheme.typography.bodySmall, color = Palette.text)
                    }
                }
            }
            if (states.isNotEmpty()) {
                item(key = "states") {
                    SectionHeader(stringResource(R.string.linear_change_state))
                    Spacer(Modifier.height(8.dp))
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        states.forEach { st ->
                            GlassChip(
                                st.name,
                                onClick = { onChangeState(st) },
                                selected = st.id == issue.state.id,
                                leading = { Dot(stateTone(st.type)) },
                            )
                        }
                    }
                }
            }
            item(key = "dispatch") {
                Button(
                    onClick = onDispatch,
                    shape = RoundedCornerShape(14.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                    modifier = Modifier.fillMaxWidth().height(48.dp),
                ) {
                    Icon(Icons.Rounded.RocketLaunch, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.dispatch_to_agent), fontWeight = FontWeight.SemiBold)
                }
            }
            item(key = "comment") {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = comment,
                        onValueChange = { comment = it },
                        modifier = Modifier.weight(1f),
                        placeholder = { Text(stringResource(R.string.linear_comment_hint)) },
                        maxLines = 3,
                    )
                    IconButton(
                        onClick = {
                            if (comment.isNotBlank()) {
                                onComment(comment)
                                comment = ""
                            }
                        },
                        enabled = comment.isNotBlank(),
                    ) {
                        Icon(Icons.AutoMirrored.Rounded.Send, stringResource(R.string.send), tint = Palette.accent)
                    }
                }
                Spacer(Modifier.height(12.dp))
            }
        }
    }
}

@Composable
private fun NewLinearIssueDialog(
    team: LinearTeam,
    onCreate: (title: String, description: String?, priority: Int) -> Unit,
    onDismiss: () -> Unit,
) {
    var title by remember { mutableStateOf("") }
    var description by remember { mutableStateOf("") }
    var priority by remember { mutableIntStateOf(0) }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text("${team.key} · ${stringResource(R.string.linear_new_issue)}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(title, { title = it }, Modifier.fillMaxWidth(), label = { Text(stringResource(R.string.dispatch_custom_title)) }, singleLine = true)
                OutlinedTextField(description, { description = it }, Modifier.fillMaxWidth(), label = { Text(stringResource(R.string.dispatch_custom_body)) }, minLines = 3)
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf(0 to "—", 1 to "P0", 2 to "P1", 3 to "P2", 4 to "P3").forEach { (p, label) ->
                        GlassChip(label, { priority = p }, selected = priority == p)
                    }
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(onClick = { onCreate(title, description.ifBlank { null }, priority) }, enabled = title.isNotBlank()) {
                Text(stringResource(R.string.save))
            }
        },
    )
}
