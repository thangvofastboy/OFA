package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

enum class DevLoopSection(val titleRes: Int) {
    Reports(R.string.dev_section_reports),
    Activity(R.string.dev_section_activity),
    Checkpoints(R.string.dev_section_checkpoints),
    CostAndAwake(R.string.dev_section_cost),
    NotesAndLessons(R.string.dev_section_notes),
    PrStack(R.string.dev_section_pr_stack),
    SecurityAndGates(R.string.dev_section_security),
}

@Composable
fun DevLoopScreen(
    api: Api,
    secret: String?,
    initialSection: DevLoopSection,
    onSendPrompt: (String) -> Unit,
    say: (String?) -> Unit,
    close: () -> Unit,
    overview: Overview? = null,
    agents: Agents = Agents(emptyList(), emptyList()),
    dispatchRecords: List<DispatchRecord> = emptyList(),
    serverOrigin: String = "",
) {
    val messages = Messages.current()
    val scope = rememberCoroutineScope()
    var section by remember(initialSection) { mutableStateOf(initialSection) }
    var loading by remember { mutableStateOf(true) }
    var reloads by remember { mutableIntStateOf(0) }

    var activity by remember { mutableStateOf<ClaudeActivity?>(null) }
    var checkpoints by remember { mutableStateOf<CheckpointList?>(null) }
    var diffPreview by remember { mutableStateOf<CheckpointDiff?>(null) }
    var confirmStep by remember { mutableStateOf<ConfirmStep>(ConfirmStep.Idle) }
    var confirmBusy by remember { mutableStateOf(false) }
    val restoredToast = stringResource(R.string.checkpoint_restored)
    var caffeine by remember { mutableStateOf(CaffeineMode.Off) }
    var cost by remember { mutableStateOf<CostSummary?>(null) }
    var notes by remember { mutableStateOf<List<NotebookItem>>(emptyList()) }
    var lessons by remember { mutableStateOf<LessonsList?>(null) }
    var prStack by remember { mutableStateOf<List<PrStackItem>>(emptyList()) }
    var security by remember { mutableStateOf<SecurityOverview?>(null) }
    var gates by remember { mutableStateOf<List<GateRunItem>>(emptyList()) }

    fun runAction(block: suspend () -> Unit) {
        scope.launch {
            try {
                block()
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                say(messages.describe(e))
            }
        }
    }

    LaunchedEffect(api, section, reloads, secret) {
        loading = true
        try {
            when (section) {
                DevLoopSection.Reports -> {
                    cost = runCatching { api.cost(refresh = reloads > 0) }.getOrNull()
                    gates = runCatching { api.qualityGates() }.getOrDefault(emptyList())
                    prStack = runCatching { api.prStack() }.getOrDefault(emptyList())
                }
                DevLoopSection.Activity -> activity = api.claudeActivity(secret = secret)
                DevLoopSection.Checkpoints -> checkpoints = api.checkpoints(secret)
                DevLoopSection.CostAndAwake -> {
                    caffeine = api.caffeine()
                    cost = api.cost(refresh = reloads > 0)
                }
                DevLoopSection.NotesAndLessons -> {
                    notes = api.notebook(secret)
                    lessons = api.lessons(secret)
                }
                DevLoopSection.PrStack -> prStack = api.prStack()
                DevLoopSection.SecurityAndGates -> {
                    security = api.securityAlerts()
                    gates = api.qualityGates()
                }
            }
        } catch (c: CancellationException) {
            throw c
        } catch (e: Exception) {
            say(messages.describe(e))
        } finally {
            loading = false
        }
    }

    BackHandler(onBack = close)
    Column(Modifier.fillMaxSize()) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp + LocalReadableGutter.current, vertical = 10.dp),
        ) {
            FeatureIcon(Icons.Rounded.Build, FeatureHue.DevLoop, null, size = 30.dp)
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.dev_tools_title), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
            GlassIconButton(Icons.Rounded.Refresh, stringResource(R.string.refresh), { reloads += 1 }, size = 36.dp)
            Spacer(Modifier.size(8.dp))
            GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
        }
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp + LocalReadableGutter.current, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            DevLoopSection.values().forEach { entry ->
                GlassChip(stringResource(entry.titleRes), { section = entry }, selected = section == entry)
            }
        }
        if (loading) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 4.dp))

        LazyColumn(
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = readablePadding(horizontal = 12.dp, top = 8.dp, bottom = 16.dp + bottomClearance()),
        ) {
            item(key = section.name) {
                when (section) {
                    DevLoopSection.Reports -> ReportsPanel(
                        overview = overview,
                        agents = agents,
                        cost = cost,
                        dispatchRecords = dispatchRecords,
                        serverOrigin = serverOrigin,
                        gates = gates,
                        prStack = prStack,
                    )
                    DevLoopSection.Activity -> ActivityPanel(activity)
                    DevLoopSection.Checkpoints -> CheckpointsPanel(
                        data = checkpoints,
                        onCreate = { lbl ->
                            runAction {
                                api.createCheckpoint(lbl, secret)
                                reloads += 1
                            }
                        },
                        onViewDiff = { id ->
                            runAction { diffPreview = api.checkpointDiff(id, secret) }
                        },
                        onRestore = { id ->
                            checkpointRestoreArgs(id)?.let { words ->
                                runAction {
                                    val (next, note) = nextConfirmStep(words, runControl(api, words, secret))
                                    confirmStep = next
                                    note?.let(say)
                                }
                            }
                        },
                    )
                    DevLoopSection.CostAndAwake -> CostAndAwakePanel(
                        caffeine = caffeine,
                        cost = cost,
                        onSetCaffeine = { mode -> runAction { caffeine = api.setCaffeine(mode, secret) } },
                        onRefreshCost = { reloads += 1 },
                    )
                    DevLoopSection.NotesAndLessons -> NotesAndLessonsPanel(
                        notes = notes,
                        lessons = lessons,
                        onCreateNote = { k, t, b ->
                            runAction {
                                api.createNotebookNote(k, t, b, secret)
                                reloads += 1
                            }
                        },
                        onToggleNote = { id, field ->
                            runAction {
                                api.toggleNotebookNote(id, field, secret)
                                reloads += 1
                            }
                        },
                        onDeleteNote = { id ->
                            runAction {
                                api.deleteNotebookNote(id, secret)
                                reloads += 1
                            }
                        },
                        onSendPrompt = { prompt ->
                            onSendPrompt(prompt)
                            close()
                        },
                        onAddLesson = { txt, kind ->
                            runAction { lessons = api.addLesson(txt, kind, secret) }
                        },
                        onPinLesson = { num, pin ->
                            runAction { lessons = api.pinLesson(num, pin, secret) }
                        },
                        onEditLesson = { num, txt ->
                            runAction { lessons = api.editLesson(num, txt, secret) }
                        },
                        onForgetLesson = { num ->
                            runAction { lessons = api.forgetLesson(num, secret) }
                        },
                    )
                    DevLoopSection.PrStack -> PrStackPanel(prStack)
                    DevLoopSection.SecurityAndGates -> SecurityAndGatesPanel(security, gates)
                }
            }
        }
    }

    diffPreview?.let { DiffPreviewDialog(it) { diffPreview = null } }
    RemoteConfirmDialog(
        step = confirmStep,
        busy = confirmBusy,
        onConfirm = { ask ->
            confirmBusy = true
            runAction {
                try {
                    val reply = runControl(api, ask.words, secret, ask.confirm.ticket)
                    if (reply is Relayed.Started) {
                        confirmStep = ConfirmStep.Idle
                        say(restoredToast)
                        reloads += 1
                    } else {
                        val (next, note) = nextConfirmStep(ask.words, reply)
                        confirmStep = next
                        note?.let(say)
                    }
                } finally {
                    confirmBusy = false
                }
            }
        },
        onReask = { reask ->
            confirmBusy = true
            runAction {
                try {
                    val (next, note) = nextConfirmStep(reask.words, runControl(api, reask.words, secret))
                    confirmStep = next
                    note?.let(say)
                } finally {
                    confirmBusy = false
                }
            }
        },
        onDismiss = { confirmStep = ConfirmStep.Idle },
    )
}
