package io.github.thangvofastboy.ofa.remote

import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private const val BUDGET = 8_000L

class NotificationActionsTest {
    private val waiting = Agent("p1", "w1", "claude", "title", "blocked", false, stateSeq = 5)
    private val print = fingerprint(waiting)

    @Test
    fun aReplyIsOneLineOfComposedTextWithoutControls() {
        assertEquals(listOf(Input.Text("yes do it")), replyInputs("yes\ndo\tit"))
        assertEquals(listOf(Input.Text("ok")), replyInputs("  \r\nok\n "))
        assertEquals(listOf(Input.Text("ab")), replyInputs("a\u0000\u001b\u007f\u0085\u009fb"))
        assertEquals(emptyList<Input>(), replyInputs("\u0000\u0007\n\t"))
        // A Vietnamese keyboard sends e + U+0302 + U+0301; the pane gets the one composed letter.
        assertEquals(listOf(Input.Text("ti\u1ebfng")), replyInputs("tie\u0302\u0301ng"))
    }

    @Test
    fun replyLengthCountsCodePoints() {
        assertEquals(1, replyInputs("a".repeat(256)).size)
        assertEquals(2, replyInputs("a".repeat(257)).size)
        // 255 letters then an emoji: 256 code points, 257 UTF-16 units, still one piece.
        assertEquals(1, replyInputs("a".repeat(255) + "\uD83D\uDE42").size)
    }

    @Test
    fun onlyTheSameBlockedAgentInTheSamePaneMayBeTypedInto() {
        assertTrue(stillWaiting(listOf(waiting), "p1", print))
        assertFalse(stillWaiting(emptyList(), "p1", print))
        assertFalse(stillWaiting(listOf(waiting.copy(status = "working")), "p1", print))
        assertFalse(stillWaiting(listOf(waiting.copy(label = "codex")), "p1", print))
        assertFalse(stillWaiting(listOf(waiting.copy(paneId = "p2")), "p1", print))
        assertFalse(stillWaiting(listOf(waiting), null, print))
        assertFalse(stillWaiting(listOf(waiting), "p1", null))
        assertFalse("a new prompt in the same pane", stillWaiting(listOf(waiting.copy(stateSeq = 6)), "p1", print))
    }

    @Test
    fun outcomesMatchStatusAndCodeNotText() {
        assertEquals(ActionOutcome.Approved, outcomeOf(NoticeAction.APPROVE, null))
        assertEquals(ActionOutcome.Rejected, outcomeOf(NoticeAction.REJECT, null))
        assertEquals(ActionOutcome.Replied, outcomeOf(NoticeAction.REPLY, null))
        assertEquals(ActionOutcome.ApprovalsOff, outcomeOf(NoticeAction.APPROVE, ApiError(403, "approvals_disabled", "x")))
        assertEquals(ActionOutcome.SecretNeeded, outcomeOf(NoticeAction.REPLY, ApiError(403, "terminal_secret", "x")))
        assertEquals(ActionOutcome.Unpaired, outcomeOf(NoticeAction.APPROVE, ApiError(401, null, "x")))
        assertEquals(ActionOutcome.Refused, outcomeOf(NoticeAction.APPROVE, ApiError(403, "other", "approvals_disabled")))
        assertEquals(ActionOutcome.Refused, outcomeOf(NoticeAction.REPLY, ApiError(400, "bad_request", "x")))
        assertEquals(ActionOutcome.TerminalOff, outcomeOf(NoticeAction.REPLY, ApiError(403, "terminal_disabled", "x")))
        assertEquals(ActionOutcome.TerminalOff, outcomeOf(NoticeAction.REPLY, ApiError(403, "terminal_network", "x")))
        assertEquals(ActionOutcome.Failed, outcomeOf(NoticeAction.REPLY, IOException("down")))
        assertEquals(setOf(ActionOutcome.SecretNeeded, ActionOutcome.TerminalOff), ActionOutcome.entries.filter { it.refusesReplies }.toSet())
    }

    private class Typed {
        val inputs = mutableListOf<Input>()
        var asked = 0
        val progress = ReplyProgress()
    }

    private fun reply(
        text: String?,
        agents: List<Agent> = listOf(waiting),
        fail: (Input) -> Throwable? = { null },
        left: Long = BUDGET,
        typed: Typed = Typed(),
    ) = runBlocking {
        settle(NoticeAction.REPLY) {
            replyTo("p1", print, text, { typed.asked++; agents }, { left }, BUDGET, typed.progress) { input ->
                fail(input)?.let { throw it }
                typed.inputs += input
            }
        }
    }

    @Test
    fun replyTypesTheTextThenEnter() {
        val typed = Typed()
        assertEquals(ActionOutcome.Replied, reply("yes", typed = typed))
        assertEquals(listOf(Input.Text("yes"), Input.Key("enter")), typed.inputs)
        assertTrue(typed.progress.typed)
    }

    @Test
    fun replyChecksThePaneBeforeTypingAndTypesNothingWhenItMovedOn() {
        val typed = Typed()
        assertEquals(ActionOutcome.MovedOn, reply("yes", agents = listOf(waiting.copy(status = "working")), typed = typed))
        assertEquals(ActionOutcome.MovedOn, reply("yes", agents = listOf(waiting.copy(stateSeq = 6)), typed = typed))
        assertEquals(2, typed.asked)
        assertTrue(typed.inputs.isEmpty())
    }

