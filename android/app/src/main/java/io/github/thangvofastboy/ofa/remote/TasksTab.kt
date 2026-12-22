package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Assignment
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.FilterList
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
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

/** The Tasks tab: Linear issues, or the agent tasks of the computer. */
@Composable
fun TasksTab(
    machines: List<MachineTelemetry>,
    secrets: MutableMap<String, String>,
    waitingProposals: Int,
    onOpenAgents: () -> Unit,
    onOpenChat: (Server, String) -> Unit,
    onSay: (String) -> Unit,
    dispatchHistory: DispatchHistoryState? = null,
    onOpenAgent: (Server, String) -> Unit = onOpenChat,
) {
    var agentView by rememberSaveable { mutableStateOf(false) }
    val clipboard = LocalContext.current.getSystemService(android.content.ClipboardManager::class.java)
    Column(Modifier.fillMaxSize()) {
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(horizontal = 10.dp + LocalReadableGutter.current, vertical = 4.dp).height(34.dp)) {
            listOf(false to R.string.tasks_view_linear, true to R.string.tasks_view_agents).forEachIndexed { idx, (agents, label) ->
                SegmentedButton(
                    selected = agentView == agents,
                    onClick = { agentView = agents },
                    shape = SegmentedButtonDefaults.itemShape(idx, 2),
                    icon = {},
                ) { Text(stringResource(label), style = MaterialTheme.typography.labelSmall, maxLines = 1) }
            }
        }
        Box(Modifier.weight(1f)) {
            if (agentView) {
                AgentTasksPanel(
                    machines = machines,
                    secrets = secrets,
                    onSay = onSay,
                    onCopyCode = { clipboard?.setPrimaryClip(android.content.ClipData.newPlainText("code", it)) },
                    onOpenAgent = onOpenAgent,
                )
            } else {
                LinearTasksTab(machines, secrets, waitingProposals, onOpenAgents, onOpenChat, onSay, dispatchHistory)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LinearTasksTab(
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
    var viewMode by remember { mutableStateOf("issues") }

    val linearApi = remember(apiKey) { apiKey?.let(::LinearApi) }
    var workspace by remember(apiKey) { mutableStateOf<LinearWorkspace?>(null) }
    var selectedTeamIds by remember(apiKey) { mutableStateOf<Set<String>>(emptySet()) }
    var loadedTeamIds by remember(apiKey) { mutableStateOf<Set<String>?>(null) }
    var issues by remember(apiKey) { mutableStateOf<List<LinearIssue>>(emptyList()) }
    var loading by remember { mutableStateOf(false) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var reloadNonce by remember { mutableIntStateOf(0) }

    var query by remember { mutableStateOf("") }
    var stateFilter by remember { mutableStateOf<String?>(null) }
    var assigneeFilter by remember { mutableStateOf<String?>(null) }
    var projectFilter by remember { mutableStateOf<String?>(null) }
    var priorityFilter by remember { mutableStateOf<Int?>(null) }

    var teamsSheetOpen by remember { mutableStateOf(false) }
    var assigneeSheetOpen by remember { mutableStateOf(false) }
    var projectSheetOpen by remember { mutableStateOf(false) }
    var overflowOpen by remember { mutableStateOf(false) }

    var detailIssue by remember { mutableStateOf<LinearIssue?>(null) }
    var newIssueOpen by remember { mutableStateOf(false) }
    var dispatchPayload by remember { mutableStateOf<DispatchPayload?>(null) }

    val dispatchedToast = stringResource(R.string.dispatch_sent_toast)
    val invalidKeyMsg = stringResource(R.string.linear_key_invalid)
    val savedTeamsToast = stringResource(R.string.linear_teams_saved_toast)

    LaunchedEffect(linearStore) {
        val (loadedKey, loadedTeams, loadedMode) = withContext(Dispatchers.IO) {
            Triple(linearStore.loadKey(), linearStore.selectedTeamIds(), linearStore.viewMode())
        }
        apiKey = loadedKey
        viewMode = loadedMode
        selectedTeamIds = loadedTeams
        keyLoaded = true
    }

    fun applyTeamSelection(next: Set<String>, toast: Boolean = false) {
        if (next.isEmpty()) return
        selectedTeamIds = next
        val currentProject = workspace?.projects?.firstOrNull { it.id == projectFilter }
        if (currentProject != null && currentProject.teamIds.none { it in next }) {
            projectFilter = null
        }
        scope.launch(Dispatchers.IO) { linearStore.setSelectedTeamIds(next) }
        if (toast) onSay(savedTeamsToast.format(next.size))
    }

    LaunchedEffect(linearApi, keyLoaded, reloadNonce) {
        if (!keyLoaded) return@LaunchedEffect
        val api = linearApi ?: return@LaunchedEffect
        loading = true
        errorText = null
        try {
            val ws = api.fetchWorkspace()
            workspace = ws
            val picked = resolveLinearTeamSelection(selectedTeamIds, ws.teams)
            if (picked.isNotEmpty()) {
                if (picked != selectedTeamIds) {
                    selectedTeamIds = picked
                    withContext(Dispatchers.IO) { linearStore.setSelectedTeamIds(picked) }
                }
                loadedTeamIds = picked
                issues = api.fetchIssuesForTeams(picked.toList())
            } else {
                issues = emptyList()
                loadedTeamIds = emptySet()
            }
        } catch (c: CancellationException) {
            throw c
        } catch (e: Exception) {
            if (issues.isEmpty()) loadedTeamIds = null
            errorText = e.message ?: "Linear error"
        } finally {
            loading = false
        }
    }

    LaunchedEffect(linearApi, selectedTeamIds) {
        val api = linearApi ?: return@LaunchedEffect
        if (workspace == null || selectedTeamIds == loadedTeamIds || selectedTeamIds.isEmpty()) return@LaunchedEffect
        loading = true
        errorText = null
        try {
            withContext(Dispatchers.IO) { linearStore.setSelectedTeamIds(selectedTeamIds) }
            issues = api.fetchIssuesForTeams(selectedTeamIds.toList())
            loadedTeamIds = selectedTeamIds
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

    val allTeams = workspace?.teams.orEmpty()
    val activeTeams = remember(allTeams, selectedTeamIds) {
        allTeams.filter { it.id in selectedTeamIds }
    }
    val primaryTeam = activeTeams.firstOrNull() ?: allTeams.firstOrNull()
    val progress = remember(issues) { summarizeLinearIssues(issues) }
    val filteredIssues = remember(issues, query, stateFilter, assigneeFilter, projectFilter, priorityFilter, selectedTeamIds, workspace?.viewer?.name) {
        filterLinearIssues(
            issues = issues,
            query = query,
            stateType = stateFilter,
            mineOnly = assigneeFilter == "__mine__",
            viewerName = workspace?.viewer?.name,
            teamIds = selectedTeamIds,
            assigneeFilter = assigneeFilter,
            projectId = projectFilter,
            priority = priorityFilter,
        )
    }
    val projectSummaries = remember(workspace?.projects, issues, selectedTeamIds, query) {
        summarizeLinearProjects(workspace?.projects.orEmpty(), issues, selectedTeamIds, query)
    }
    val assigneeNames = remember(issues) {
        issues.mapNotNull { it.assigneeName?.takeIf(String::isNotBlank) }.distinct().sorted()
    }
    val teamScopeSummary = when {
        activeTeams.isEmpty() -> "Linear"
        activeTeams.size == 1 -> "${activeTeams[0].key} · ${activeTeams[0].name}"
        activeTeams.size == allTeams.size && allTeams.size > 1 -> stringResource(R.string.linear_all_teams_count, activeTeams.size)
        else -> activeTeams.joinToString(", ") { it.key }
    }

    PullToRefreshBox(
        isRefreshing = loading,
        onRefresh = { reloadNonce++ },
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            contentPadding = readablePadding(horizontal = 10.dp, top = 6.dp, bottom = 12.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(8.dp),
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
                // Compact Top Bar: Multi-Team button + Issues|Projects segmented toggle + compact actions
                item(key = "topbar") {
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        val teamBtnLabel = when {
                            activeTeams.size == 1 -> activeTeams[0].key
                            activeTeams.size == allTeams.size && allTeams.isNotEmpty() -> stringResource(R.string.linear_all_teams_count, activeTeams.size)
                            activeTeams.isNotEmpty() -> "${activeTeams.size} teams"
                            else -> stringResource(R.string.linear_teams_label)
                        }
                        GlassChip(
                            label = "$teamBtnLabel ▾",
                            onClick = { teamsSheetOpen = true },
                            selected = allTeams.isNotEmpty(),
                            leading = { Icon(Icons.Rounded.Groups, null, Modifier.size(15.dp), tint = Palette.accent) },
                        )
                        SingleChoiceSegmentedButtonRow(Modifier.weight(1f).height(34.dp)) {
                            listOf("issues" to R.string.linear_view_issues, "projects" to R.string.linear_view_projects).forEachIndexed { idx, (mode, labelRes) ->
                                SegmentedButton(
                                    selected = viewMode == mode,
                                    onClick = {
                                        viewMode = mode
                                        scope.launch(Dispatchers.IO) { linearStore.setViewMode(mode) }
                                    },
                                    shape = SegmentedButtonDefaults.itemShape(idx, 2),
                                    icon = {},
                                ) {
                                    Text(
                                        stringResource(labelRes),
                                        style = MaterialTheme.typography.labelSmall,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }
                        if (primaryTeam != null) {
                            GlassIconButton(Icons.Rounded.Add, stringResource(R.string.linear_new_issue), { newIssueOpen = true }, size = 34.dp)
                        }
                        Box {
                            GlassIconButton(Icons.Default.MoreVert, stringResource(R.string.more_options), { overflowOpen = true }, size = 34.dp)
                            SaasMenu(expanded = overflowOpen, onDismissRequest = { overflowOpen = false }) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.dispatch_custom_cta)) },
                                    leadingIcon = { Icon(Icons.Rounded.RocketLaunch, null, tint = Palette.good) },
                                    onClick = { overflowOpen = false; dispatchPayload = DispatchPayload.Custom() },
                                )
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.refresh)) },
                                    leadingIcon = { Icon(Icons.Rounded.Refresh, null, tint = Palette.accent) },
                                    onClick = { overflowOpen = false; reloadNonce++ },
                                )
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.linear_disconnect)) },
                                    leadingIcon = { Icon(Icons.Rounded.LinkOff, null, tint = Palette.bad) },
                                    onClick = {
                                        overflowOpen = false
                                        scope.launch {
                                            withContext(Dispatchers.IO) { linearStore.clearKey() }
                                            apiKey = null
                                            workspace = null
                                            issues = emptyList()
                                        }
                                    },
                                )
                            }
                        }
                    }
                }

                if (allTeams.size > 1) {
                    item(key = "team_chips") {
                        Row(
                            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            val allSelected = selectedTeamIds.size == allTeams.size
                            GlassChip(
                                label = stringResource(R.string.filter_all),
                                onClick = { applyTeamSelection(allTeams.mapTo(LinkedHashSet()) { it.id }) },
                                selected = allSelected,
                            )
                            allTeams.forEach { team ->
                                val teamSelected = team.id in selectedTeamIds
                                val label = if (allTeams.size <= 3) "${team.key} · ${team.name}" else team.key
                                GlassChip(
                                    label = label,
                                    onClick = { applyTeamSelection(toggleLinearTeamSelection(selectedTeamIds, team.id)) },
                                    selected = teamSelected,
                                )
                            }
                        }
                    }
                }

                errorText?.let { err -> item(key = "err") { Banner(err, retry = { reloadNonce++ }) } }

                // Compact, viewport-fitted Progress + WorkFlow Card (Donut & Priority collapsible)
                item(key = "progress") {
                    LinearProgressCard(
                        scopeLabel = teamScopeSummary,
                        cycle = if (activeTeams.size == 1) activeTeams[0].activeCycle else null,
                        progress = progress,
                        issues = issues,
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

                // Compact Search field
                item(key = "search") {
                    OutlinedTextField(
                        value = query,
                        onValueChange = { query = it },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = { Text(stringResource(R.string.linear_search_hint), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        leadingIcon = { Icon(Icons.Rounded.Search, null, tint = Palette.muted) },
                        trailingIcon = if (query.isNotEmpty()) {
                            { IconButton(onClick = { query = "" }) { Icon(Icons.Rounded.Close, stringResource(R.string.close), tint = Palette.muted) } }
                        } else null,
                        singleLine = true,
                        shape = RoundedCornerShape(12.dp),
                        textStyle = MaterialTheme.typography.bodySmall,
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = Palette.accent,
                            unfocusedBorderColor = Palette.outlineVariant,
                            focusedContainerColor = Palette.surfaceContainer,
                            unfocusedContainerColor = Palette.surfaceContainer,
                        ),
                    )
                }

                // Rich Interactive Filters (Assignee, Project, State, Priority, Reset)
                if (viewMode == "issues") {
                    item(key = "filters") {
                        val hasAnyFilter = stateFilter != null || assigneeFilter != null || projectFilter != null || priorityFilter != null
                        val assigneeLabel = when (assigneeFilter) {
                            null -> stringResource(R.string.linear_filter_assignee)
                            "__mine__" -> stringResource(R.string.linear_filter_mine)
                            "__unassigned__" -> stringResource(R.string.linear_filter_unassigned)
                            else -> assigneeFilter!!
                        }
                        val projectLabel = when (projectFilter) {
                            null -> stringResource(R.string.linear_filter_project)
                            "__none__" -> stringResource(R.string.linear_filter_no_project)
                            else -> workspace?.projects?.firstOrNull { it.id == projectFilter }?.name ?: stringResource(R.string.linear_filter_project)
                        }
                        Row(
                            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            GlassChip(
                                label = assigneeLabel,
                                onClick = { assigneeSheetOpen = true },
                                selected = assigneeFilter != null,
                                leading = { Icon(Icons.Rounded.FilterList, null, Modifier.size(13.dp), tint = if (assigneeFilter != null) Palette.accent else Palette.muted) },
                            )
                            GlassChip(
                                label = projectLabel,
                                onClick = { projectSheetOpen = true },
                                selected = projectFilter != null,
                            )
                            GlassChip(stringResource(R.string.linear_state_started), { stateFilter = if (stateFilter == "started") null else "started" }, selected = stateFilter == "started")
                            GlassChip(stringResource(R.string.linear_state_todo), { stateFilter = if (stateFilter == "unstarted") null else "unstarted" }, selected = stateFilter == "unstarted")
                            GlassChip(stringResource(R.string.linear_state_backlog), { stateFilter = if (stateFilter == "backlog") null else "backlog" }, selected = stateFilter == "backlog")
                            GlassChip(stringResource(R.string.linear_state_done), { stateFilter = if (stateFilter == "completed") null else "completed" }, selected = stateFilter == "completed")
                            listOf(1 to "P0", 2 to "P1", 3 to "P2").forEach { (p, tag) ->
                                GlassChip(tag, { priorityFilter = if (priorityFilter == p) null else p }, selected = priorityFilter == p, monospace = true)
                            }
                            if (hasAnyFilter) {
                                GlassChip(stringResource(R.string.linear_filter_reset), {
                                    stateFilter = null
                                    assigneeFilter = null
                                    projectFilter = null
                                    priorityFilter = null
                                })
                            }
                        }
                    }

                    if (filteredIssues.isEmpty() && !loading) {
                        item(key = "empty_issues") { Empty(stringResource(R.string.linear_empty)) }
                    }

                    items(filteredIssues, key = { it.id }) { issue ->
                        LinearIssueCard(
                            issue = issue,
                            showTeamKey = activeTeams.size > 1,
                            onClick = { detailIssue = issue },
                            onDispatch = {
                                val teamStates = allTeams.firstOrNull { it.id == issue.teamId }?.states.orEmpty()
                                val inProg = earliestStateOfType(teamStates, "started")
                                dispatchPayload = DispatchPayload.Issue(issue, inProg)
                            },
                        )
                    }
                } else {
                    if (projectSummaries.isEmpty() && !loading) {
                        item(key = "empty_projects") { Empty(stringResource(R.string.linear_projects_empty)) }
                    }

                    items(projectSummaries, key = { it.project.id }) { summary ->
                        LinearProjectCard(summary) {
                            projectFilter = summary.project.id
                            viewMode = "issues"
                            scope.launch(Dispatchers.IO) { linearStore.setViewMode("issues") }
                        }
                    }
                }
            }
        }
    }

    if (teamsSheetOpen && allTeams.isNotEmpty()) {
        LinearTeamsSheet(
            teams = allTeams,
            selected = selectedTeamIds,
            onApply = { next ->
                applyTeamSelection(next, toast = true)
                teamsSheetOpen = false
            },
            onDismiss = { teamsSheetOpen = false },
        )
    }

    if (assigneeSheetOpen) {
        LinearOptionSheet(
            title = stringResource(R.string.linear_filter_assignee),
            options = buildList {
                add(null to stringResource(R.string.filter_all))
                if (!workspace?.viewer?.name.isNullOrBlank()) {
                    add("__mine__" to stringResource(R.string.linear_filter_mine))
                }
                add("__unassigned__" to stringResource(R.string.linear_filter_unassigned))
                assigneeNames.forEach { name -> add(name to name) }
            },
            current = assigneeFilter,
            onPick = { assigneeFilter = it; assigneeSheetOpen = false },
            onDismiss = { assigneeSheetOpen = false },
        )
    }

    if (projectSheetOpen) {
        LinearOptionSheet(
            title = stringResource(R.string.linear_filter_project),
            options = buildList {
                add(null to stringResource(R.string.filter_all))
                add("__none__" to stringResource(R.string.linear_filter_no_project))
                workspace?.projects.orEmpty()
                    .filter { selectedTeamIds.isEmpty() || it.teamIds.any { tid -> tid in selectedTeamIds } }
                    .forEach { proj -> add(proj.id to proj.name) }
            },
            current = projectFilter,
            onPick = { projectFilter = it; projectSheetOpen = false },
            onDismiss = { projectSheetOpen = false },
        )
    }

    detailIssue?.let { issue ->
        val issueStates = allTeams.firstOrNull { it.id == issue.teamId }?.states.orEmpty()
        val commentSentText = stringResource(R.string.linear_comment_sent)
        LinearIssueDetailSheet(
            issue = issue,
            states = issueStates,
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
                        onSay(commentSentText)
                    } catch (c: CancellationException) {
                        throw c
                    } catch (e: Exception) {
                        onSay(e.message ?: "Linear error")
                    }
                }
            },
            onDispatch = {
                val inProg = earliestStateOfType(issueStates, "started")
                detailIssue = null
                dispatchPayload = DispatchPayload.Issue(issue, inProg)
            },
            onDismiss = { detailIssue = null },
        )
    }

    if (newIssueOpen && primaryTeam != null && linearApi != null) {
        NewLinearIssueDialog(
            team = primaryTeam,
            onCreate = { title, desc, priority ->
                scope.launch {
                    try {
                        val created = linearApi.createIssue(primaryTeam.id, title, desc, priority)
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
    scopeLabel: String,
    cycle: LinearCycle?,
    progress: LinearProgress,
    issues: List<LinearIssue>,
    selectedStageType: String?,
    onSelectStage: (String) -> Unit,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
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
        Row(
            Modifier.fillMaxWidth().clickable { expanded = !expanded },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    scopeLabel,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val sub = listOfNotNull(
                    "${progress.done}/${progress.total}",
                    cycle?.let { "Cycle ${it.number} · ${(it.progress * 100).toInt()}%" },
                ).joinToString(" · ")
                Text(sub, style = MaterialTheme.typography.labelSmall, fontFamily = FontFamily.Monospace, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            StatusPill("${progress.completionPercent}%", Palette.good)
            Spacer(Modifier.width(4.dp))
            Icon(
                if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                null,
                Modifier.size(18.dp),
                tint = Palette.muted,
            )
        }
        Spacer(Modifier.height(8.dp))
        WorkFlowDiagram(
            nodes = flowNodes,
            selectedKey = selectedStageType,
            onSelect = onSelectStage,
        )
        if (expanded && progress.total > 0) {
            Spacer(Modifier.height(10.dp))
            ProgressDonutChart(
                segments = segments,
                centerValue = "${progress.completionPercent}%",
                centerLabel = "${progress.done}/${progress.total}",
            )
            if (hasPrioritized) {
                Spacer(Modifier.height(8.dp))
                PriorityBreakdownChart(priorityCounts)
            }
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
private fun LinearIssueCard(
    issue: LinearIssue,
    showTeamKey: Boolean,
    onClick: () -> Unit,
    onDispatch: () -> Unit,
) {
    val tone = stateTone(issue.state.type)
    HudCard(accentEdge = tone, onClick = onClick) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                issue.identifier,
                style = MaterialTheme.typography.labelSmall,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
                color = Palette.accent,
                maxLines = 1,
            )
            Dot(tone)
            Text(
                issue.state.name,
                style = MaterialTheme.typography.labelSmall,
                color = tone,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            if (issue.priority in 1..4) {
                StatusPill(priorityLabel(issue.priority), if (issue.priority <= 2) Palette.bad else Palette.warn)
            }
            Spacer(Modifier.weight(1f))
            IconButton(onClick = onDispatch, modifier = Modifier.size(32.dp)) {
                Icon(Icons.Rounded.RocketLaunch, stringResource(R.string.dispatch_send), Modifier.size(16.dp), tint = Palette.accent)
            }
        }
        Spacer(Modifier.height(3.dp))
        Text(
            issue.title,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        val meta = listOfNotNull(
            issue.teamKey.takeIf { showTeamKey && it.isNotEmpty() },
            issue.projectName,
            issue.assigneeName,
        )
        if (meta.isNotEmpty()) {
            Spacer(Modifier.height(3.dp))
            Text(
                meta.joinToString(" · "),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun LinearProjectCard(summary: LinearProjectSummary, onClick: () -> Unit) {
    val proj = summary.project
    val tone = when (proj.state.lowercase()) {
        "completed" -> Palette.good
        "started" -> Palette.accent
        "canceled" -> Palette.bad
        else -> Palette.warn
    }
    HudCard(accentEdge = tone, onClick = onClick) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                proj.name,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            StatusPill("${summary.percent}%", tone)
        }
        Spacer(Modifier.height(6.dp))
        Box(
            Modifier
                .fillMaxWidth()
                .height(5.dp)
                .clip(RoundedCornerShape(3.dp))
                .background(Palette.surfaceContainerHighest),
        ) {
            if (summary.percent > 0) {
                Box(
                    Modifier
                        .fillMaxWidth((summary.percent / 100f).coerceIn(0.04f, 1f))
                        .fillMaxHeight()
                        .clip(RoundedCornerShape(3.dp))
                        .background(tone),
                )
            }
        }
        val meta = listOfNotNull(
            "${summary.done}/${summary.total}",
            "${summary.active} ${stringResource(R.string.linear_state_started).lowercase()}",
            proj.leadName,
        )
        Spacer(Modifier.height(4.dp))
        Text(
            meta.joinToString(" · "),
            style = MaterialTheme.typography.labelSmall,
            color = Palette.muted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LinearTeamsSheet(
    teams: List<LinearTeam>,
    selected: Set<String>,
    onApply: (Set<String>) -> Unit,
    onDismiss: () -> Unit,
) {
    var draft by remember(selected) { mutableStateOf(selected) }
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding()) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.linear_teams_title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                    Text(stringResource(R.string.linear_teams_saved_hint), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                }
                TextButton(onClick = { draft = teams.mapTo(LinkedHashSet()) { it.id } }) {
                    Text(stringResource(R.string.linear_select_all))
                }
            }
            Spacer(Modifier.height(6.dp))
            LazyColumn(Modifier.heightIn(max = 320.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                items(teams, key = { it.id }) { team ->
                    val checked = team.id in draft
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .clickable {
                                draft = toggleLinearTeamSelection(draft, team.id)
                            }
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(checked = checked, onCheckedChange = null)
                        Spacer(Modifier.width(8.dp))
                        Text(
                            "${team.key} · ${team.name}",
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        if (teams.size > 1) {
                            TextButton(onClick = { draft = setOf(team.id) }) {
                                Text(stringResource(R.string.linear_team_only), style = MaterialTheme.typography.labelSmall)
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.height(10.dp))
            Button(
                onClick = { onApply(draft) },
                enabled = draft.isNotEmpty(),
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.save))
            }
            Spacer(Modifier.height(14.dp))
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LinearOptionSheet(
    title: String,
    options: List<Pair<String?, String>>,
    current: String?,
    onPick: (String?) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding()) {
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(8.dp))
            LazyColumn(Modifier.heightIn(max = 320.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                items(options, key = { it.first ?: "__all__" }) { (value, label) ->
                    val selected = value == current
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (selected) Palette.accentSoft else Palette.surfaceContainerLow)
                            .clickable { onPick(value) }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (selected) Icon(Icons.Rounded.Check, null, Modifier.size(18.dp), tint = Palette.accent)
                    }
                }
            }
            Spacer(Modifier.height(14.dp))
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
