package io.github.thangvofastboy.ofa.remote

import androidx.annotation.StringRes

/**
 * What a task offers, in the order the sheet draws it: the phone's twin of the desktop's action
 * matrix (`orchestrator/view/tasks/actions.rs`). Pure, so it is table-tested without a screen.
 */
enum class AgentTaskAction { APPROVE, DENY, OPEN_PANE, REVIEW, MESSAGE, RETRY, CANCEL }

/** What a root's tree offers from its `⋯` menu. */
enum class AgentTreeAction { EDIT_LIMITS, PAUSE, RESUME, TIDY, CANCEL }

/** The computer counts a message in characters (Unicode scalar values), not bytes. */
internal const val MAX_MESSAGE_CHARS = 4_096

private val PANE_STATES = setOf(
    AgentTaskState.STARTING, AgentTaskState.RUNNING, AgentTaskState.DONE, AgentTaskState.FAILED, AgentTaskState.FINISHED_UNREPORTED,
)
private val REVIEW_STATES = setOf(
    AgentTaskState.RUNNING, AgentTaskState.DONE, AgentTaskState.FAILED, AgentTaskState.FINISHED_UNREPORTED,
    AgentTaskState.CANCELLED, AgentTaskState.DENIED,
)
private val RETRY_STATES = setOf(AgentTaskState.FAILED, AgentTaskState.FINISHED_UNREPORTED, AgentTaskState.CANCELLED)

/** The bar's order, as the desktop's `progress.rs` draws it. */
private val SEGMENT_ORDER = listOf(
    AgentTaskState.DONE, AgentTaskState.RUNNING, AgentTaskState.STARTING, AgentTaskState.AWAITING_APPROVAL, AgentTaskState.QUEUED,
    AgentTaskState.FAILED, AgentTaskState.FINISHED_UNREPORTED, AgentTaskState.CANCELLED, AgentTaskState.DENIED,
)

/**
 * The actions [task] offers in its state. Unlike the desktop, the phone cannot see whether the
 * task's own agent is still live, so Message is offered on every running task and the computer
 * answers `not_own_agent` when it is not. A root is never re-run here: the computer answers
 * `root_retry`, so the sheet points to New task instead ([rootRestartHint]).
 */
internal fun taskActions(task: AgentTask): List<AgentTaskAction> {
    val state = task.state
    val actions = ArrayList<AgentTaskAction>(4)
    if (state == AgentTaskState.AWAITING_APPROVAL) actions += listOf(AgentTaskAction.APPROVE, AgentTaskAction.DENY)
    if (task.pane != null && state in PANE_STATES) actions += AgentTaskAction.OPEN_PANE
    if (task.worktree && task.local && state in REVIEW_STATES) actions += AgentTaskAction.REVIEW
    if (state == AgentTaskState.RUNNING) actions += AgentTaskAction.MESSAGE
    if (task.parentId != null && !task.retried && state in RETRY_STATES) actions += AgentTaskAction.RETRY
    if (state.cancellable) actions += AgentTaskAction.CANCEL
    return actions
}

/** A root that ended in a way the desktop would re-run: the phone says to start it again from New task. */
internal fun rootRestartHint(task: AgentTask): Boolean = task.parentId == null && task.state in RETRY_STATES

/** The tree actions of [root]; Edit limits only when the computer sent the tree's limits, so `was` is known. */
internal fun treeActions(root: AgentTask, usage: AgentTreeUsage?): List<AgentTreeAction> {
    val open = !root.state.terminal
    val actions = ArrayList<AgentTreeAction>(4)
    if (open && usage?.limits != null) actions += AgentTreeAction.EDIT_LIMITS
    if (open) actions += if (usage?.paused ?: root.paused) AgentTreeAction.RESUME else AgentTreeAction.PAUSE
    actions += AgentTreeAction.TIDY
    if (open) actions += AgentTreeAction.CANCEL
    return actions
}

