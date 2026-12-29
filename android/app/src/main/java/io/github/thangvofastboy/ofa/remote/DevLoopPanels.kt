package io.github.thangvofastboy.ofa.remote

import android.content.Intent
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Coffee
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.OpenInBrowser
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.StarBorder
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import java.util.Calendar
import java.util.Locale

@Composable
internal fun ReportsPanel(
    overview: Overview?,
    agents: Agents,
    cost: CostSummary?,
    dispatchRecords: List<DispatchRecord>,
    serverOrigin: String,
    gates: List<GateRunItem>,
    prStack: List<PrStackItem>,
) {
    val otherLabel = stringResource(R.string.reports_runtime_other)
    val mix = remember(agents.agents) { agentMix(agents.agents.map { it.status }) }
    val runtimes = remember(agents.agents, otherLabel) { runtimeBreakdown(agents.agents, otherLabel) }
    val workspaces = remember(agents.workspaces, agents.tabs, agents.agents) {
        workspaceBreakdown(agents.workspaces, agents.tabs, agents.agents)
    }
    val agentsByOrigin = remember(serverOrigin, agents.agents) {
        if (serverOrigin.isEmpty()) emptyMap() else mapOf(serverOrigin to agents.agents)
    }
    val dispatchSummary = remember(dispatchRecords, agentsByOrigin) {
        summarizeDispatches(dispatchRecords, agentsByOrigin)
    }
    val gateSummary = remember(gates) { summarizeGates(gates) }
    val prSummary = remember(prStack) { summarizePrChecks(prStack) }
    val dayOfMonth = remember { Calendar.getInstance().get(Calendar.DAY_OF_MONTH) }
    val pace = remember(cost, dayOfMonth) { cost?.let { costPace(it, dayOfMonth) } }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (cost != null && pace != null) {
            val dailyAvgText = String.format(Locale.US, "$%.2f", pace.dailyAvgMicro / 1_000_000.0)
            SectionCard(stringResource(R.string.reports_cost_pace)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    StatTile(stringResource(R.string.dev_cost_today), cost.todayUsd, cost.todayTokens, Modifier.weight(1f))
                    StatTile(stringResource(R.string.dev_cost_month), cost.monthUsd, cost.monthTokens, Modifier.weight(1f))
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    StatTile(stringResource(R.string.reports_daily_avg), dailyAvgText, "${pace.paceRatioPct}%", Modifier.weight(1f))
                    StatTile(stringResource(R.string.reports_today_share), "${pace.todaySharePct}%", "${dayOfMonth}d", Modifier.weight(1f))
                }
            }
        }
        if (mix.total > 0) {
            SectionCard(stringResource(R.string.studio_card_progress)) {
                val activePct = percentOf(mix.working + mix.done, mix.total)
                ProgressDonutChart(
                    segments = listOf(
                        ChartSegment(stringResource(R.string.working), mix.working, Palette.good),
                        ChartSegment(stringResource(R.string.blocked), mix.blocked, Palette.bad),
                        ChartSegment(stringResource(R.string.linear_state_done), mix.done, Palette.accent),
                        ChartSegment(stringResource(R.string.group_idle), mix.idle, Palette.line),
                    ),
                    centerValue = "$activePct%",
                    centerLabel = "${mix.total} ${stringResource(R.string.tab_agents).lowercase()}",
                )
            }
        }
        if (runtimes.isNotEmpty()) {
            SectionCard(stringResource(R.string.reports_runtime_breakdown)) {
                RuntimeBreakdownChart(runtimes)
            }
        }
        if (workspaces.isNotEmpty()) {
            SectionCard(stringResource(R.string.reports_workspace_activity)) {
                WorkspaceActivityChart(workspaces)
            }
        }
        if (overview?.usage?.providers?.any { it.windows.isNotEmpty() } == true) {
            SectionCard(stringResource(R.string.reports_usage_quota)) {
                UsageQuotaChart(overview.usage)
            }
        }
        if (dispatchSummary.total > 0) {
            SectionCard(stringResource(R.string.reports_dispatch_summary)) {
                SegmentedRatioBar(
                    listOf(
                        ChartSegment(stringResource(R.string.working), dispatchSummary.running, Palette.good),
                        ChartSegment(stringResource(R.string.blocked), dispatchSummary.blocked, Palette.bad),
                        ChartSegment(stringResource(R.string.linear_state_done), dispatchSummary.done, Palette.accent),
                        ChartSegment(stringResource(R.string.reports_pending), dispatchSummary.sent + dispatchSummary.idle, Palette.line),
                    ),
                )
            }
        }
        if (gateSummary.total > 0) {
            SectionCard(stringResource(R.string.reports_gates_summary)) {
                SegmentedRatioBar(
                    listOf(
                        ChartSegment(stringResource(R.string.reports_passed), gateSummary.passed, Palette.good),
                        ChartSegment(stringResource(R.string.reports_failed), gateSummary.failed, Palette.bad),
                        ChartSegment(stringResource(R.string.reports_pending), gateSummary.pending, Palette.warn),
                    ),
                )
            }
        }
        if (prSummary.prs > 0 && (prSummary.passed + prSummary.failed + prSummary.pending) > 0L) {
            SectionCard(stringResource(R.string.reports_pr_checks)) {
                SegmentedRatioBar(
                    listOf(
                        ChartSegment(stringResource(R.string.reports_passed), prSummary.passed.toInt(), Palette.good),
                        ChartSegment(stringResource(R.string.reports_failed), prSummary.failed.toInt(), Palette.bad),
                        ChartSegment(stringResource(R.string.reports_pending), prSummary.pending.toInt(), Palette.warn),
                    ),
                )
            }
        }
        if (cost == null && mix.total == 0 && workspaces.isEmpty() && dispatchSummary.total == 0 && gateSummary.total == 0 && prSummary.prs == 0) {
            EmptyHint(stringResource(R.string.reports_empty))
        }
    }
}

