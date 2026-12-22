package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentTaskActionsTest {
    private fun task(
        id: Long = 2,
        parent: Long? = 1,
        state: AgentTaskState = AgentTaskState.RUNNING,
        pane: String? = "p1",
        worktree: Boolean = true,
        local: Boolean = true,
        retried: Boolean = false,
        depth: Int = 1,
    ) = AgentTask(
        id = id, rootId = 1, parentId = parent, title = "t$id", prompt = null, kind = "claude", model = null, effort = null,
        state = state, rawState = state.wire, reason = null, reportStatus = null, report = null, branch = null, afterId = null,
        depth = depth, retried = retried, worktree = worktree, local = local, pane = pane,
    )

    private val limits = AgentTaskLimits(maxRunning = 3, maxTotal = 8, maxDepth = 2, allowedKinds = listOf("claude"), budgetMicroUsd = 5_000_000)

    @Test
    fun parsesNewRowFieldsAndTrees() {
        val list = JSONObject(
            """{"tasks":[
                 {"id":1,"root_id":1,"parent_id":null,"title":"Root","kind":"claude","state":"running","depth":0,"paused":true,"retried":false,"worktree":true,"local":true,"pane":"w1:p1","role":"lead","created_at":1000,"started_at":2000,"updated_at":3000},
                 {"id":2,"root_id":1,"parent_id":1,"title":"Sub","kind":"codex","state":"failed","depth":1,"retry_of":null,"retried":true,"worktree":false,"local":false,"pane":null,"started_at":null}
               ],
               "trees":{"1":{"root":1,"paused":true,"limits":{"max_running":3,"max_total":8,"max_depth":2,"allowed_kinds":["claude"],"budget_micro_usd":null},"running":1,"total":2,"spend_micro_usd":1840000},
                        "9":{"root":9,"paused":false,"limits":null,"running":0,"total":0,"spend_micro_usd":null}}}""",
        ).toAgentTaskList()
        val root = list.tasks[0]
        assertTrue(root.paused)
        assertEquals("w1:p1", root.pane)
        assertEquals("lead", root.role)
        assertEquals(2000L, root.startedAt)
        assertEquals(3000L, root.updatedAt)
        val sub = list.tasks[1]
        assertTrue(sub.retried)
        assertFalse(sub.worktree)
        assertFalse(sub.local)
        assertNull(sub.pane)
        assertNull(sub.retryOf)
        assertNull(sub.startedAt)
        val tree = list.trees.getValue(1)
        assertTrue(tree.paused)
        assertEquals(3, tree.limits?.maxRunning)
        assertNull(tree.limits?.budgetMicroUsd)
        assertEquals(1_840_000L, tree.spendMicroUsd)
        assertNull(list.trees.getValue(9).limits)
        assertNull(list.trees.getValue(9).spendMicroUsd)
    }

    @Test
    fun anOlderComputerWithoutTheNewFieldsStillParses() {
        val list = JSONObject("""{"tasks":[{"id":3,"state":"queued","retry_of":2}]}""").toAgentTaskList()
        assertTrue(list.trees.isEmpty())
        val row = list.tasks.single()
        assertEquals(2L, row.retryOf)
        assertFalse(row.paused)
        assertTrue(row.local)
        assertFalse(row.worktree)
    }

    @Test
    fun limitsJsonSendsANullBudget() {
        val json = limits.copy(budgetMicroUsd = null).toJson()
        assertTrue(json.isNull("budget_micro_usd"))
        assertEquals(limits.copy(budgetMicroUsd = null), json.toAgentTaskLimits())
        assertEquals(limits, limits.toJson().toAgentTaskLimits())
    }

    @Test
    fun taskActionsFollowTheMatrix() {
        val cases = listOf(
            task(state = AgentTaskState.QUEUED) to listOf(AgentTaskAction.CANCEL),
            task(state = AgentTaskState.AWAITING_APPROVAL) to listOf(AgentTaskAction.APPROVE, AgentTaskAction.DENY, AgentTaskAction.CANCEL),
            task(state = AgentTaskState.STARTING) to listOf(AgentTaskAction.OPEN_PANE, AgentTaskAction.CANCEL),
            task(state = AgentTaskState.STARTING, pane = null) to listOf(AgentTaskAction.CANCEL),
            task(state = AgentTaskState.RUNNING) to listOf(AgentTaskAction.OPEN_PANE, AgentTaskAction.REVIEW, AgentTaskAction.MESSAGE, AgentTaskAction.CANCEL),
            task(state = AgentTaskState.RUNNING, local = false) to listOf(AgentTaskAction.OPEN_PANE, AgentTaskAction.MESSAGE, AgentTaskAction.CANCEL),
            task(state = AgentTaskState.DONE) to listOf(AgentTaskAction.OPEN_PANE, AgentTaskAction.REVIEW),
            task(state = AgentTaskState.FAILED) to listOf(AgentTaskAction.OPEN_PANE, AgentTaskAction.REVIEW, AgentTaskAction.RETRY),
            task(state = AgentTaskState.FAILED, retried = true) to listOf(AgentTaskAction.OPEN_PANE, AgentTaskAction.REVIEW),
            task(state = AgentTaskState.FINISHED_UNREPORTED, pane = null, worktree = false) to listOf(AgentTaskAction.RETRY),
            task(state = AgentTaskState.CANCELLED) to listOf(AgentTaskAction.REVIEW, AgentTaskAction.RETRY),
            task(state = AgentTaskState.DENIED) to listOf(AgentTaskAction.REVIEW),
            // A root is never re-run here: the computer answers root_retry.
            task(id = 1, parent = null, state = AgentTaskState.FAILED, pane = null, worktree = false) to emptyList<AgentTaskAction>(),
        )
        cases.forEach { (task, expected) -> assertEquals("${task.state} $task", expected, taskActions(task)) }
        cases.forEach { (task, _) -> assertTrue(taskActions(task).size <= 4) }
    }

    @Test
    fun rootRestartHintOnlyForAnEndedRoot() {
        assertTrue(rootRestartHint(task(id = 1, parent = null, state = AgentTaskState.CANCELLED)))
        assertFalse(rootRestartHint(task(id = 1, parent = null, state = AgentTaskState.DENIED)))
        assertFalse(rootRestartHint(task(state = AgentTaskState.FAILED)))
    }

    @Test
    fun treeActionsNeedAnOpenRootAndItsLimits() {
        val root = task(id = 1, parent = null, depth = 0)
        val usage = AgentTreeUsage(root = 1, paused = false, limits = limits, running = 1, total = 2, spendMicroUsd = 0)
        assertEquals(listOf(AgentTreeAction.EDIT_LIMITS, AgentTreeAction.PAUSE, AgentTreeAction.TIDY, AgentTreeAction.CANCEL), treeActions(root, usage))
        assertEquals(listOf(AgentTreeAction.EDIT_LIMITS, AgentTreeAction.RESUME, AgentTreeAction.TIDY, AgentTreeAction.CANCEL), treeActions(root, usage.copy(paused = true)))
        assertEquals(listOf(AgentTreeAction.PAUSE, AgentTreeAction.TIDY, AgentTreeAction.CANCEL), treeActions(root, usage.copy(limits = null)))
        assertEquals(listOf(AgentTreeAction.RESUME, AgentTreeAction.TIDY, AgentTreeAction.CANCEL), treeActions(root.copy(paused = true), null))
        assertEquals(listOf(AgentTreeAction.TIDY), treeActions(root.copy(state = AgentTaskState.DONE), null))
    }

    @Test
    fun treesSplitAtEachRootAndSegmentsCountSubtasksInOrder() {
        val tasks = listOf(
            task(id = 1, parent = null, depth = 0),
            task(id = 2, state = AgentTaskState.FAILED),
            task(id = 3, state = AgentTaskState.DONE),
            task(id = 4, parent = 3, state = AgentTaskState.DONE, depth = 2),
            task(id = 5, state = AgentTaskState.RUNNING),
            task(id = 7, parent = null, state = AgentTaskState.DONE, depth = 0).copy(rootId = 7),
        )
        val trees = agentTaskTrees(tasks)
        assertEquals(listOf(7L, 1L), trees.map { it.root.id })
        assertEquals(listOf(1L, 2L, 3L, 4L, 5L), trees[1].rows.map { it.task.id })
        assertEquals(
            listOf(AgentTaskState.DONE to 2, AgentTaskState.RUNNING to 1, AgentTaskState.FAILED to 1),
            agentTaskSegments(trees[1]),
        )
        assertTrue(agentTaskSegments(trees[0]).isEmpty())
    }

    @Test
    fun gaugesCompareUsageWithLimits() {
        val tree = agentTaskTrees(listOf(task(id = 1, parent = null, depth = 0), task(id = 2, depth = 2).copy(parentId = 1))).single()
        val usage = AgentTreeUsage(root = 1, paused = false, limits = limits, running = 3, total = 6, spendMicroUsd = 1_840_000)
        assertEquals(
            listOf(
                AgentGauge(AgentGaugeKind.RUNNING, 3, 3),
                AgentGauge(AgentGaugeKind.TOTAL, 6, 8),
                AgentGauge(AgentGaugeKind.DEPTH, 2, 2),
                AgentGauge(AgentGaugeKind.BUDGET, 1_840_000, 5_000_000),
            ),
            agentTreeGauges(tree, usage),
        )
        assertEquals(listOf(true, false, true, false), agentTreeGauges(tree, usage).map { it.full })
        val bare = agentTreeGauges(tree, usage.copy(limits = null, spendMicroUsd = null))
        assertTrue(bare.all { it.limit == null && !it.full })
        assertEquals(0L, bare.last().value)
    }

    @Test
    fun aRaiseIsAnyLargerCountOrBudget() {
        assertFalse(limitsRaise(limits, limits))
        assertFalse(limitsRaise(limits, limits.copy(maxRunning = 1, budgetMicroUsd = 1)))
        assertTrue(limitsRaise(limits, limits.copy(maxRunning = 4)))
        assertTrue(limitsRaise(limits, limits.copy(maxTotal = 9)))
        assertTrue(limitsRaise(limits, limits.copy(maxDepth = 3)))
        assertTrue(limitsRaise(limits, limits.copy(budgetMicroUsd = 6_000_000)))
        // Dropping a budget lifts the cap; adding one never raises.
        assertTrue(limitsRaise(limits, limits.copy(budgetMicroUsd = null)))
        assertFalse(limitsRaise(limits.copy(budgetMicroUsd = null), limits))
    }

    @Test
    fun limitsInputKeepsTheComputersBounds() {
        val kinds = listOf("claude")
        assertEquals(limits, parseLimitsInput("3", " 8 ", "2", "5", kinds))
        assertEquals(limits.copy(budgetMicroUsd = 1_250_000), parseLimitsInput("3", "8", "2", "$1.25", kinds))
        assertEquals(limits.copy(budgetMicroUsd = null), parseLimitsInput("3", "8", "2", "  ", kinds))
        assertEquals(limits.copy(budgetMicroUsd = 0), parseLimitsInput("3", "8", "2", "0", kinds))
        listOf(
            listOf("0", "8", "2", ""), listOf("33", "8", "2", ""), listOf("3", "257", "2", ""), listOf("3", "8", "x", ""),
            listOf("3", "8", "2", "-1"), listOf("3", "8", "2", "0.0000001"), listOf("3", "8", "2", "abc"),
            listOf("3", "8", "2", "1000000000001"),
        ).forEach { (r, t, d, b) -> assertNull("$r $t $d $b", parseLimitsInput(r, t, d, b, kinds)) }
        assertEquals("5", budgetField(5_000_000))
        assertEquals("1.25", budgetField(1_250_000))
        assertEquals("", budgetField(null))
    }

    @Test
    fun elapsedRunsFromStartToLastChangeOnceEnded() {
        val running = task().copy(startedAt = 1_000, updatedAt = 5_000)
        assertEquals(9_000L, agentTaskElapsedMs(running, now = 10_000))
        assertEquals(4_000L, agentTaskElapsedMs(running.copy(state = AgentTaskState.DONE), now = 10_000))
        assertNull(agentTaskElapsedMs(task().copy(startedAt = null), now = 10_000))
        assertEquals("45s", elapsedText(45_000))
        assertEquals("12m", elapsedText(12 * 60_000L))
        assertEquals("3h 5m", elapsedText((3 * 3_600 + 5 * 60) * 1_000L))
        assertEquals("2d 1h", elapsedText((2 * 86_400 + 3_600) * 1_000L))
    }

    @Test
    fun messagesAreCutInCharactersNotHalfASurrogatePair() {
        assertEquals("ab", "abc".takeCodePoints(2))
        assertEquals("a😀", "a😀b".takeCodePoints(2))
        assertEquals("ok", "ok".takeCodePoints(MAX_MESSAGE_CHARS))
    }

    @Test
    fun refusalCodesAndThePausedReasonHaveText() {
        assertEquals(R.string.agent_tasks_err_limits_changed, agentTaskErrorRes("limits_changed"))
        assertEquals(R.string.agent_tasks_err_kinds_on_computer, agentTaskErrorRes("kinds_on_computer"))
        assertEquals(R.string.agent_tasks_err_window_busy, agentTaskErrorRes("window_busy"))
        assertNull(agentTaskErrorRes("task_failed"))
        assertNull(agentTaskErrorRes(null))
        assertEquals(R.string.agent_task_reason_paused, agentTaskReasonRes("paused"))
    }
}
