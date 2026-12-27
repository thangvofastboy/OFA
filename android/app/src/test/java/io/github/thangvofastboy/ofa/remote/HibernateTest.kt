package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HibernateTest {
    private val bools = listOf(false, true)

    @Test
    fun aRunningGraceDelayDecidesForEveryPath() {
        for (login in bools) assertEquals(HibernateStep.Wait, hibernateStep(graceRunning = true, loginPending = login))
        assertEquals(HibernateStep.KeepForLogin, hibernateStep(graceRunning = false, loginPending = true))
        assertEquals(HibernateStep.Hibernate, hibernateStep(graceRunning = false, loginPending = false))
    }

    @Test
    fun theJobCancelsItselfOutsideAHiddenSaverWithAlerts() {
        for (exited in bools) for (visible in bools) for (mode in RunMode.entries) for (alerts in bools) {
            val expected = if (exited || visible || mode != RunMode.Saver || !alerts) JobAction.Cancel else JobAction.Run
            assertEquals(expected, jobAction(exited, visible, mode, alerts, interactive = true, notifyScreenOff = false, serviceRunning = false))
        }
    }

    @Test
    fun theJobSkipsAScreenOffRunUnlessAskedTo() {
        assertEquals(JobAction.Skip, jobAction(false, false, RunMode.Saver, true, interactive = false, notifyScreenOff = false, serviceRunning = false))
        assertEquals(JobAction.Run, jobAction(false, false, RunMode.Saver, true, interactive = false, notifyScreenOff = true, serviceRunning = false))
        assertEquals("cancelling wins over skipping", JobAction.Cancel, jobAction(true, false, RunMode.Saver, true, false, false, serviceRunning = false))
    }

    @Test
    fun theJobSkipsWhileTheMonitorStillRuns() {
        // Enqueued when OFA is hidden, so a kill during the grace delay still leaves it; the monitor polls meanwhile.
        assertEquals(JobAction.Skip, jobAction(false, false, RunMode.Saver, true, interactive = true, notifyScreenOff = true, serviceRunning = true))
        assertEquals(JobAction.Cancel, jobAction(false, true, RunMode.Saver, true, interactive = true, notifyScreenOff = true, serviceRunning = true))
    }

    @Test
    fun anAppOpenBetweenPollAndPostBlocksPosting() {
        assertTrue(mayPost(startGeneration = 4, nowGeneration = 4, visible = false))
        assertFalse("opened and hidden again meanwhile", mayPost(4, 5, visible = false))
        assertFalse("open now", mayPost(4, 4, visible = true))
    }

    @Test
    fun onlyANewBlockedOrApprovalNoticeKeepsTheNodeUp() {
        val blocked = NoticeKey(NoticeKind.BLOCKED, "o", "p1")
        val proposal = NoticeKey(NoticeKind.PROPOSAL, "o", "7")
        val task = NoticeKey(NoticeKind.TASK, "o", "3")
        val event = NoticeKey(NoticeKind.EVENT, "o", "e")
        val ended = NoticeKey(NoticeKind.TASK_ENDED, "o", "4")
        assertTrue(postedActionable(emptySet(), setOf(blocked)))
        assertTrue(postedActionable(setOf(blocked), setOf(blocked, proposal)))
        assertTrue(postedActionable(emptySet(), setOf(task)))
        assertFalse("already on screen", postedActionable(setOf(blocked), setOf(blocked)))
        assertFalse(postedActionable(emptySet(), setOf(event, ended)))
        assertFalse(postedActionable(setOf(blocked), emptySet()))
        assertTrue(keepsForAnswer(RunMode.Balanced, emptySet(), setOf(blocked)))
        assertFalse(keepsForAnswer(RunMode.Balanced, setOf(blocked), setOf(blocked)))
        assertFalse(keepsForAnswer(RunMode.Performance, emptySet(), setOf(blocked)))
        assertFalse("the Saver job keeps its own", keepsForAnswer(RunMode.Saver, emptySet(), setOf(blocked)))
    }

    @Test
    fun theJobUsesTheNodeOnlyWhenNeededAndNoLoginIsOpen() {
        assertTrue(jobUsesNode(anyNeedsNode = true, loginBlocked = false))
        assertFalse("an expired key: no new login every run", jobUsesNode(anyNeedsNode = true, loginBlocked = true))
        assertFalse(jobUsesNode(anyNeedsNode = false, loginBlocked = false))
        assertTrue(loginBlocked(TailnetStatus(TailnetPhase.NeedsLogin), reloginNoticed = false))
        assertTrue(loginBlocked(TailnetStatus(TailnetPhase.Running, loginUrl = "https://login"), reloginNoticed = false))
        assertTrue("a fresh process remembers the expired key", loginBlocked(TailnetStatus(), reloginNoticed = true))
        assertFalse(loginBlocked(TailnetStatus(), reloginNoticed = false))
    }

    @Test
    fun aComputerIsPolledUnlessItNeedsANodeThatIsNotReady() {
        assertTrue(jobPolls(needsNode = false, nodeReady = false))
        assertTrue(jobPolls(needsNode = true, nodeReady = true))
        assertFalse(jobPolls(needsNode = true, nodeReady = false))
    }

    @Test
    fun theServiceSparesOnlyTheNoticesItStillTracks() {
        val kept = setOf(NoticeKey(NoticeKind.BLOCKED, "o", "p1"))
        val spared = sparedNoticeIds(kept, shownMore = setOf("o"))
        assertEquals(setOf(noticeId(kept.single()), moreId("o")), spared)
        assertEquals(emptySet<Int>(), sparedNoticeIds(emptySet(), emptySet()))
    }
}
