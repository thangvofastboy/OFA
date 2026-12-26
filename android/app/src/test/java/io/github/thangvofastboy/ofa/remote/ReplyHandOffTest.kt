package io.github.thangvofastboy.ofa.remote

import androidx.work.WorkInfo
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class ReplyHandOffTest {
    private val job = ReplyJob(
        action = NoticeAction.REPLY,
        noticeId = FIRST_NOTICE_ID + 5,
        origin = "http://100.101.102.103:8787",
        kind = NoticeKind.BLOCKED.name,
        proposalId = 0,
        paneId = "p1",
        fingerprint = "f00d",
        questionJson = """{"q":["Go?"],"c":[]}""",
        choiceNumber = -1,
        choiceLabel = null,
        text = "yes, go ahead – ünïcode",
        pressedAt = 1_700_000_000_000,
    )
    private val starting = TailnetStatus(phase = TailnetPhase.Starting)

    @Test
    fun onlyANodeNotReadyIsHandedOff() {
        assertTrue(handOff(ActionOutcome.NodeNotReady, starting, nodeActive = true))
        for (outcome in ActionOutcome.entries - ActionOutcome.NodeNotReady) {
            assertFalse("$outcome", handOff(outcome, starting, nodeActive = true))
        }
    }

    @Test
    fun aNodeWaitingForALoginOrSwitchedOffShowsItsResultAtOnce() {
        val login = TailnetStatus(phase = TailnetPhase.NeedsLogin)
        val relogin = TailnetStatus(phase = TailnetPhase.Starting, loginUrl = "https://login")
        assertFalse(handOff(ActionOutcome.NodeNotReady, login, nodeActive = true))
        assertFalse(handOff(ActionOutcome.NodeNotReady, relogin, nodeActive = true))
        assertFalse(handOff(ActionOutcome.NodeNotReady, starting, nodeActive = false))
        assertEquals(ActionOutcome.NodeLogin, shownOutcome(ActionOutcome.NodeNotReady, login))
        assertEquals(ActionOutcome.NodeLogin, shownOutcome(ActionOutcome.NodeNotReady, relogin))
        assertEquals(ActionOutcome.NodeNotReady, shownOutcome(ActionOutcome.NodeNotReady, starting))
        assertEquals(ActionOutcome.Replied, shownOutcome(ActionOutcome.Replied, login))
    }

    @Test
    fun aRunThatFindsItsOwnPressMarkedDoesNotSendAgain() {
        val at = job.pressedAt
        assertEquals(ReplyRun.Act, replyRun(actingSince = null, pressedAt = at, nowMs = at + 1_000))
        assertEquals(ReplyRun.Interrupted, replyRun(actingSince = at, pressedAt = at, nowMs = at + 1_000))
        // An older press's mark left on the same notice does not stop a new press.
        assertEquals(ReplyRun.Act, replyRun(actingSince = at - 60_000, pressedAt = at, nowMs = at + 1_000))
        // Interrupted wins over Expired: both send nothing.
        assertEquals(ReplyRun.Interrupted, replyRun(actingSince = at, pressedAt = at, nowMs = at + REPLY_MAX_AGE_MS + 1))
    }

    @Test
    fun aPressOlderThanThreeMinutesIsNotSent() {
        val at = job.pressedAt
        assertEquals(ReplyRun.Act, replyRun(null, at, at + REPLY_MAX_AGE_MS))
        assertEquals(ReplyRun.Expired, replyRun(null, at, at + REPLY_MAX_AGE_MS + 1))
        assertEquals("the clock moved far back", ReplyRun.Expired, replyRun(null, at, at - REPLY_MAX_AGE_MS - 1))
        assertEquals("a small step back still sends", ReplyRun.Act, replyRun(null, at, at - 5_000))
    }

    @Test
    fun aJobStillSendsUntilItsWorkIsFinished() {
        assertFalse(stillSending(emptyList()))
        assertTrue(stillSending(listOf(WorkInfo.State.ENQUEUED)))
        assertTrue(stillSending(listOf(WorkInfo.State.RUNNING)))
        assertTrue(stillSending(listOf(WorkInfo.State.SUCCEEDED, WorkInfo.State.BLOCKED)))
        assertFalse(stillSending(listOf(WorkInfo.State.SUCCEEDED, WorkInfo.State.FAILED, WorkInfo.State.CANCELLED)))
    }

    @Test
    fun cancellingTheCallerCancelsTheBoundedWork() = runBlocking {
        val started = CompletableDeferred<Unit>()
        val cancelled = CompletableDeferred<Unit>()
        val caller = launch {
            bounded(60_000, { ActionOutcome.TimedOut }) {
                started.complete(Unit)
                try {
                    awaitCancellation()
                } finally {
                    cancelled.complete(Unit)
                }
            }
        }
        started.await()
        caller.cancelAndJoin()
        withTimeout(5_000) { cancelled.await() }
    }

    @Test
    fun aNodeNotReadyIsFoundBareOrWrappedInNotSent() {
        assertTrue(isNodeNotReady(TailnetNotReady("not yet")))
        assertTrue(isNodeNotReady(NotSent(TailnetNotReady("not yet"))))
        assertFalse(isNodeNotReady(NotSent(IOException("refused"))))
        assertFalse(isNodeNotReady(IOException("reset")))
        assertFalse(isNodeNotReady(ApiError(503, null, "busy")))
    }

    @Test
    fun settleTurnsANodeNotReadyIntoItsOwnOutcome() = runBlocking {
        assertEquals(ActionOutcome.NodeNotReady, settle(NoticeAction.REPLY) { throw NotSent(TailnetNotReady("x")) })
        assertEquals(ActionOutcome.NodeNotReady, settle(NoticeAction.APPROVE) { throw TailnetNotReady("x") })
        assertEquals(ActionOutcome.Failed, settle(NoticeAction.REPLY) { throw NotSent(IOException("refused")) })
    }

    @Test
    fun aTimeoutIsNeverHandedOff() = runBlocking {
        // A request may already be on its way: sending it again could answer twice.
        val outcome = bounded(20, { ActionOutcome.TimedOut }) {
            kotlinx.coroutines.delay(5_000)
            ActionOutcome.NodeNotReady
        }
        assertEquals(ActionOutcome.TimedOut, outcome)
        assertFalse(handOff(outcome, starting, nodeActive = true))
        assertFalse(handOff(ActionOutcome.TypedNotSent, starting, nodeActive = true))
    }

    @Test
    fun aPressWaitsForTheNodeOnlyWhenItIsColdAndNeeded() {
        for (action in NoticeAction.entries - NoticeAction.OPEN) {
            assertTrue(pressHandsOff(action, nodeNeeded = true, phase = TailnetPhase.Stopped))
            assertTrue(pressHandsOff(action, nodeNeeded = true, phase = TailnetPhase.Starting))
            assertFalse("a running node acts at once", pressHandsOff(action, true, TailnetPhase.Running))
            assertFalse("a login only the user can do fails at once", pressHandsOff(action, true, TailnetPhase.NeedsLogin))
            assertFalse(pressHandsOff(action, nodeNeeded = false, phase = TailnetPhase.Stopped))
        }
        assertFalse("Open needs no computer", pressHandsOff(NoticeAction.OPEN, true, TailnetPhase.Stopped))
    }

    @Test
    fun theJobRoundTripsThroughItsData() {
        assertEquals(job, ReplyJob.fromMap(job.toMap()))
        val choose = job.copy(action = NoticeAction.CHOOSE, text = null, choiceNumber = 2, choiceLabel = "No", questionJson = null, fingerprint = null)
        assertEquals(choose, ReplyJob.fromMap(choose.toMap()))
        val approve = ReplyJob(NoticeAction.APPROVE, FIRST_NOTICE_ID, "http://h", NoticeKind.TASK.name, 42, null, null, null, -1, null, null, 7)
        assertEquals(approve, ReplyJob.fromMap(approve.toMap()))
    }

    @Test
    fun aBrokenJobReadsAsNothing() {
        assertNull(ReplyJob.fromMap(emptyMap()))
        assertNull(ReplyJob.fromMap(job.toMap() + ("action" to "LAUNCH")))
        assertNull(ReplyJob.fromMap(job.toMap() - "origin"))
        assertNull("no press time, so no age", ReplyJob.fromMap(job.toMap() - "pressed"))
        assertNull("a notice id below the notices' range", ReplyJob.fromMap(job.toMap() + ("notice" to 3)))
    }

    @Test
    fun textOverFourKilobytesIsRefusedAtTheButton() {
        assertFalse(replyTooLong(null))
        assertFalse(replyTooLong("a".repeat(MAX_ANSWER_BYTES)))
        assertTrue(replyTooLong("a".repeat(MAX_ANSWER_BYTES + 1)))
        // Counted in UTF-8 bytes, as the job's data is.
        assertTrue(replyTooLong("é".repeat(MAX_ANSWER_BYTES / 2 + 1)))
    }

    @Test
    fun aPressBudgetCountsFromThePress() {
        val start = 1_000_000_000L
        assertEquals(8_000L, budgetLeft(8_000, start, start))
        assertEquals(7_000L, budgetLeft(8_000, start, start + 1_000_000_000L))
        assertEquals(0L, budgetLeft(8_000, start, start + 9_000_000_000L))
        assertEquals("a clock that went back gives no extra time", 8_000L, budgetLeft(8_000, start, start - 5_000_000_000L))
    }

    @Test
    fun eachNoticeHasItsOwnReplyJob() {
        assertEquals(replyWorkName(job.noticeId), replyWorkName(job.noticeId))
        assertFalse(replyWorkName(job.noticeId) == replyWorkName(job.noticeId + 1))
    }
}
