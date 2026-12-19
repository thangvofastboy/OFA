package io.github.thangvofastboy.ofa.remote

import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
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
        assertEquals(ActionOutcome.Chosen, outcomeOf(NoticeAction.CHOOSE, null))
        assertEquals(ActionOutcome.ApprovalsOff, outcomeOf(NoticeAction.APPROVE, ApiError(403, "approvals_disabled", "x")))
        assertEquals(ActionOutcome.SecretNeeded, outcomeOf(NoticeAction.REPLY, ApiError(403, "terminal_secret", "x")))
        assertEquals(ActionOutcome.SecretNeeded, outcomeOf(NoticeAction.CHOOSE, ApiError(403, "terminal_secret", "x")))
        assertEquals(ActionOutcome.Unpaired, outcomeOf(NoticeAction.APPROVE, ApiError(401, null, "x")))
        assertEquals(ActionOutcome.Refused, outcomeOf(NoticeAction.APPROVE, ApiError(403, "other", "approvals_disabled")))
        assertEquals(ActionOutcome.Refused, outcomeOf(NoticeAction.REPLY, ApiError(400, "bad_request", "x")))
        assertEquals(ActionOutcome.MovedOn, outcomeOf(NoticeAction.CHOOSE, ApiError(409, "refused", "changed")))
        assertEquals(ActionOutcome.MovedOn, outcomeOf(NoticeAction.REPLY, ApiError(409, "refused", "changed")))
        assertEquals(ActionOutcome.TerminalOff, outcomeOf(NoticeAction.REPLY, ApiError(403, "terminal_disabled", "x")))
        assertEquals(ActionOutcome.TerminalOff, outcomeOf(NoticeAction.CHOOSE, ApiError(403, "terminal_disabled", "x")))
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
        val successes = setOf(ActionOutcome.Approved, ActionOutcome.Rejected, ActionOutcome.Replied, ActionOutcome.Chosen)
        successes.forEach { assertTrue(it.success) }
        ActionOutcome.entries.filter { it !in successes }.forEach { assertFalse(it.name, it.success) }
    }

    @Test
    fun chooseOnValidatesWaitingStateChoiceAndBudget() = runBlocking {
        val question = AgentQuestion(
            question = listOf("Run cargo test?"),
            choices = listOf(
                QuestionChoice(1, "Yes", null, false),
                QuestionChoice(2, "No", null, false),
                QuestionChoice(3, "Type something", null, true),
            ),
            selected = 0,
        )
        val answered = mutableListOf<Triple<AgentQuestion, QuestionChoice, String?>>()
        val ok = chooseOn(
            paneId = "p1",
            fingerprint = print,
            question = question,
            choiceNumber = 2,
            choiceLabel = "No",
            agents = { listOf(waiting) },
            timeLeft = { BUDGET },
            budgetMs = BUDGET,
        ) { q, c, w -> answered += Triple(q, c, w) }
        assertEquals(ActionOutcome.Chosen, ok)
        assertEquals(1, answered.size)
        assertEquals(2, answered[0].second.number)
        assertNull(answered[0].third)

        // Agent moved on or changed stateSeq
        assertEquals(
            ActionOutcome.MovedOn,
            chooseOn("p1", print, question, 1, "Yes", { listOf(waiting.copy(stateSeq = 6)) }, { BUDGET }, BUDGET) { _, _, _ -> },
        )
        // Less than half budget remaining
        assertEquals(
            ActionOutcome.TimedOut,
            chooseOn("p1", print, question, 1, "Yes", { listOf(waiting) }, { BUDGET / 2 - 1 }, BUDGET) { _, _, _ -> },
        )
        // Unknown or text-only choice
        assertEquals(
            ActionOutcome.Gone,
            chooseOn("p1", print, question, 3, "Type something", { listOf(waiting) }, { BUDGET }, BUDGET) { _, _, _ -> },
        )
        assertEquals(
            ActionOutcome.Gone,
            chooseOn("p1", print, question, 9, "Nope", { listOf(waiting) }, { BUDGET }, BUDGET) { _, _, _ -> },
        )
    }

    @Test
    fun resolveQuestionReplyAndReplyOrChooseOnRouteOptionsWordsAndFallback() = runBlocking {
        val longLabel = "Yes and always allow this exact command pattern"
        val question = AgentQuestion(
            question = listOf("Approve?"),
            choices = listOf(
                QuestionChoice(1, "Yes", null, false),
                QuestionChoice(2, longLabel, null, false),
                QuestionChoice(3, "No", null, false),
                QuestionChoice(4, "Type reason", null, true),
            ),
            selected = 0,
        )
        assertEquals(QuestionReplyMatch(question.choices[2], null), resolveQuestionReply(question, "3"))
        assertEquals(QuestionReplyMatch(question.choices[2], null), resolveQuestionReply(question, "3. No"))
        assertEquals(QuestionReplyMatch(question.choices[2], null), resolveQuestionReply(question, "no"))
        val clippedChip = remoteInputChoiceLabel(question.choices[1])
        assertEquals(QuestionReplyMatch(question.choices[1], null), resolveQuestionReply(question, clippedChip))
        assertEquals(QuestionReplyMatch(question.choices[3], "skip tests"), resolveQuestionReply(question, "skip tests"))

        // Routes option match to answer()
        val answered = mutableListOf<Pair<Int, String?>>()
        val typed = mutableListOf<Input>()
        val choseOutcome = replyOrChooseOn(
            paneId = "p1",
            fingerprint = print,
            question = question,
            text = "3. No",
            agents = { listOf(waiting) },
            timeLeft = { BUDGET },
            budgetMs = BUDGET,
            progress = ReplyProgress(),
            answer = { _, c, w -> answered += c.number to w },
            type = { typed += it },
        )
        assertEquals(ActionOutcome.Chosen, choseOutcome)
        assertEquals(listOf(3 to null), answered)
        assertTrue(typed.isEmpty())

        // Routes freeform text to the text choice via answer()
        val wordsOutcome = replyOrChooseOn(
            paneId = "p1",
            fingerprint = print,
            question = question,
            text = "run unit tests only",
            agents = { listOf(waiting) },
            timeLeft = { BUDGET },
            budgetMs = BUDGET,
            progress = ReplyProgress(),
            answer = { _, c, w -> answered += c.number to w },
            type = { typed += it },
        )
        assertEquals(ActionOutcome.Replied, wordsOutcome)
        assertEquals(4 to "run unit tests only", answered.last())

        // Falls back to replyTo() when /prompt route is missing (404 not_found)
        val fallbackTyped = mutableListOf<Input>()
        val fallbackOutcome = replyOrChooseOn(
            paneId = "p1",
            fingerprint = print,
            question = question,
            text = "3",
            agents = { listOf(waiting) },
            timeLeft = { BUDGET },
            budgetMs = BUDGET,
            progress = ReplyProgress(),
            answer = { _, _, _ -> throw ApiError(404, "not_found", "missing") },
            type = { fallbackTyped += it },
        )
        assertEquals(ActionOutcome.Replied, fallbackOutcome)
        assertEquals(listOf(Input.Text("3"), Input.Key("enter")), fallbackTyped)

        // Falls back to replyTo() when question has no text option
        val noTextQ = question.copy(choices = question.choices.take(3))
        val plainTyped = mutableListOf<Input>()
        val plainOutcome = replyOrChooseOn(
            paneId = "p1",
            fingerprint = print,
            question = noTextQ,
            text = "custom command",
            agents = { listOf(waiting) },
            timeLeft = { BUDGET },
            budgetMs = BUDGET,
            progress = ReplyProgress(),
            answer = { _, _, _ -> error("must not call answer") },
            type = { plainTyped += it },
        )
        assertEquals(ActionOutcome.Replied, plainOutcome)
        assertEquals(listOf(Input.Text("custom command"), Input.Key("enter")), plainTyped)
    }

    @Test
    fun sendCommandToTargetsLivePaneAndHandlesFailures() = runBlocking {
        val doneAgent = waiting.copy(status = "done")
        val typed = mutableListOf<Input>()
        val progress = ReplyProgress()
        val ok = sendCommandTo("p1", "git status", { listOf(doneAgent) }, { BUDGET }, BUDGET, progress) { typed += it }
        assertEquals(ActionOutcome.Replied, ok)
        assertEquals(listOf(Input.Text("git status"), Input.Key("enter")), typed)
        assertTrue(progress.typed)

        assertEquals(
            ActionOutcome.MovedOn,
            sendCommandTo("missing", "git status", { listOf(doneAgent) }, { BUDGET }, BUDGET, ReplyProgress()) {},
        )
        assertEquals(
            ActionOutcome.Empty,
            sendCommandTo("p1", "  \n\t ", { listOf(doneAgent) }, { BUDGET }, BUDGET, ReplyProgress()) {},
        )
        assertEquals(
            ActionOutcome.TooLong,
            sendCommandTo("p1", "x".repeat(257), { listOf(doneAgent) }, { BUDGET }, BUDGET, ReplyProgress()) {},
        )
        val dropOutcome = sendCommandTo("p1", "ls", { listOf(doneAgent) }, { BUDGET }, BUDGET, ReplyProgress()) { input ->
            if (input is Input.Key) throw IOException("dropped")
        }
        assertEquals(ActionOutcome.TypedNotSent, dropOutcome)
    }

    @Test
    fun choiceRequestCodesAreDistinctAcrossSlotsAndNoticeId() {
        val id = noticeId(NoticeKey(NoticeKind.BLOCKED, origin, "p1"))
        val slot0 = choiceRequestCode(id, 0)
        val slot1 = choiceRequestCode(id, 1)
        assertNotEquals(id, slot0)
        assertNotEquals(id, slot1)
        assertNotEquals(slot0, slot1)
    }
}
