package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.rounded.AddCircleOutline
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val NEW_AGENT_SETTLE_MS = 1_500L

sealed interface DispatchPayload {
    data class Issue(val issue: LinearIssue, val inProgressState: LinearWorkflowState?) : DispatchPayload
    data class Custom(val initialTitle: String = "", val initialBody: String = "") : DispatchPayload
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DispatchSheet(
    payload: DispatchPayload,
    machines: List<MachineTelemetry>,
    secrets: MutableMap<String, String>,
    linearApi: LinearApi?,
    onDispatched: (server: Server, paneId: String?, movedIssueId: String?, newState: LinearWorkflowState?) -> Unit,
    onDismiss: () -> Unit,
    onError: (String) -> Unit,
    preselectedOrigin: String? = null,
    onRecord: (DispatchRecord) -> Unit = {},
) {
    val onlineMachines = remember(machines) { machines.filter { it.link == MachineLink.Online } }
    val recommended = remember(onlineMachines) { leastLoaded(onlineMachines) }
    var selectedOrigin by remember(onlineMachines, preselectedOrigin) {
        val explicit = preselectedOrigin?.takeIf { org -> onlineMachines.any { it.server.origin == org } }
        mutableStateOf(explicit ?: recommended?.server?.origin ?: onlineMachines.firstOrNull()?.server?.origin)
    }
    val selectedMachine = remember(onlineMachines, selectedOrigin) {
        onlineMachines.firstOrNull { it.server.origin == selectedOrigin } ?: onlineMachines.firstOrNull()
    }
    var selectedPaneId by remember(selectedMachine?.server?.origin) { mutableStateOf<String?>(null) } // null = New agent
    var selectedRuntime by remember { mutableStateOf(AgentRuntime.Claude) }
    var selectedTemplate by remember { mutableStateOf<TaskTemplate?>(null) }
    var customTitle by remember { mutableStateOf((payload as? DispatchPayload.Custom)?.initialTitle.orEmpty()) }
    var customBody by remember { mutableStateOf((payload as? DispatchPayload.Custom)?.initialBody.orEmpty()) }
    var extraNote by remember { mutableStateOf("") }
    var moveState by remember { mutableStateOf(true) }
    var needsSecret by remember { mutableStateOf(false) }
    var secretInput by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    val canSend = selectedMachine != null && !busy && when (payload) {
        is DispatchPayload.Issue -> true
        is DispatchPayload.Custom -> customTitle.isNotBlank()
    }

    fun executeDispatch(explicitSecret: String? = null) {
        val machine = selectedMachine ?: return
        val server = machine.server
        val sec = explicitSecret ?: secrets[server.origin]
        val prompt = when (payload) {
            is DispatchPayload.Issue -> buildDispatchPrompt(payload.issue, extraNote)
            is DispatchPayload.Custom -> buildTaskPrompt(customTitle, customBody, selectedTemplate)
        }
        val taskTitle = when (payload) {
            is DispatchPayload.Issue -> "${payload.issue.identifier}: ${payload.issue.title}"
            is DispatchPayload.Custom -> customTitle.trim()
        }
        val knownPanes = machine.agents?.agents.orEmpty().map { it.paneId }.toSet()
        busy = true
        scope.launch {
            try {
                val api = ApiPool.get(server)
                val targetPane = selectedPaneId
                if (targetPane == null) {
                    api.command(Desk.Tab, sec)
                    delay(NEW_AGENT_SETTLE_MS)
                    typing(selectedRuntime.command, enter = true).forEach { api.type(it, sec) }
                    delay(NEW_AGENT_SETTLE_MS)
                    typing(prompt, enter = true).forEach { api.type(it, sec) }
                } else {
                    typing(prompt, enter = true).forEach { api.typeInto(targetPane, it, sec) }
                }
                val now = System.currentTimeMillis()
                onRecord(
                    DispatchRecord(
                        id = now,
                        origin = server.origin,
                        computer = server.label,
                        title = taskTitle,
                        runtime = if (targetPane == null) selectedRuntime.label else null,
                        paneId = targetPane,
                        knownPanes = knownPanes,
                        atMillis = now,
                    ),
                )
                var movedState: LinearWorkflowState? = null
                var movedIssueId: String? = null
                if (payload is DispatchPayload.Issue && moveState && linearApi != null && payload.inProgressState != null) {
                    runCatching {
                        if (linearApi.updateIssueState(payload.issue.id, payload.inProgressState.id)) {
                            movedState = payload.inProgressState
                            movedIssueId = payload.issue.id
                        }
                    }
                }
                onDispatched(server, targetPane, movedIssueId, movedState)
                onDismiss()
            } catch (c: CancellationException) {
                throw c
            } catch (e: ApiError) {
                if (e.code == "terminal_secret") {
                    secrets.remove(server.origin)
                    needsSecret = true
                } else {
                    onError(e.message ?: "Failed")
                }
            } catch (e: Exception) {
                onError(e.message ?: "Failed")
            } finally {
                busy = false
            }
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = Popup.sheetColor,
        shape = Popup.sheetShape,
    ) {
        LazyColumn(
            Modifier.navigationBarsPadding(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item(key = "title") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(stringResource(R.string.dispatch_title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                        if (payload is DispatchPayload.Issue) {
                            Text(
                                "${payload.issue.identifier} · ${payload.issue.title}",
                                style = MaterialTheme.typography.bodySmall,
                                color = Palette.accent,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Rounded.Close, stringResource(R.string.close), tint = Palette.muted)
                    }
                }
            }

            if (payload is DispatchPayload.Custom) {
                item(key = "templates") {
                    SectionHeader(stringResource(R.string.dispatch_template_hdr))
                    Spacer(Modifier.height(6.dp))
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        TaskTemplate.entries.forEach { tmpl ->
                            val labelRes = when (tmpl) {
                                TaskTemplate.FixBug -> R.string.template_fix_bug
                                TaskTemplate.Review -> R.string.template_review
                                TaskTemplate.Tests -> R.string.template_tests
                                TaskTemplate.Refactor -> R.string.template_refactor
                                TaskTemplate.Investigate -> R.string.template_investigate
                            }
                            GlassChip(
                                stringResource(labelRes),
                                onClick = { selectedTemplate = if (selectedTemplate == tmpl) null else tmpl },
                                selected = selectedTemplate == tmpl,
                            )
                        }
                    }
                }
                item(key = "custom_fields") {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = customTitle,
                            onValueChange = { customTitle = it },
                            modifier = Modifier.fillMaxWidth(),
                            label = { Text(stringResource(R.string.dispatch_custom_title)) },
                            singleLine = true,
                        )
                        OutlinedTextField(
                            value = customBody,
                            onValueChange = { customBody = it },
                            modifier = Modifier.fillMaxWidth(),
                            label = { Text(stringResource(R.string.dispatch_custom_body)) },
                            minLines = 3,
                        )
                    }
                }
            } else if (payload is DispatchPayload.Issue) {
                item(key = "extra") {
                    OutlinedTextField(
                        value = extraNote,
                        onValueChange = { extraNote = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text(stringResource(R.string.dispatch_extra_note)) },
                        minLines = 2,
                    )
                }
                if (payload.inProgressState != null && payload.issue.state.type != "started") {
                    item(key = "move_state") {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .clickable { moveState = !moveState }
                                .padding(vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(checked = moveState, onCheckedChange = { moveState = it })
                            Spacer(Modifier.width(6.dp))
                            Text(
                                stringResource(R.string.dispatch_move_state, payload.inProgressState.name),
                                style = MaterialTheme.typography.bodySmall,
                            )
                        }
                    }
                }
            }

            item(key = "node_hdr") { SectionHeader(stringResource(R.string.dispatch_pick_computer)) }
            if (onlineMachines.isEmpty()) {
                item(key = "no_online") {
                    Banner(stringResource(R.string.dispatch_no_online))
                }
            } else {
                items(onlineMachines, key = { "node:${it.server.origin}" }) { m ->
                    val chosen = selectedMachine?.server?.origin == m.server.origin
                    val shape = RoundedCornerShape(12.dp)
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(shape)
                            .background(if (chosen) Palette.accentSoft else Palette.surfaceContainerLow)
                            .border(if (chosen) HudBorder else Hairline, shape)
                            .clickable {
                                selectedOrigin = m.server.origin
                                selectedPaneId = null
                                needsSecret = false
                            }
                            .padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Rounded.Computer, null, Modifier.size(18.dp), tint = if (chosen) Palette.accent else Palette.muted)
                        Spacer(Modifier.width(10.dp))
                        Text(m.server.label, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (recommended?.server?.origin == m.server.origin && onlineMachines.size > 1) {
                            StatusPill(stringResource(R.string.dispatch_recommended), Palette.good)
                            Spacer(Modifier.width(6.dp))
                        }
                        val busyAgents = m.agents?.agents.orEmpty().count { it.status == "working" || it.status == "blocked" }
                        if (busyAgents > 0) {
                            Text(
                                "${busyAgents}a",
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.accent,
                            )
                            Spacer(Modifier.width(6.dp))
                        }
                        m.health?.cpu?.let {
                            Text(
                                "CPU ${it.toInt()}%",
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.muted,
                            )
                        }
                    }
                }
            }

            if (selectedMachine != null) {
                item(key = "agent_hdr") { SectionHeader(stringResource(R.string.dispatch_pick_target)) }
                item(key = "new_agent_opt") {
                    val chosen = selectedPaneId == null
                    val shape = RoundedCornerShape(12.dp)
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clip(shape)
                            .background(if (chosen) Palette.accentSoft else Palette.surfaceContainerLow)
                            .border(if (chosen) HudBorder else Hairline, shape)
                            .clickable { selectedPaneId = null }
                            .padding(12.dp),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.AddCircleOutline, null, Modifier.size(18.dp), tint = Palette.accent)
                            Spacer(Modifier.width(10.dp))
                            Column(Modifier.weight(1f)) {
                                Text(stringResource(R.string.dispatch_new_agent, selectedRuntime.label), fontWeight = FontWeight.SemiBold)
                                Text(stringResource(R.string.dispatch_new_agent_hint, selectedRuntime.command), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                            }
                        }
                        if (chosen) {
                            Spacer(Modifier.height(8.dp))
                            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                AgentRuntime.entries.forEach { rt ->
                                    GlassChip(
                                        rt.label,
                                        onClick = { selectedRuntime = rt },
                                        selected = selectedRuntime == rt,
                                    )
                                }
                            }
                        }
                    }
                }
                val existing = selectedMachine.agents?.agents.orEmpty()
                items(existing, key = { "ag:${it.paneId}" }) { agent ->
                    val chosen = selectedPaneId == agent.paneId
                    val shape = RoundedCornerShape(12.dp)
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(shape)
                            .background(if (chosen) Palette.accentSoft else Palette.surfaceContainerLow)
                            .border(if (chosen) HudBorder else Hairline, shape)
                            .clickable { selectedPaneId = agent.paneId }
                            .padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Dot(statusColor(agent.status))
                        Spacer(Modifier.width(10.dp))
                        Icon(Icons.Rounded.SmartToy, null, Modifier.size(16.dp), tint = Palette.muted)
                        Spacer(Modifier.width(8.dp))
                        Column(Modifier.weight(1f)) {
                            Text(agent.label, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            agent.title?.takeIf { it != agent.label }?.let {
                                Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            }

            if (needsSecret && selectedMachine != null) {
                item(key = "secret_box") {
                    OutlinedTextField(
                        value = secretInput,
                        onValueChange = { secretInput = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text(stringResource(R.string.secret)) },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                    )
                }
            }

            item(key = "submit") {
                Spacer(Modifier.height(4.dp))
                Button(
                    onClick = {
                        val trimmed = secretInput.trim()
                        if (needsSecret && trimmed.isNotEmpty() && selectedMachine != null) {
                            secrets[selectedMachine.server.origin] = trimmed
                            executeDispatch(trimmed)
                        } else {
                            executeDispatch()
                        }
                    },
                    enabled = canSend && (!needsSecret || secretInput.isNotBlank()),
                    shape = RoundedCornerShape(14.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                    modifier = Modifier.fillMaxWidth().height(48.dp),
                ) {
                    if (busy) {
                        CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = Palette.theme.onAccent)
                    } else {
                        Icon(Icons.AutoMirrored.Filled.Send, null, Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.dispatch_send), fontWeight = FontWeight.SemiBold)
                    }
                }
                Spacer(Modifier.height(14.dp))
            }
        }
    }
}