/** One root and its rows (the root first, at level 0), in the list's order. */
data class AgentTaskTree(val root: AgentTask, val rows: List<AgentTaskRow>) {
    val subtasks get() = rows.drop(1).map { it.task }
}

/** The list's rows cut into trees: every level-0 row starts one. */
internal fun agentTaskTrees(tasks: List<AgentTask>): List<AgentTaskTree> {
    val trees = ArrayList<AgentTaskTree>()
    var current = ArrayList<AgentTaskRow>()
    fun close() {
        if (current.isNotEmpty()) trees += AgentTaskTree(current.first().task, current)
    }
    agentTaskRows(tasks).forEach { row ->
        if (row.level == 0) {
            close()
            current = ArrayList()
        }
        current.add(row)
    }
    close()
    return trees
}

/** Sub-task counts by state in the bar's order, zero counts and unknown states left out. */
internal fun agentTaskSegments(tree: AgentTaskTree): List<Pair<AgentTaskState, Int>> {
    val counts = tree.subtasks.groupingBy { it.state }.eachCount()
    return SEGMENT_ORDER.mapNotNull { state -> counts[state]?.let { state to it } }
}

enum class AgentGaugeKind { RUNNING, TOTAL, DEPTH, BUDGET }

/** One gauge chip; `limit` null when there is none (no budget, or no limits sent). */
data class AgentGauge(val kind: AgentGaugeKind, val value: Long, val limit: Long?) {
    val full get() = limit != null && value >= limit
}

/** The running, total, depth and budget gauges of an open tree, in that order. */
internal fun agentTreeGauges(tree: AgentTaskTree, usage: AgentTreeUsage): List<AgentGauge> {
    val limits = usage.limits
    return listOf(
        AgentGauge(AgentGaugeKind.RUNNING, usage.running.toLong(), limits?.maxRunning?.toLong()),
        AgentGauge(AgentGaugeKind.TOTAL, usage.total.toLong(), limits?.maxTotal?.toLong()),
        AgentGauge(AgentGaugeKind.DEPTH, tree.rows.maxOf { it.task.depth }.toLong(), limits?.maxDepth?.toLong()),
        AgentGauge(AgentGaugeKind.BUDGET, usage.spendMicroUsd ?: 0L, limits?.budgetMicroUsd),
    )
}

/** Whether [new] allows more than [was]: the computer's `Limits::raises`, without kinds (the phone never edits them). */
internal fun limitsRaise(was: AgentTaskLimits, new: AgentTaskLimits): Boolean =
    new.maxRunning > was.maxRunning || new.maxTotal > was.maxTotal || new.maxDepth > was.maxDepth ||
        widensProfiles(was.allowedProfiles, new.allowedProfiles) ||
        when {
            was.budgetMicroUsd == null -> false
            new.budgetMicroUsd == null -> true
            else -> new.budgetMicroUsd > was.budgetMicroUsd
        }

/** The computer's bounds (`tasks/model.rs` LIMIT_MAX_STEP, LIMIT_MAX_TOTAL; `remote/tasks.rs` MAX_BUDGET). */
private const val MAX_STEP = 32
private const val MAX_TOTAL = 256
private const val MAX_BUDGET_MICRO = 1_000_000_000_000_000L

/**
 * The limits typed into the Edit limits sheet, or null when one is out of the computer's bounds.
 * A blank budget means none; a budget is dollars with at most 6 decimals. `kinds` pass through
 * unchanged: only the computer adds a kind. `profiles` is the allowed-profile list as picked.
 */