@Composable
internal fun ActivityPanel(activity: ClaudeActivity?) {
    if (activity == null) {
        EmptyHint(stringResource(R.string.dev_loading))
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (activity.paneId.isNotEmpty()) {
            Text(
                stringResource(R.string.dev_pane_label, activity.paneId),
                style = MaterialTheme.typography.labelSmall,
                fontFamily = FontFamily.Monospace,
                color = Palette.muted,
            )
        }
        SectionCard(stringResource(R.string.dev_plan_steps)) {
            if (activity.plan.isEmpty()) {
                MutedLine(stringResource(R.string.dev_nothing_yet))
            } else {
                activity.plan.forEach { step ->
                    val (tint, glyph) = when (step.status) {
                        "completed" -> Palette.good to "✓"
                        "in_progress" -> Palette.accent to "●"
                        else -> Palette.muted to "○"
                    }
                    Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(glyph, color = tint, fontWeight = FontWeight.Bold)
                        Text(step.text, style = MaterialTheme.typography.bodySmall, color = Palette.text, modifier = Modifier.weight(1f))
                    }
                }
            }
        }
        SectionCard(stringResource(R.string.dev_subagents)) {
            if (activity.subAgents.isEmpty() && activity.shells.isEmpty()) {
                MutedLine(stringResource(R.string.dev_nothing_yet))
            } else {
                activity.subAgents.forEach { JobRow("AGENT", it) }
                activity.shells.forEach { JobRow("SHELL", it) }
            }
        }
        SectionCard(stringResource(R.string.dev_changed_files)) {
            if (activity.files.isEmpty()) {
                MutedLine(stringResource(R.string.dev_nothing_yet))
            } else {
                activity.files.forEach { file ->
                    Text(file, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace, color = Palette.text)
                }
            }
        }
    }
}

