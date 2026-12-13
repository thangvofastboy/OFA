package io.github.thangvofastboy.ofa.remote

// Pure progress and dispatch logic behind the charts, the flow diagram and the
// dispatch tracker. No android.* or org.json here, so JVM tests cover it.

/** Agent statuses counted: one computer's, or the whole fleet's. */
data class AgentMix(val working: Int = 0, val blocked: Int = 0, val done: Int = 0, val idle: Int = 0) {
    val total: Int get() = working + blocked + done + idle

    operator fun plus(other: AgentMix) =
        AgentMix(working + other.working, blocked + other.blocked, done + other.done, idle + other.idle)
}

fun agentMix(statuses: Iterable<String>): AgentMix {
    var working = 0
    var blocked = 0
    var done = 0
    var idle = 0
    for (status in statuses) {
        when (status) {
            "working" -> working++
            "blocked" -> blocked++
            "done" -> done++
            else -> idle++
        }
    }
    return AgentMix(working, blocked, done, idle)
}

/** One row of the load chart: an online computer and its agents. */
data class MachineLoad(val label: String, val origin: String, val mix: AgentMix, val cpu: Double?)

fun machineLoads(machines: List<MachineTelemetry>): List<MachineLoad> = machines
    .filter { it.link == MachineLink.Online }
    .map { m -> MachineLoad(m.server.label, m.server.origin, agentMix(m.agents?.agents.orEmpty().map { it.status }), m.health?.cpu) }

/** The stages of the agent flow, left to right. */
enum class FlowStage { Queued, Running, Blocked, Done }

data class StageCount(val stage: FlowStage, val count: Int)

/** Work waiting for approval, running, blocked on a person, and finished. Idle agents are not work. */
fun agentFlow(mix: AgentMix, waiting: Int): List<StageCount> = listOf(
    StageCount(FlowStage.Queued, waiting.coerceAtLeast(0)),
    StageCount(FlowStage.Running, mix.working),
    StageCount(FlowStage.Blocked, mix.blocked),
    StageCount(FlowStage.Done, mix.done),
)

/** Whole percent of `done` out of `total`, 0 when there is nothing. */
fun percentOf(done: Int, total: Int): Int = if (total <= 0) 0 else ((done.toLong() * 100) / total).toInt().coerceIn(0, 100)

/**
 * Start and sweep angles, in degrees from 12 o'clock clockwise, of a ring's
 * segments; zero values get none. A `gap` separates segments when there are
 * two or more, so a lone segment closes the ring.
 */
fun donutSweeps(values: List<Int>, gap: Float = 3f): List<Pair<Float, Float>?> {
    val total = values.sumOf { it.coerceAtLeast(0) }
    if (total == 0) return values.map { null }
    val shown = values.count { it > 0 }
    val gapEach = if (shown > 1) gap else 0f
    val usable = 360f - gapEach * shown
    var start = -90f
    return values.map { value ->
        if (value <= 0) return@map null
        val sweep = usable * value / total
        val segment = start + gapEach / 2 to sweep
        start += sweep + gapEach
        segment
    }
}

/** Open Linear issues by priority: index 0 none, 1 urgent (P0) … 4 low (P3). */
fun openByPriority(issues: List<LinearIssue>): IntArray {
    val counts = IntArray(5)
    for (issue in issues) {
        if (issue.state.type == "completed" || issue.state.type == "canceled") continue
        counts[issue.priority.coerceIn(0, 4)]++
    }
    return counts
}

/** The agent CLI a new tab starts before the task is typed into it. */
enum class AgentRuntime(val command: String, val label: String) {
    Claude("claude", "Claude Code"),
    Codex("codex", "Codex"),
    Gemini("gemini", "Gemini CLI"),
    OpenCode("opencode", "OpenCode"),
    Copilot("copilot", "GitHub Copilot"),
    Cursor("cursor-agent", "Cursor Agent"),
    Aider("aider", "Aider"),
    Amp("amp", "Amp"),
    Goose("goose", "Goose"),
    Kimi("kimi", "Kimi Code"),
    Qwen("qwen", "Qwen Code"),
    Grok("grok", "Grok CLI"),
    Antigravity("agy", "Antigravity"),
}

/** How the agent should approach a custom task; the instruction goes to the agent as written. */
enum class TaskTemplate(val instruction: String) {
    FixBug("Find the root cause, fix it with the smallest change, and add a regression test."),
    Review("Review the current changes for bugs, risks and missing tests. Report findings; do not edit files."),
    Tests("Add focused tests for the behaviour described. Change production code only if a test exposes a bug."),
    Refactor("Refactor for clarity without changing behaviour, keeping every test green."),
    Investigate("Investigate and report what you find with file:line evidence. Do not edit files."),
}

fun buildTaskPrompt(title: String, body: String, template: TaskTemplate?): String {
    val base = buildCustomTaskPrompt(title, body)
    return if (template == null) base else "$base\n\nApproach: ${template.instruction}"
}

/** The online computer with the fewest busy agents, then the lowest CPU; null when none is online. */
fun leastLoaded(machines: List<MachineTelemetry>): MachineTelemetry? = machines
    .filter { it.link == MachineLink.Online }
    .minWithOrNull(
        compareBy<MachineTelemetry> { m -> m.agents?.agents.orEmpty().count { it.status == "working" || it.status == "blocked" } }
            .thenBy { it.health?.cpu ?: Double.MAX_VALUE },
    )