internal fun parseLimitsInput(running: String, total: String, depth: String, budget: String, kinds: List<String>, profiles: List<String> = emptyList()): AgentTaskLimits? {
    val maxRunning = running.trim().toIntOrNull()?.takeIf { it in 1..MAX_STEP } ?: return null
    val maxTotal = total.trim().toIntOrNull()?.takeIf { it in 1..MAX_TOTAL } ?: return null
    val maxDepth = depth.trim().toIntOrNull()?.takeIf { it in 1..MAX_STEP } ?: return null
    val budgetMicro = if (budget.isBlank()) {
        null
    } else {
        val dollars = budget.trim().removePrefix("$").toBigDecimalOrNull() ?: return null
        if (dollars.signum() < 0 || dollars.stripTrailingZeros().scale() > 6) return null
        runCatching { dollars.movePointRight(6).longValueExact() }.getOrNull()?.takeIf { it <= MAX_BUDGET_MICRO } ?: return null
    }
    return AgentTaskLimits(maxRunning, maxTotal, maxDepth, kinds, budgetMicro, profiles)
}

/** The budget as the sheet's field shows it: dollars without trailing zeros, blank for none. */
internal fun budgetField(micro: Long?): String =
    micro?.toBigDecimal()?.movePointLeft(6)?.stripTrailingZeros()?.toPlainString().orEmpty()

/** How long a task ran: from its start to its last change once ended, else to [now]. Null before it started. */
internal fun agentTaskElapsedMs(task: AgentTask, now: Long): Long? {
    val start = task.startedAt ?: return null
    val end = if (task.state.terminal) task.updatedAt ?: now else now
    return (end - start).coerceAtLeast(0)
}

internal fun elapsedText(ms: Long): String {
    val s = ms / 1_000
    return when {
        s < 60 -> "${s}s"
        s < 3_600 -> "${s / 60}m"
        s < 86_400 -> "${s / 3_600}h ${(s % 3_600) / 60}m"
        else -> "${s / 86_400}d ${(s % 86_400) / 3_600}h"
    }
}

/** The longest prefix of this text of at most [max] characters, never splitting a surrogate pair. */
internal fun String.takeCodePoints(max: Int): String =
    if (codePointCount(0, length) <= max) this else substring(0, offsetByCodePoints(0, max))

/**
 * The phone's own words for a task refusal the computer tells apart by code; null keeps the computer's
 * message. `switch_failed` is left to the computer: its message says whether the old profile runs again.
 */
@StringRes
internal fun agentTaskErrorRes(code: String?): Int? = when (code) {
    "already_retried" -> R.string.agent_tasks_err_already_retried
    "conversation_not_shared" -> R.string.agent_tasks_err_conversation_not_shared
    "dependency_not_done" -> R.string.agent_tasks_err_dependency_not_done
    "kinds_on_computer" -> R.string.agent_tasks_err_kinds_on_computer
    "limits_changed" -> R.string.agent_tasks_err_limits_changed
    "no_allowed_profile" -> R.string.agent_tasks_err_no_allowed_profile
    "no_other_profile" -> R.string.agent_tasks_err_no_other_profile
    "no_window" -> R.string.agent_tasks_err_no_window
    "no_worktree" -> R.string.agent_tasks_err_no_worktree
    "not_claude" -> R.string.agent_tasks_err_not_claude
    "not_open" -> R.string.agent_tasks_err_not_open
    "not_own_agent" -> R.string.agent_tasks_err_not_own_agent
    "not_retriable" -> R.string.agent_tasks_err_not_retriable
    "not_root" -> R.string.agent_tasks_err_not_root
    "not_running" -> R.string.agent_tasks_err_not_running
    "on_host" -> R.string.agent_tasks_err_on_host
    "parent_ended" -> R.string.agent_tasks_err_parent_ended
    "profile_unavailable" -> R.string.agent_tasks_err_profile_unavailable
    "root_retry" -> R.string.agent_tasks_err_root_retry
    "same_profile" -> R.string.agent_tasks_err_same_profile
    "stop_failed" -> R.string.agent_tasks_err_stop_failed
    "switch_in_progress" -> R.string.agent_tasks_err_switch_in_progress
    "window_busy" -> R.string.agent_tasks_err_window_busy
    else -> null
}