@Composable
private fun JobRow(tag: String, job: ActivityJob) {
    val tint = when (job.state) {
        "running" -> Palette.accent
        "done" -> Palette.good
        "failed" -> Palette.bad
        else -> Palette.muted
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        StatusPill(tag, tint)
        Text(job.label, style = MaterialTheme.typography.bodySmall, color = Palette.text, modifier = Modifier.weight(1f), maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(job.state, style = MaterialTheme.typography.labelSmall, color = tint, fontFamily = FontFamily.Monospace)
    }
}

@Composable
internal fun CheckpointsPanel(
    data: CheckpointList?,
    onCreate: (String) -> Unit,
    onViewDiff: (String) -> Unit,
    onRestore: (String) -> Unit = {},
) {
    var askCreate by remember { mutableStateOf(false) }
    var label by remember { mutableStateOf("") }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.dev_checkpoints), style = MaterialTheme.typography.titleSmall, color = Palette.text)
                data?.branch?.takeIf { it.isNotEmpty() }?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace, color = Palette.muted)
                }
            }
            Button(onClick = { askCreate = true }) {
                Icon(Icons.Rounded.Add, null, Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.dev_new_checkpoint))
            }
        }
        val list = data?.checkpoints.orEmpty()
        if (list.isEmpty()) {
            EmptyHint(stringResource(R.string.dev_no_checkpoints))
        } else {
            list.forEach { cp ->
                SectionCard(null, onClick = { onViewDiff(cp.id) }) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(cp.label.ifBlank { cp.id }, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = Palette.text)
                            Text(cp.id.take(12), style = MaterialTheme.typography.labelSmall, fontFamily = FontFamily.Monospace, color = Palette.muted)
                        }
                        if (cp.files > 0L) {
                            Text("+${cp.additions} −${cp.deletions}", style = MaterialTheme.typography.labelSmall, fontFamily = FontFamily.Monospace, color = Palette.accent)
                        }
                        Spacer(Modifier.width(8.dp))
                        TextButton(onClick = { onRestore(cp.id) }) {
                            Text(stringResource(R.string.checkpoint_restore))
                        }
                    }
                }
            }
        }
    }

    if (askCreate) {
        AlertDialog(
            onDismissRequest = { askCreate = false },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.dev_new_checkpoint)) },
            text = {
                OutlinedTextField(
                    value = label,
                    onValueChange = { label = it.take(120) },
                    label = { Text(stringResource(R.string.dev_checkpoint_label)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            dismissButton = { TextButton(onClick = { askCreate = false }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(onClick = {
                    val clean = label.trim().ifEmpty { "Phone checkpoint" }
                    askCreate = false
                    label = ""
                    onCreate(clean)
                }) { Text(stringResource(R.string.dev_create)) }
            },
        )
    }
}

@Composable
internal fun CostAndAwakePanel(
    caffeine: CaffeineMode,
    cost: CostSummary?,
    onSetCaffeine: (CaffeineMode) -> Unit,
    onRefreshCost: () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SectionCard(stringResource(R.string.dev_caffeine)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Icon(Icons.Rounded.Coffee, null, Modifier.size(18.dp), tint = if (caffeine == CaffeineMode.Off) Palette.muted else Palette.good)
                Text(
                    when (caffeine) {
                        CaffeineMode.Off -> stringResource(R.string.dev_caffeine_off)
                        CaffeineMode.Pending -> stringResource(R.string.dev_loading)
                        CaffeineMode.Indefinite -> stringResource(R.string.dev_caffeine_on)
                        CaffeineMode.UntilAgentsFinish -> stringResource(R.string.dev_caffeine_agents)
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = Palette.text,
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                GlassChip(stringResource(R.string.dev_caffeine_chip_off), { onSetCaffeine(CaffeineMode.Off) }, selected = caffeine == CaffeineMode.Off)
                GlassChip(stringResource(R.string.dev_caffeine_chip_on), { onSetCaffeine(CaffeineMode.Indefinite) }, selected = caffeine == CaffeineMode.Indefinite)
                GlassChip(stringResource(R.string.dev_caffeine_chip_agents), { onSetCaffeine(CaffeineMode.UntilAgentsFinish) }, selected = caffeine == CaffeineMode.UntilAgentsFinish)
            }
        }
        SectionCard(null) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.dev_cost_title), style = MaterialTheme.typography.titleSmall, color = Palette.text, modifier = Modifier.weight(1f))
                IconButton(onClick = onRefreshCost, modifier = Modifier.size(32.dp)) {
                    Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh), Modifier.size(18.dp), tint = FeatureHue.DevLoop.color)
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                StatTile(stringResource(R.string.dev_cost_today), cost?.todayUsd ?: "$0.00", cost?.todayTokens ?: "0", Modifier.weight(1f))
                StatTile(stringResource(R.string.dev_cost_month), cost?.monthUsd ?: "$0.00", cost?.monthTokens ?: "0", Modifier.weight(1f))
            }
            MutedLine(stringResource(R.string.dev_cost_hint))
        }
    }
}

