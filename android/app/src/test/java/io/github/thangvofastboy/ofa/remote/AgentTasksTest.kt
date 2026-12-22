package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentTasksTest {
    private fun task(id: Long, parent: Long?, state: String = "running") =
        JSONObject("""{"id":$id,"root_id":1,"parent_id":${parent ?: "null"},"title":"t$id","kind":"claude","state":"$state","depth":0}""").toAgentTask()!!

    @Test
    fun parsesListAndLimits() {
        val json = JSONObject(
            """{"truncated":true,"tasks":[{"id":7,"root_id":7,"parent_id":null,"title":"Ship it","kind":"claude","state":"awaiting_approval","reason":"max_running","report":"# Done","report_status":"done","depth":0},{"state":"running"}],
               "defaults":{"kinds":["claude","codex"],"roles":{},"limits":{"max_running":3,"max_total":10,"max_depth":2,"allowed_kinds":["claude"],"budget_micro_usd":5000000}}}""",
        ).toAgentTaskList()
        assertEquals(1, json.tasks.size)
        assertEquals(AgentTaskState.AWAITING_APPROVAL, json.tasks[0].state)
        assertEquals("max_running", json.tasks[0].reason)
        assertEquals(listOf("claude"), json.limits?.allowedKinds)
        assertEquals(5_000_000L, json.limits?.budgetMicroUsd)
        assertEquals(listOf("claude", "codex"), json.kinds)
        assertTrue(json.truncated)
        assertEquals("\$5.00", budgetText(5_000_000))
    }

    @Test
    fun unknownStateDoesNotCrash() {
        val parsed = task(2, null, "teleporting")
        assertEquals(AgentTaskState.UNKNOWN, parsed.state)
        assertEquals("teleporting", parsed.rawState)
        assertNull(agentTaskReasonRes("something_new"))
        assertNull(JSONObject("""{"tasks":[]}""").toAgentTaskList().limits)
    }

    @Test
    fun treeOrdersRootsNewestFirstAndChildrenUnderParents() {
        val rows = agentTaskRows(listOf(task(1, null), task(3, 1), task(2, 1), task(4, 3), task(9, null), task(6, 99)))
        assertEquals(listOf(9L, 6L, 1L, 2L, 3L, 4L), rows.map { it.task.id })
        assertEquals(listOf(0, 0, 0, 1, 1, 2), rows.map { it.level })
    }

    @Test
    fun parentLoopDoesNotRepeatRows() {
        val rows = agentTaskRows(listOf(task(1, 2), task(2, 1)))
        assertTrue(rows.size <= 2)
    }

    @Test
    fun taskApprovalFeedItemBecomesApproveDenyNotice() {
        fun item(kind: String, task: Long?) = RemoteNotice(5, kind, "Task 2 needs your approval", "max_running", null, null, null, null, 1_000_000_000L, task)
        val (_, notices) = remoteEventNotices("o", "pc", false, listOf(item("task_approval", 2)), lastSeenId = 0, locked = false, nowEpochSec = 1_000_000_000L)
        assertEquals(NoticeKind.TASK, notices.single().kind)
        assertEquals(2L, notices.single().proposalId)
        assertEquals(listOf(NoticeAction.APPROVE, NoticeAction.REJECT), notices.single().actions)
        val ended = remoteEventNotices("o", "pc", false, listOf(item("task_ended", 2)), lastSeenId = 0, locked = false, nowEpochSec = 1_000_000_000L).second
        assertEquals(listOf(NoticeAction.OPEN), ended.single().actions)
    }

    @Test
    fun feedParsesTaskId() {
        val (_, items) = JSONObject("""{"seq":1,"items":[{"id":1,"title":"x","kind":"task_ended","task_id":9}]}""").toNotifications()
        assertEquals(9L, items.single().taskId)
    }
}