    @Test
    fun emptyOrOverlongReplySendsNothingAndAsksNothing() {
        val typed = Typed()
        assertEquals(ActionOutcome.Empty, reply("\n\u0000 ", typed = typed))
        assertEquals(ActionOutcome.Empty, reply(null, typed = typed))
        assertEquals(ActionOutcome.TooLong, reply("x".repeat(257), typed = typed))
        assertEquals(0, typed.asked)
        assertTrue(typed.inputs.isEmpty())
    }

    @Test
    fun lessThanHalfTheBudgetLeftAfterTheCheckTypesNothing() {
        val typed = Typed()
        assertEquals(ActionOutcome.TimedOut, reply("yes", left = BUDGET / 2 - 1, typed = typed))
        assertTrue(typed.inputs.isEmpty())
        assertFalse(typed.progress.typed)
    }

    @Test
    fun failureAfterTheTextLandedSaysTypedNotSentAndSendsNoEnter() {
        val typed = Typed()
        val outcome = reply("yes", fail = { if (it is Input.Key) IOException("dropped") else null }, typed = typed)
        assertEquals(ActionOutcome.TypedNotSent, outcome)
        assertEquals(listOf(Input.Text("yes")), typed.inputs)
    }

    @Test
    fun aTimeoutAfterTheTextLandedSaysTypedNotSent() = runBlocking {
        val progress = ReplyProgress()
        val outcome = bounded(50, { if (progress.typed) ActionOutcome.TypedNotSent else ActionOutcome.TimedOut }) {
            progress.typed = true
            withContext(Dispatchers.IO) { Thread.sleep(2_000) }
            ActionOutcome.Replied
        }
        assertEquals(ActionOutcome.TypedNotSent, outcome)
    }

    @Test
    fun replyRefusedForWantOfTheSecretSaysSo() {
        assertEquals(ActionOutcome.SecretNeeded, reply("yes", fail = { ApiError(403, "terminal_secret", "x") }))
    }

    @Test
    fun decisionNeedsAProposalId() = runBlocking {
        val calls = mutableListOf<Pair<Long, Boolean>>()
        assertEquals(ActionOutcome.Approved, settle(NoticeAction.APPROVE) { decideOn(NoticeAction.APPROVE, 7) { id, yes -> calls += id to yes } })
        assertEquals(ActionOutcome.Rejected, settle(NoticeAction.REJECT) { decideOn(NoticeAction.REJECT, 8) { id, yes -> calls += id to yes } })
        assertEquals(ActionOutcome.Gone, settle(NoticeAction.APPROVE) { decideOn(NoticeAction.APPROVE, null) { id, yes -> calls += id to yes } })
        assertEquals(ActionOutcome.Gone, settle(NoticeAction.APPROVE) { decideOn(NoticeAction.APPROVE, 0) { id, yes -> calls += id to yes } })
        assertEquals(ActionOutcome.Gone, settle(NoticeAction.REJECT) { decideOn(NoticeAction.REJECT, -3) { id, yes -> calls += id to yes } })
        assertEquals(listOf(7L to true, 8L to false), calls)
        val off = settle(NoticeAction.APPROVE) { decideOn(NoticeAction.APPROVE, 9) { _, _ -> throw ApiError(403, "approvals_disabled", "x") } }
        assertEquals(ActionOutcome.ApprovalsOff, off)
    }

    @Test
    fun aBlockedCallEndsInTimedOutWithinTheBudget() = runBlocking {
        val started = System.nanoTime()
        val outcome = bounded(50, { ActionOutcome.TimedOut }) { withContext(Dispatchers.IO) { Thread.sleep(2_000) }; ActionOutcome.Replied }
        assertEquals(ActionOutcome.TimedOut, outcome)
        assertTrue((System.nanoTime() - started) / 1_000_000 < 1_500)
        assertEquals(ActionOutcome.Approved, bounded(5_000, { ActionOutcome.TimedOut }) { ActionOutcome.Approved })
    }

    private val origin = "http://10.9.9.9:8787"

    @Before
    @After
    fun forgetRefusals() {
        ReplyRefusals.clear(origin)
    }

    @Test
    fun refusalsAreRecordedPerOriginUntilCleared() {
        assertFalse(ReplyRefusals.contains(origin))
        ReplyRefusals.add(origin)
        assertTrue(ReplyRefusals.contains(origin))
        assertFalse(ReplyRefusals.contains("http://10.9.9.8:8787"))
        ReplyRefusals.clear(origin)
        assertFalse(ReplyRefusals.contains(origin))
    }

    @Test
    fun onlySuccessDismissesQuickly() {
        listOf(ActionOutcome.Approved, ActionOutcome.Rejected, ActionOutcome.Replied).forEach { assertTrue(it.success) }
        ActionOutcome.entries.filter { it !in setOf(ActionOutcome.Approved, ActionOutcome.Rejected, ActionOutcome.Replied) }
            .forEach { assertFalse(it.name, it.success) }
    }
}