@Composable
private fun StatTile(label: String, main: String, sub: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(12.dp))
            .background(Palette.canvas)
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        Text(main, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = Palette.accent, fontFamily = FontFamily.Monospace)
        Text("$sub tok", style = MaterialTheme.typography.labelSmall, color = Palette.muted, fontFamily = FontFamily.Monospace)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun NotesAndLessonsPanel(
    notes: List<NotebookItem>,
    lessons: LessonsList?,
    onCreateNote: (String, String, String) -> Unit,
    onToggleNote: (String, String) -> Unit,
    onDeleteNote: (String) -> Unit,
    onSendPrompt: (String) -> Unit,
    onAddLesson: (String, String) -> Unit,
    onPinLesson: (Int, Boolean) -> Unit,
    onEditLesson: (Int, String) -> Unit = { _, _ -> },
    onForgetLesson: (Int) -> Unit = {},
) {
    var showLessons by remember { mutableStateOf(false) }
    var askNote by remember { mutableStateOf(false) }
    var noteKind by remember { mutableStateOf("note") }
    var noteTitle by remember { mutableStateOf("") }
    var noteBody by remember { mutableStateOf("") }
    var askLesson by remember { mutableStateOf(false) }
    var lessonKind by remember { mutableStateOf("fact") }
    var lessonText by remember { mutableStateOf("") }
    var editingLesson by remember { mutableStateOf<LessonItem?>(null) }
    var editLessonText by remember { mutableStateOf("") }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        // Wraps the Create button to its own line when the two chips' labels leave it no room.
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            GlassChip(stringResource(R.string.dev_notebook), { showLessons = false }, selected = !showLessons)
            GlassChip(stringResource(R.string.dev_lessons), { showLessons = true }, selected = showLessons)
            Spacer(Modifier.weight(1f))
            Button(onClick = { if (showLessons) askLesson = true else askNote = true }) {
                Icon(Icons.Rounded.Add, null, Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.dev_create))
            }
        }
        if (!showLessons) {
            if (notes.isEmpty()) EmptyHint(stringResource(R.string.dev_nothing_yet))
            notes.forEach { n ->
                SectionCard(null) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (n.kind == "task") {
                            Checkbox(checked = n.done, onCheckedChange = { onToggleNote(n.id, "done") }, modifier = Modifier.size(22.dp))
                        }
                        StatusPill(n.kind.uppercase(), if (n.kind == "prompt") Palette.accent else Palette.muted)
                        Text(n.title.ifBlank { n.id }, style = MaterialTheme.typography.titleSmall, color = Palette.text, modifier = Modifier.weight(1f))
                        if (n.kind == "prompt" || n.body.isNotBlank()) {
                            IconButton(onClick = { onSendPrompt(n.body.ifBlank { n.title }) }, modifier = Modifier.size(30.dp)) {
                                Icon(Icons.Rounded.Send, stringResource(R.string.send), Modifier.size(16.dp), tint = Palette.accent)
                            }
                        }
                        IconButton(onClick = { onDeleteNote(n.id) }, modifier = Modifier.size(30.dp)) {
                            Icon(Icons.Rounded.DeleteOutline, stringResource(R.string.remove), Modifier.size(16.dp), tint = Palette.muted)
                        }
                    }
                    if (n.body.isNotBlank()) {
                        Text(n.body, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 4, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        } else {
            val items = lessons?.lessons.orEmpty()
            if (items.isEmpty()) EmptyHint(stringResource(R.string.dev_no_lessons))
            items.forEach { lesson ->
                SectionCard(null) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        StatusPill("${lesson.confidence}%", Palette.accent)
                        StatusPill(lesson.kind, Palette.muted)
                        Spacer(Modifier.weight(1f))
                        IconButton(onClick = { onPinLesson(lesson.number, !lesson.pinned) }, modifier = Modifier.size(28.dp)) {
                            Icon(if (lesson.pinned) Icons.Rounded.Star else Icons.Rounded.StarBorder, stringResource(if (lesson.pinned) R.string.dev_unpin_lesson else R.string.dev_pin_lesson), Modifier.size(18.dp), tint = if (lesson.pinned) Palette.warn else Palette.muted)
                        }
                        IconButton(onClick = {
                            editingLesson = lesson
                            editLessonText = lesson.text
                        }, modifier = Modifier.size(28.dp)) {
                            Icon(Icons.Rounded.Edit, stringResource(R.string.lesson_edit), Modifier.size(16.dp), tint = Palette.muted)
                        }
                        IconButton(onClick = { onForgetLesson(lesson.number) }, modifier = Modifier.size(28.dp)) {
                            Icon(Icons.Rounded.DeleteOutline, stringResource(R.string.remove), Modifier.size(16.dp), tint = Palette.muted)
                        }
                    }
                    Text(lesson.text, style = MaterialTheme.typography.bodyMedium, color = Palette.text)
                }
            }
        }
    }

    if (askNote) {
        AlertDialog(
            onDismissRequest = { askNote = false },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.dev_new_note)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf("note", "prompt", "task").forEach { k ->
                            GlassChip(k.uppercase(), { noteKind = k }, selected = noteKind == k)
                        }
                    }
                    OutlinedTextField(noteTitle, { noteTitle = it.take(120) }, label = { Text(stringResource(R.string.dev_note_title)) }, singleLine = true, modifier = Modifier.fillMaxWidth())
                    OutlinedTextField(noteBody, { noteBody = it.take(4000) }, label = { Text(stringResource(R.string.dev_note_body)) }, maxLines = 4, modifier = Modifier.fillMaxWidth())
                }
            },
            dismissButton = { TextButton(onClick = { askNote = false }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(onClick = {
                    val t = noteTitle.trim()
                    val b = noteBody.trim()
                    if (t.isNotEmpty() || b.isNotEmpty()) onCreateNote(noteKind, t, b)
                    askNote = false
                    noteTitle = ""
                    noteBody = ""
                }) { Text(stringResource(R.string.dev_create)) }
            },
        )
    }

    if (askLesson) {
        AlertDialog(
            onDismissRequest = { askLesson = false },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.dev_new_lesson)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf("fact", "gotcha", "command", "decision", "preference").forEach { k ->
                            GlassChip(k.uppercase(), { lessonKind = k }, selected = lessonKind == k)
                        }
                    }
                    OutlinedTextField(lessonText, { lessonText = it.take(240) }, label = { Text(stringResource(R.string.dev_lesson_hint)) }, maxLines = 3, modifier = Modifier.fillMaxWidth())
                }
            },
            dismissButton = { TextButton(onClick = { askLesson = false }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(onClick = {
                    val t = lessonText.trim()
                    if (t.isNotEmpty()) onAddLesson(t, lessonKind)
                    askLesson = false
                    lessonText = ""
                }) { Text(stringResource(R.string.dev_create)) }
            },
        )
    }

    editingLesson?.let { target ->
        AlertDialog(
            onDismissRequest = { editingLesson = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.lesson_edit_title)) },
            text = {
                OutlinedTextField(
                    editLessonText,
                    { editLessonText = it.take(240) },
                    label = { Text(stringResource(R.string.dev_lesson_hint)) },
                    maxLines = 3,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            dismissButton = { TextButton(onClick = { editingLesson = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(
                    onClick = {
                        val cleaned = editLessonText.trim()
                        if (cleaned.isNotEmpty()) onEditLesson(target.number, cleaned)
                        editingLesson = null
                    },
                    enabled = editLessonText.isNotBlank(),
                ) { Text(stringResource(R.string.save)) }
            },
        )
    }
}

@Composable
internal fun PrStackPanel(items: List<PrStackItem>) {
    val context = LocalContext.current
    if (items.isEmpty()) {
        EmptyHint(stringResource(R.string.dev_no_prs))
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        items.forEach { pr ->
            SectionCard(null) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    StatusPill("#${pr.number}", Palette.accent)
                    StatusPill(pr.state.uppercase(), if (pr.state == "merged") Palette.good else Palette.warn)
                    Spacer(Modifier.weight(1f))
                    if (pr.url.startsWith("https://")) {
                        IconButton(onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, pr.url.toUri())) } }, modifier = Modifier.size(28.dp)) {
                            Icon(Icons.Rounded.OpenInBrowser, stringResource(R.string.open_outside), Modifier.size(16.dp), tint = FeatureHue.DevLoop.color)
                        }
                    }
                }
                Text(pr.title, style = MaterialTheme.typography.titleSmall, color = Palette.text)
                Text(
                    "${pr.branch} → ${pr.baseBranch}" + (pr.parentNumber?.let { " (stacked on #$it)" } ?: ""),
                    style = MaterialTheme.typography.bodySmall,
                    fontFamily = FontFamily.Monospace,
                    color = Palette.muted,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (pr.checksPassed > 0) StatusPill("✓ ${pr.checksPassed}", Palette.good)
                    if (pr.checksFailed > 0) StatusPill("✕ ${pr.checksFailed}", Palette.bad)
                    if (pr.checksPending > 0) StatusPill("⋯ ${pr.checksPending}", Palette.warn)
                }
            }
        }
    }
}

