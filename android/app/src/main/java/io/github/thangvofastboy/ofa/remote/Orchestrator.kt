package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

enum class OrchestratorSection(val titleRes: Int) {
    Overview(R.string.orch_section_overview),
    Routines(R.string.orch_section_routines),
    Runs(R.string.orch_section_runs),
    Team(R.string.orch_section_team),
}

private fun formatUsd(amount: Double): String = String.format(Locale.US, "$%.2f", amount)

private fun budgetColor(state: String): Color = when (state) {
    "within" -> Palette.good
    "over_soft" -> Palette.warn
    "over_hard" -> Palette.bad
    else -> Palette.muted
}

private fun orchGateColor(state: String): Color = when (state) {
    "passed" -> Palette.good
    "failed", "error" -> Palette.bad
    "running", "fixing", "waiting" -> Palette.warn
    else -> Palette.muted
}

@Composable
fun OrchestratorScreen(
    api: Api,
    secret: String?,
    agents: Agents,
    say: (String?) -> Unit,
    close: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var section by remember { mutableStateOf(OrchestratorSection.Overview) }
    var loading by remember { mutableStateOf(true) }
    var reloads by remember { mutableIntStateOf(0) }

    val repos = remember(agents.tabs) { openRepoPaths(agents.tabs) }
    var selectedRepo by remember(repos) { mutableStateOf(repos.firstOrNull()) }
    var companies by remember { mutableStateOf<CompanyListData?>(null) }
    var budget by remember { mutableStateOf<BudgetData?>(null) }
    var digest by remember { mutableStateOf<DigestData?>(null) }
    var items by remember { mutableStateOf<List<OrchestratorItem>>(emptyList()) }
    var routines by remember { mutableStateOf<RoutineListData?>(null) }
    var cost by remember { mutableStateOf<CostReportData?>(null) }
    var selectedRun by remember { mutableStateOf<String?>(null) }
    var gates by remember { mutableStateOf<GateStatusData?>(null) }
    var timeline by remember { mutableStateOf<TimelineData?>(null) }
    var orgChart by remember { mutableStateOf<OrgChartData?>(null) }
    var personas by remember { mutableStateOf<List<PersonaSummary>>(emptyList()) }
    var shownPersona by remember { mutableStateOf<PersonaDetail?>(null) }
    var messages by remember { mutableStateOf<List<AgentMessageEntry>>(emptyList()) }
    var verdictRun by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    suspend fun call(words: List<String>, announceRefusal: Boolean = true): Relayed? {
        val reply = runControl(api, words, secret)
        if (announceRefusal && reply !is Relayed.Ran && reply !is Relayed.Started) {
            relayedNote(reply)?.let(say)
        }
        return reply
    }

    fun runAction(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                block()
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                say(e.message)
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(api, section, reloads, secret, selectedRepo) {
        loading = true
        try {
            when (section) {
                OrchestratorSection.Overview -> {
                    (call(listOf("company", "list")) as? Relayed.Ran)?.let { companies = it.output.toCompanyListData() }
                    (call(listOf("budget")) as? Relayed.Ran)?.let { budget = it.output.toBudgetData() }
                    (call(listOf("digest")) as? Relayed.Ran)?.let { digest = it.output.toDigestData() }
                    val repo = selectedRepo
                    if (repo != null) {
                        orchestratorItemsArgs(repo)?.let { args ->
                            (call(args) as? Relayed.Ran)?.list?.let { items = it.toOrchestratorItems() }
                        }
                    } else {
                        items = emptyList()
                    }
                }
                OrchestratorSection.Routines -> {
                    (call(listOf("routine", "list")) as? Relayed.Ran)?.let { routines = it.output.toRoutineListData() }
                }
                OrchestratorSection.Runs -> {
                    (call(listOf("cost")) as? Relayed.Ran)?.let { cost = it.output.toCostReportData() }
                }
                OrchestratorSection.Team -> {
                    (call(listOf("org", "list")) as? Relayed.Ran)?.let { orgChart = it.output.toOrgChartData() }
                    (call(listOf("persona", "list")) as? Relayed.Ran)?.list?.let { personas = it.toPersonaList() }
                    (call(listOf("message", "log", "--limit", "20")) as? Relayed.Ran)?.let { messages = it.output.toAgentMessageLog() }
                }
            }
        } catch (c: CancellationException) {
            throw c
        } catch (e: Exception) {
            say(e.message)
        } finally {
            loading = false
        }
    }

    LaunchedEffect(api, selectedRun, reloads, secret) {
        val run = selectedRun ?: run {
            gates = null
            timeline = null
            return@LaunchedEffect
        }
        try {
            gateStatusArgs(run)?.let { args ->
                (call(args) as? Relayed.Ran)?.let { gates = it.output.toGateStatusData() }
            }
            timelineArgs(run)?.let { args ->
                (call(args) as? Relayed.Ran)?.let { timeline = it.output.toTimelineData() }
            }
        } catch (c: CancellationException) {
            throw c
        } catch (e: Exception) {
            say(e.message)
        }
    }

    BackHandler(onBack = close)
    Column(Modifier.fillMaxSize()) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp + LocalReadableGutter.current, vertical = 10.dp),
        ) {
            FeatureIcon(Icons.Rounded.AccountTree, FeatureHue.Tasks, null, size = 30.dp)
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.orchestrator_title), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
            GlassIconButton(Icons.Rounded.Refresh, stringResource(R.string.refresh), { reloads += 1 }, size = 36.dp)
            Spacer(Modifier.size(8.dp))
            GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
        }
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp + LocalReadableGutter.current, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OrchestratorSection.entries.forEach { entry ->
                GlassChip(stringResource(entry.titleRes), { section = entry }, selected = section == entry)
            }
        }
        if (loading) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 4.dp))

        LazyColumn(
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = readablePadding(horizontal = 12.dp, top = 8.dp, bottom = 16.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item(key = section.name) {
                when (section) {
                    OrchestratorSection.Overview -> OverviewSection(
                        companies = companies,
                        budget = budget,
                        digest = digest,
                        repos = repos,
                        selectedRepo = selectedRepo,
                        items = items,
                        busy = busy,
                        onSelectRepo = { selectedRepo = it },
                        onUseCompany = { slug ->
                            companyUseArgs(slug)?.let { args ->
                                runAction {
                                    val reply = call(args)
                                    if (reply is Relayed.Ran) {
                                        relayedNote(reply)?.let(say)
                                        reloads += 1
                                    }
                                }
                            }
                        },
                    )
                    OrchestratorSection.Routines -> RoutinesSection(
                        data = routines,
                        busy = busy,
                        onRun = { routine ->
                            routineRunArgs(routine.name, routine.company)?.let { args ->
                                runAction {
                                    val reply = call(args)
                                    if (reply is Relayed.Ran) relayedNote(reply)?.let(say)
                                }
                            }
                        },
                    )
                    OrchestratorSection.Runs -> RunsSection(
                        cost = cost,
                        selectedRun = selectedRun,
                        gates = gates,
                        timeline = timeline,
                        busy = busy,
                        onSelectRun = { selectedRun = if (selectedRun == it) null else it },
                        onRunGate = { kind, run ->
                            gateRunArgs(kind, run)?.let { args ->
                                runAction {
                                    val reply = call(args)
                                    if (reply is Relayed.Ran) {
                                        relayedNote(reply)?.let(say)
                                        reloads += 1
                                    }
                                }
                            }
                        },
                        onRetry = { run ->
                            retryArgs(run)?.let { args ->
                                runAction {
                                    val reply = call(args)
                                    if (reply is Relayed.Ran) relayedNote(reply)?.let(say)
                                }
                            }
                        },
                        onOpenVerdict = { verdictRun = it },
                    )
                    OrchestratorSection.Team -> TeamSection(
                        orgChart = orgChart,
                        personas = personas,
                        agents = agents.agents,
                        messages = messages,
                        busy = busy,
                        onShowPersona = { id ->
                            personaShowArgs(id)?.let { args ->
                                runAction {
                                    (call(args) as? Relayed.Ran)?.output?.toPersonaDetail()?.let { shownPersona = it }
                                }
                            }
                        },
                        onFanOut = { prompt, kind, count, sent ->
                            fanOutArgs(prompt, kind, count)?.let { args ->
                                runAction {
                                    val reply = call(args)
                                    if (reply is Relayed.Ran) relayedNote(reply)?.let(say)
                                    if (reply is Relayed.Ran || reply is Relayed.Started) sent()
                                }
                            }
                        },
                        onSendMessage = { pane, text, sent ->
                            messageSendArgs(pane, text)?.let { args ->
                                runAction {
                                    val reply = call(args)
                                    if (reply is Relayed.Ran) {
                                        relayedNote(reply)?.let(say)
                                        reloads += 1
                                    }
                                    if (reply is Relayed.Ran || reply is Relayed.Started) sent()
                                }
                            }
                        },
                        onRevokeMessages = {
                            runAction {
                                val reply = call(listOf("message", "revoke"))
                                if (reply is Relayed.Ran) {
                                    relayedNote(reply)?.let(say)
                                    reloads += 1
                                }
                            }
                        },
                    )
                }
            }
        }
    }

    shownPersona?.let { persona ->
        AlertDialog(
            onDismissRequest = { shownPersona = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(listOfNotNull(persona.emoji, persona.name).joinToString(" ")) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (persona.description.isNotBlank()) {
                        Text(persona.description, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                    Text(persona.body, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
                }
            },
            confirmButton = { TextButton({ shownPersona = null }) { Text(stringResource(R.string.close)) } },
        )
    }

    verdictRun?.let { run ->
        VerdictDialog(
            run = run,
            repos = repos,
            busy = busy,
            dismiss = { verdictRun = null },
            submit = { verdict, repo, note ->
                verdictRun = null
                reviewVerdictArgs(verdict, run, repo, note)?.let { args ->
                    runAction {
                        val reply = call(args)
                        if (reply is Relayed.Ran) {
                            relayedNote(reply)?.let(say)
                            reloads += 1
                        }
                    }
                }
            },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun OverviewSection(
    companies: CompanyListData?,
    budget: BudgetData?,
    digest: DigestData?,
    repos: List<String>,
    selectedRepo: String?,
    items: List<OrchestratorItem>,
    busy: Boolean,
    onSelectRepo: (String) -> Unit,
    onUseCompany: (String) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        OrchCard(stringResource(R.string.orch_companies)) {
            val list = companies?.companies.orEmpty()
            if (list.isEmpty()) {
                OrchHint(stringResource(R.string.orch_empty_companies))
            } else {
                list.forEach { company ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .clickable(enabled = !company.active && !busy) { onUseCompany(company.slug) }
                            .padding(vertical = 6.dp, horizontal = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(company.name, fontWeight = FontWeight.SemiBold)
                            Text("${company.slug} · ${company.members} · ${company.repos}", style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                        if (company.active) {
                            OrchBadge(stringResource(R.string.orch_active), Palette.good)
                        } else {
                            TextButton({ onUseCompany(company.slug) }, enabled = !busy) { Text(stringResource(R.string.orch_use)) }
                        }
                    }
                }
            }
        }
        budget?.let { data ->
            OrchCard(stringResource(R.string.orch_budget)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(formatUsd(data.spendUsd), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    OrchBadge(data.state.replace('_', ' '), budgetColor(data.state))
                }
                val limits = buildList {
                    data.softUsd?.let { add(stringResource(R.string.orch_budget_soft, formatUsd(it))) }
                    data.hardUsd?.let { add(stringResource(R.string.orch_budget_hard, formatUsd(it))) }
                }.joinToString(" · ")
                Text(
                    listOfNotNull(data.period.takeIf { it.isNotBlank() }, limits.takeIf { it.isNotBlank() }).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                )
            }
        }
        digest?.let { data ->
            OrchCard(stringResource(R.string.orch_digest)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(formatUsd(data.spendUsd), fontWeight = FontWeight.SemiBold)
                    Text(stringResource(R.string.orch_waiting_count, data.waiting), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
                }
                data.members.forEach { member ->
                    Row(Modifier.fillMaxWidth()) {
                        Text(member.member, style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                        Text(formatUsd(member.spendUsd), style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
                    }
                }
                if (data.activity.isNotEmpty()) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        data.activity.forEach { act ->
                            OrchBadge("${act.kind} ${act.count}", Palette.accent)
                        }
                    }
                }
            }
        }
        OrchCard(stringResource(R.string.orch_board)) {
            if (repos.isEmpty()) {
                OrchHint(stringResource(R.string.orch_no_open_repo))
            } else {
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    repos.forEach { path ->
                        val label = path.substringAfterLast('/').ifEmpty { path }
                        GlassChip(label, { onSelectRepo(path) }, selected = path == selectedRepo)
                    }
                }
                if (items.isEmpty()) {
                    OrchHint(stringResource(R.string.orch_no_items))
                } else {
                    items.forEach { item ->
                        Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text(item.identifier, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.labelMedium, color = Palette.accent)
                                OrchBadge(item.state, Palette.muted)
                            }
                            Text(item.title, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            if (item.labels.isNotEmpty()) {
                                Text(item.labels.joinToString(", "), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun RoutinesSection(data: RoutineListData?, busy: Boolean, onRun: (RoutineSummary) -> Unit) {
    val list = data?.routines.orEmpty()
    if (list.isEmpty()) {
        OrchCard(stringResource(R.string.orch_section_routines)) {
            OrchHint(stringResource(R.string.orch_empty_routines))
        }
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        list.forEach { routine ->
            OrchCard(null) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(routine.name, fontWeight = FontWeight.SemiBold)
                            OrchBadge(
                                stringResource(if (routine.enabled) R.string.orch_on else R.string.orch_off),
                                if (routine.enabled) Palette.good else Palette.muted,
                            )
                        }
                        Text(routine.cron, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                    OutlinedButton({ onRun(routine) }, enabled = !busy) { Text(stringResource(R.string.orch_run)) }
                }
                val meta = listOfNotNull(
                    routine.repo,
                    routine.member,
                    routine.agent,
                    routine.lastOutcome?.let { stringResource(R.string.orch_routine_last, it) },
                ).joinToString(" · ")
                if (meta.isNotEmpty()) Text(meta, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RunsSection(
    cost: CostReportData?,
    selectedRun: String?,
    gates: GateStatusData?,
    timeline: TimelineData?,
    busy: Boolean,
    onSelectRun: (String) -> Unit,
    onRunGate: (String, String) -> Unit,
    onRetry: (String) -> Unit,
    onOpenVerdict: (String) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        OrchCard(stringResource(R.string.orch_runs)) {
            Text(
                stringResource(R.string.orch_total_spend, formatUsd(cost?.totalUsd ?: 0.0)),
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
            )
            val runs = cost?.runs.orEmpty().filter { !it.run.isNullOrBlank() }
            if (runs.isEmpty()) {
                OrchHint(stringResource(R.string.orch_empty_runs))
            } else {
                runs.forEach { entry ->
                    val runId = entry.run ?: return@forEach
                    val selected = runId == selectedRun
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (selected) Palette.accentSoft else Color.Transparent)
                            .clickable { onSelectRun(runId) }
                            .padding(8.dp),
                    ) {
                        Row(Modifier.fillMaxWidth()) {
                            Text(runId, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(formatUsd(entry.costMicroUsd / 1_000_000.0), fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
                        }
                        val sub = listOfNotNull(entry.branch, entry.host).joinToString(" · ")
                        if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                    }
                }
            }
        }

        if (selectedRun != null) {
            OrchCard(stringResource(R.string.orch_gates)) {
                val list = gates?.gates.orEmpty()
                list.forEach { gate ->
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(gate.kind, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                        OrchBadge(gate.state, orchGateColor(gate.state))
                    }
                    gate.reason?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = Palette.bad) }
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("checks", "e2e", "review").forEach { kind ->
                        GlassChip(
                            stringResource(R.string.orch_run_gate, kind),
                            { onRunGate(kind, selectedRun) },
                            modifier = Modifier.alpha(if (busy) 0.5f else 1f),
                        )
                    }
                }
                Spacer(Modifier.height(4.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton({ onRetry(selectedRun) }, enabled = !busy) { Text(stringResource(R.string.orch_retry)) }
                    Button({ onOpenVerdict(selectedRun) }, enabled = !busy) { Text(stringResource(R.string.orch_verdict)) }
                }
            }
            OrchCard(stringResource(R.string.orch_timeline)) {
                val entries = timeline?.entries.orEmpty()
                if (entries.isEmpty()) {
                    OrchHint(stringResource(R.string.orch_empty_timeline))
                } else {
                    entries.forEach { entry ->
                        Column(Modifier.fillMaxWidth().padding(vertical = 2.dp)) {
                            Text("#${entry.seq} · ${entry.kind} · ${entry.actor}", fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.labelSmall)
                            entry.detail?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis) }
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TeamSection(
    orgChart: OrgChartData?,
    personas: List<PersonaSummary>,
    agents: List<Agent>,
    messages: List<AgentMessageEntry>,
    busy: Boolean,
    onShowPersona: (String) -> Unit,
    onFanOut: (String, String, Int, () -> Unit) -> Unit,
    onSendMessage: (String, String, () -> Unit) -> Unit,
    onRevokeMessages: () -> Unit,
) {
    var fanPrompt by remember { mutableStateOf("") }
    var fanKind by remember { mutableStateOf("claude") }
    var fanCount by remember { mutableIntStateOf(2) }
    var targetPane by remember { mutableStateOf(agents.firstOrNull()?.paneId.orEmpty()) }
    LaunchedEffect(agents) { targetPane = keepPaneSelection(targetPane, agents.map { it.paneId }) }
    var msgText by remember { mutableStateOf("") }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        OrchCard(stringResource(R.string.orch_org)) {
            val members = orgChart?.members.orEmpty()
            if (members.isEmpty()) {
                OrchHint(stringResource(R.string.orch_empty_org))
            } else {
                members.forEach { member ->
                    val role = member.roleName ?: member.role
                    Column(Modifier.fillMaxWidth().padding(start = (member.depth.coerceAtMost(4) * 12).dp, top = 2.dp, bottom = 2.dp)) {
                        Text("${member.name} [$role]", fontWeight = FontWeight.SemiBold, style = MaterialTheme.typography.bodySmall)
                        val meta = listOfNotNull(member.persona, member.kind, member.model).joinToString(" · ")
                        if (meta.isNotEmpty()) Text(meta, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                    }
                }
            }
        }
        OrchCard(stringResource(R.string.orch_personas)) {
            if (personas.isEmpty()) {
                OrchHint(stringResource(R.string.orch_empty_personas))
            } else {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    personas.forEach { persona ->
                        val label = listOfNotNull(persona.emoji, persona.name).joinToString(" ")
                        GlassChip(label, { onShowPersona(persona.id) })
                    }
                }
            }
        }
        OrchCard(stringResource(R.string.orch_fan_out)) {
            OutlinedTextField(
                value = fanPrompt,
                onValueChange = { fanPrompt = it },
                modifier = Modifier.fillMaxWidth(),
                label = { Text(stringResource(R.string.orch_fan_out_prompt)) },
                maxLines = 3,
            )
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf("claude", "codex", "gemini").forEach { kind ->
                    GlassChip(kind, { fanKind = kind }, selected = fanKind == kind)
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.orch_fan_out_count, fanCount), modifier = Modifier.weight(1f))
                OutlinedButton({ fanCount = (fanCount - 1).coerceAtLeast(1) }) { Text("-") }
                OutlinedButton({ fanCount = (fanCount + 1).coerceAtMost(4) }) { Text("+") }
            }
            Button(
                onClick = {
                    val sent = fanPrompt
                    onFanOut(sent, fanKind, fanCount) { if (fanPrompt == sent) fanPrompt = "" }
                },
                enabled = !busy && fanPrompt.isNotBlank(),
                modifier = Modifier.fillMaxWidth(),
            ) { Text(stringResource(R.string.orch_fan_out_open)) }
        }
        OrchCard(stringResource(R.string.orch_messages)) {
            if (agents.isNotEmpty()) {
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    agents.forEach { agent ->
                        GlassChip(agent.label, { targetPane = agent.paneId }, selected = targetPane == agent.paneId)
                    }
                }
            }
            OutlinedTextField(
                value = msgText,
                onValueChange = { msgText = it },
                modifier = Modifier.fillMaxWidth(),
                label = { Text(stringResource(R.string.orch_message_text)) },
                maxLines = 2,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = {
                        val sent = msgText
                        onSendMessage(targetPane, sent) { if (msgText == sent) msgText = "" }
                    },
                    enabled = !busy && targetPane.isNotBlank() && msgText.isNotBlank(),
                    modifier = Modifier.weight(1f),
                ) { Text(stringResource(R.string.orch_message_ask)) }
                OutlinedButton(onRevokeMessages, enabled = !busy) { Text(stringResource(R.string.orch_message_revoke)) }
            }
            messages.forEach { entry ->
                Column(Modifier.fillMaxWidth().padding(vertical = 2.dp)) {
                    Text("${entry.from ?: "?"} -> ${entry.to} [${entry.outcome}]", fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.labelSmall)
                    Text(entry.text, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun VerdictDialog(
    run: String,
    repos: List<String>,
    busy: Boolean,
    dismiss: () -> Unit,
    submit: (String, String, String?) -> Unit,
) {
    var verdict by remember { mutableStateOf("approve") }
    var repo by remember(repos) { mutableStateOf(repos.firstOrNull() ?: "") }
    var note by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.orch_verdict_title, run)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf("approve", "changes", "ready").forEach { choice ->
                        GlassChip(choice, { verdict = choice }, selected = verdict == choice)
                    }
                }
                if (repos.isEmpty()) {
                    OrchHint(stringResource(R.string.orch_no_open_repo))
                } else {
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        repos.forEach { path ->
                            GlassChip(path.substringAfterLast('/').ifEmpty { path }, { repo = path }, selected = repo == path)
                        }
                    }
                }
                OutlinedTextField(
                    value = note,
                    onValueChange = { note = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(stringResource(R.string.orch_verdict_note)) },
                )
            }
        },
        dismissButton = { TextButton(dismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(
                onClick = { submit(verdict, repo, note.takeIf { it.isNotBlank() }) },
                enabled = !busy && repo.isNotBlank(),
            ) { Text(stringResource(R.string.orch_verdict_submit)) }
        },
    )
}

@Composable
private fun OrchCard(title: String?, content: @Composable () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(shape, tint = Palette.surfaceContainer, elevation = 3.dp)
            .then(if (title != null) Modifier.border(1.dp, FeatureHue.Tasks.edge(Palette.theme), shape) else Modifier)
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
private fun OrchBadge(label: String, color: Color) {
    Text(
        label,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.SemiBold,
        color = color,
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .background(color.copy(alpha = 0.14f))
            .padding(horizontal = 6.dp, vertical = 2.dp),
    )
}

@Composable
private fun OrchHint(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
}