/** Where a dispatched task stands, read from its agent's status. */
enum class TrackState { Sent, Running, Blocked, Done, Idle }

/**
 * A task sent from the phone. `paneId` is the agent it went to; for a new
 * agent it is null until a pane absent from `knownPanes` (the panes before
 * dispatch) appears on that computer and is pinned.
 */
data class DispatchRecord(
    val id: Long,
    val origin: String,
    val computer: String,
    val title: String,
    val runtime: String?,
    val paneId: String?,
    val knownPanes: Set<String>,
    val atMillis: Long,
)

const val MAX_DISPATCH_RECORDS = 20

/** `record` first, the oldest past [MAX_DISPATCH_RECORDS] dropped. */
fun addRecord(records: List<DispatchRecord>, record: DispatchRecord): List<DispatchRecord> =
    (listOf(record) + records.filterNot { it.id == record.id }).take(MAX_DISPATCH_RECORDS)

/**
 * Pins each unpinned record to the first new pane on its computer that no
 * other record holds, oldest record first so two quick dispatches keep their order.
 */
fun pinPanes(records: List<DispatchRecord>, agentsByOrigin: Map<String, List<Agent>>): List<DispatchRecord> {
    val taken = records.mapNotNull { it.paneId }.toMutableSet()
    val pinned = HashMap<Long, String>()
    for (record in records.sortedBy { it.atMillis }) {
        if (record.paneId != null) continue
        val fresh = agentsByOrigin[record.origin].orEmpty()
            .firstOrNull { it.paneId !in record.knownPanes && it.paneId !in taken } ?: continue
        taken += fresh.paneId
        pinned[record.id] = fresh.paneId
    }
    if (pinned.isEmpty()) return records
    return records.map { r -> pinned[r.id]?.let { r.copy(paneId = it) } ?: r }
}

fun trackState(record: DispatchRecord, agents: List<Agent>): TrackState {
    val agent = record.paneId?.let { id -> agents.firstOrNull { it.paneId == id } } ?: return TrackState.Sent
    return when (agent.status) {
        "working" -> TrackState.Running
        "blocked" -> TrackState.Blocked
        "done" -> TrackState.Done
        else -> TrackState.Idle
    }
}

/** Pipeline stages of a Linear cycle/team flow diagram. */
enum class LinearFlowStage(val stateType: String) {
    Backlog("backlog"),
    Todo("unstarted"),
    InProgress("started"),
    Done("completed"),
}

fun linearFlow(progress: LinearProgress): List<Pair<LinearFlowStage, Int>> = listOf(
    LinearFlowStage.Backlog to progress.backlog.coerceAtLeast(0),
    LinearFlowStage.Todo to progress.todo.coerceAtLeast(0),
    LinearFlowStage.InProgress to progress.inProgress.coerceAtLeast(0),
    LinearFlowStage.Done to progress.done.coerceAtLeast(0),
)

private fun escapeField(raw: String): String =
    raw.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("|", "\\p")

private fun unescapeField(raw: String): String {
    val out = StringBuilder(raw.length)
    var i = 0
    while (i < raw.length) {
        val ch = raw[i]
        if (ch == '\\' && i + 1 < raw.length) {
            when (raw[i + 1]) {
                '\\' -> { out.append('\\'); i += 2; continue }
                't' -> { out.append('\t'); i += 2; continue }
                'n' -> { out.append('\n'); i += 2; continue }
                'p' -> { out.append('|'); i += 2; continue }
            }
        }
        out.append(ch)
        i++
    }
    return out.toString()
}

/** Encodes bounded [records] into line-delimited text without `org.json` so JVM tests cover it. */
fun encodeDispatchRecords(records: List<DispatchRecord>): String =
    records.take(MAX_DISPATCH_RECORDS).joinToString("\n") { r ->
        listOf(
            r.id.toString(),
            escapeField(r.origin),
            escapeField(r.computer),
            escapeField(r.title),
            r.runtime?.let(::escapeField).orEmpty(),
            r.paneId?.let(::escapeField).orEmpty(),
            r.knownPanes.joinToString("|") { escapeField(it) },
            r.atMillis.toString(),
        ).joinToString("\t")
    }

/** Decodes [encodeDispatchRecords] output, ignoring malformed lines and bounding at [MAX_DISPATCH_RECORDS]. */
fun decodeDispatchRecords(raw: String?): List<DispatchRecord> {
    if (raw.isNullOrBlank()) return emptyList()
    return raw.lineSequence()
        .filter { it.isNotBlank() }
        .mapNotNull { line ->
            val parts = line.split('\t')
            if (parts.size != 8) return@mapNotNull null
            val id = parts[0].toLongOrNull() ?: return@mapNotNull null
            val atMillis = parts[7].toLongOrNull() ?: return@mapNotNull null
            val origin = unescapeField(parts[1])
            if (origin.isBlank()) return@mapNotNull null
            val known = if (parts[6].isEmpty()) emptySet() else parts[6].split('|').map(::unescapeField).toSet()
            DispatchRecord(
                id = id,
                origin = origin,
                computer = unescapeField(parts[2]),
                title = unescapeField(parts[3]),
                runtime = parts[4].takeIf { it.isNotEmpty() }?.let(::unescapeField),
                paneId = parts[5].takeIf { it.isNotEmpty() }?.let(::unescapeField),
                knownPanes = known,
                atMillis = atMillis,
            )
        }
        .take(MAX_DISPATCH_RECORDS)
        .toList()
}
