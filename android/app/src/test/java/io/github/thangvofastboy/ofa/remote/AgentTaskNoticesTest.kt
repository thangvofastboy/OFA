package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Agent task notices and actions: worded by the phone, filtered by the right toggle, honest outcomes. */
class AgentTaskNoticesTest {
    private val now = 1_000_000_000L

    private fun item(kind: String, task: Long, body: String?) =
        RemoteNotice(5, kind, "Task $task needs your approval", body, null, null, null, null, now, task)

    private fun notices(item: RemoteNotice, secretRefused: Boolean = false, locked: Boolean = false, filter: NotifyFilter = NotifyFilter()) =
        remoteEventNotices("o", "pc", false, listOf(item), lastSeenId = 0, locked = locked, nowEpochSec = now, secretRefused = secretRefused, filter = filter).second

    @Test
    fun taskNoticesCarryTheIdAndWireTextNotTheComputersEnglish() {
        val approval = notices(item("task_approval", 2, "max_total")).single()
        assertEquals(NoticeKind.TASK, approval.kind)
        assertEquals("#2", approval.title)
        assertEquals("max_total", approval.detail)
        val ended = notices(item("task_ended", 3, "failed")).single()
        assertEquals(NoticeKind.TASK_ENDED, ended.kind)
        assertEquals("#3", ended.title)
        assertEquals("failed", ended.detail)
        assertEquals(listOf(NoticeAction.OPEN), ended.actions)
        assertEquals(R.string.agent_task_state_failed, AgentTaskState.parse(ended.detail).labelRes())
        val hidden = notices(item("task_approval", 2, "max_total"), locked = true).single()
        assertNull(hidden.title)
        assertNull(hidden.detail)
    }

    @Test
    fun approvalButtonsAreHiddenWhereTheComputerWantsTheSecret() {
        val refused = notices(item("task_approval", 2, null), secretRefused = true).single()
        assertTrue(refused.actions.isEmpty())
        assertEquals(false, refused.authRequired)
        val offered = notices(item("task_approval", 2, null)).single()
        assertEquals(listOf(NoticeAction.APPROVE, NoticeAction.REJECT), offered.actions)
    }

    @Test
    fun taskApprovalsFollowTheProposalToggleNotCustom() {
        val noCustom = NotifyFilter(custom = false)
        assertEquals(1, notices(item("task_approval", 2, null), filter = noCustom).size)
        assertTrue(notices(item("task_approval", 2, null), filter = NotifyFilter(proposals = false)).isEmpty())
        assertEquals(1, notices(item("task_ended", 2, "done"), filter = noCustom).size)
        assertTrue(notices(item("task_ended", 2, "done"), filter = NotifyFilter(finished = false)).isEmpty())
    }

    @Test
    fun anApprovalThatStillWaitsIsNotShownAsApproved() = runBlocking {
        val denied = mutableListOf<Long>()
        assertEquals(
            ActionOutcome.StillWaiting,
            decideTaskOn(NoticeAction.APPROVE, 7, { AgentTaskState.AWAITING_APPROVAL }, { denied += it }),
        )
        assertEquals(ActionOutcome.Approved, decideTaskOn(NoticeAction.APPROVE, 7, { AgentTaskState.STARTING }, { denied += it }))
        assertEquals(ActionOutcome.Rejected, decideTaskOn(NoticeAction.REJECT, 7, { error("not approve") }, { denied += it }))
        assertEquals(listOf(7L), denied)
        assertEquals(ActionOutcome.Gone, decideTaskOn(NoticeAction.APPROVE, null, { AgentTaskState.STARTING }, { denied += it }))
    }

    @Test
    fun aGoalIsCappedByUtf8BytesWithoutSplittingACharacter() {
        val vietnamese = "Thêm xuất CSV cho báo cáo tháng ".repeat(400)
        val capped = vietnamese.takeUtf8Bytes(MAX_GOAL_BYTES)
        assertTrue(capped.toByteArray(Charsets.UTF_8).size <= MAX_GOAL_BYTES)
        assertTrue(vietnamese.startsWith(capped))
        assertEquals("ab", "ab\uD83D\uDE00".takeUtf8Bytes(5))
        assertEquals("ab\uD83D\uDE00", "ab\uD83D\uDE00".takeUtf8Bytes(6))
        assertEquals("short", "short".takeUtf8Bytes(MAX_GOAL_BYTES))
    }
}