@Composable
internal fun SecurityAndGatesPanel(security: SecurityOverview?, gates: List<GateRunItem>) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SectionCard(stringResource(R.string.dev_quality_gates)) {
            if (gates.isEmpty()) {
                MutedLine(stringResource(R.string.dev_no_gates))
            } else {
                gates.forEach { g ->
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(g.branch ?: g.runId.take(8), style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace, color = Palette.text, modifier = Modifier.weight(1f))
                        StatusPill("E2E: ${g.e2eLabel}", gateColor(g.e2e))
                        StatusPill("Rev: ${g.codeReviewLabel}", gateColor(g.codeReview))
                    }
                }
            }
        }
        SectionCard(stringResource(R.string.dev_security_alerts)) {
            val repos = security?.repositories.orEmpty()
            if (repos.isEmpty()) {
                MutedLine(stringResource(R.string.dev_no_security))
            } else {
                repos.forEach { repo ->
                    Text("${repo.name} (${repo.total})", style = MaterialTheme.typography.titleSmall, color = Palette.text)
                    repo.error?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.bad) }
                    repo.alerts.forEach { alert ->
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            val tint = when (alert.severity) {
                                "critical", "high" -> Palette.bad
                                "moderate" -> Palette.warn
                                else -> Palette.muted
                            }
                            StatusPill(alert.severity.uppercase(), tint)
                            Text("${alert.packageName}: ${alert.summary}", style = MaterialTheme.typography.bodySmall, color = Palette.text, modifier = Modifier.weight(1f), maxLines = 2, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
    }
}

private fun gateColor(key: String): Color = when (key) {
    "passed" -> Palette.good
    "failed", "error" -> Palette.bad
    "running", "fixing", "waiting" -> Palette.warn
    else -> Palette.muted
}

@Composable
private fun SectionCard(title: String?, onClick: (() -> Unit)? = null, content: @Composable () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(shape, tint = Palette.surfaceContainer, elevation = 3.dp)
            // Titled sections wear the dev loop's colour; list rows (no title) stay plain so a long list isn't loud.
            .then(if (title != null) Modifier.border(1.dp, FeatureHue.DevLoop.edge(Palette.theme), shape) else Modifier)
            .let { if (onClick != null) it.clickable(onClick = onClick) else it }
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (title != null) {
            Text(title.uppercase(), style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold, color = Palette.muted)
        }
        content()
    }
}

@Composable
private fun EmptyHint(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = Palette.muted, modifier = Modifier.padding(12.dp))
}

@Composable
private fun MutedLine(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
}

@Composable
internal fun DiffPreviewDialog(diff: CheckpointDiff, dismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.dev_checkpoint_diff, diff.from.take(12))) },
        text = {
            Column(Modifier.heightIn(max = 360.dp).verticalScroll(rememberScrollState())) {
                Text(
                    diff.diff.ifBlank { stringResource(R.string.changes_none) },
                    style = MaterialTheme.typography.bodySmall,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 11.sp,
                )
            }
        },
        confirmButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.close)) } },
    )
}
