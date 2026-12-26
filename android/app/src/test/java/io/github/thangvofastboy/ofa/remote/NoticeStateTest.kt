package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NoticeStateTest {
    private val a = Server("a", "http://10.0.0.1:8787", "token-aaaa")
    private val b = Server("b", "http://10.0.0.2:8787", "token-bbbb")

    private fun question(text: String, selected: Int = 0) =
        AgentQuestion(listOf(text), listOf(QuestionChoice(1, "Yes", null, false), QuestionChoice(2, "No", "why", true)), selected)

    private fun blocked(origin: String, pane: String) = NoticeKey(NoticeKind.BLOCKED, origin, pane)

    private val full = NoticeState(
        kept = setOf(blocked(a.origin, "p1"), NoticeKey(NoticeKind.PROPOSAL, b.origin, "7")),
        shownMore = mapOf(a.origin to 3),
        shownAbilities = mapOf(a.origin to Abilities(approve = null, secretRefused = true), b.origin to Abilities(approve = false, secretRefused = false)),
        shownLocked = true,
        questions = mapOf((a.origin to "p1") to SavedQuestion(stateSeq = null, hash = 42), (b.origin to "p2") to SavedQuestion(9, -5)),
    )

    @Test
    fun roundTripKeepsEveryField() {
        assertEquals(full, decodeNoticeState(full.encode()))
        val unlocked = full.copy(shownLocked = null)
        assertEquals("an unknown lock stays unknown", unlocked, decodeNoticeState(unlocked.encode()))
        assertEquals(NoticeState(), decodeNoticeState(NoticeState().encode()))
    }

    @Test
    fun nothingSavedOrGarbageReadsAsEmpty() {
        assertEquals(NoticeState(), decodeNoticeState(null))
        assertEquals(NoticeState(), decodeNoticeState("not json"))
        assertEquals(NoticeState(), decodeNoticeState("[1,2]"))
    }

    @Test
    fun unknownKindsAndBrokenEntriesAreSkipped() {
        val text = """{"kept":[{"k":"GONE","o":"x","i":"1"},{"k":"BLOCKED","o":"x","i":"p"},{"o":"x"}],"q":[{"o":"x"},{"o":"x","p":"p","h":3}]}"""
        val state = decodeNoticeState(text)
        assertEquals(setOf(blocked("x", "p")), state.kept)
        assertEquals(mapOf(("x" to "p") to SavedQuestion(null, 3)), state.questions)
    }

    @Test
    fun capsHoldOnEncodeAndDecode() {
        val many = NoticeState(
            kept = (1..20).mapTo(LinkedHashSet()) { blocked(a.origin, "p$it") },
            questions = (1..40).associate { (a.origin to "p$it") to SavedQuestion(it.toLong(), it) },
        )
        val back = decodeNoticeState(many.encode())
        assertEquals(MAX_NOTICES_ON_SCREEN, back.kept.size)
        assertEquals(MAX_SAVED_QUESTIONS, back.questions.size)
        assertEquals("the first ones are kept", many.kept.take(MAX_NOTICES_ON_SCREEN).toSet(), back.kept)
        // A file written by hand past the caps is cut on the way in as well.
        val keptJson = (1..20).joinToString(",") { """{"k":"BLOCKED","o":"x","i":"p$it"}""" }
        val questionJson = (1..40).joinToString(",") { """{"o":"x","p":"p$it","h":$it}""" }
        val raw = decodeNoticeState("""{"kept":[$keptJson],"q":[$questionJson]}""")
        assertEquals(MAX_NOTICES_ON_SCREEN, raw.kept.size)
        assertEquals(MAX_SAVED_QUESTIONS, raw.questions.size)
    }

    @Test
    fun onlyNoticesStillOnScreenAreKeptOnLoad() {
        val shown = blocked(a.origin, "p1")
        val gone = NoticeKey(NoticeKind.PROPOSAL, b.origin, "7")
        val state = full.copy(kept = setOf(shown, gone), shownMore = mapOf(a.origin to 3, b.origin to 1))
        // A reboot, a force stop or an update took the others off the screen; the file still lists them.
        val onScreen = state.onScreen(setOf(noticeId(shown), moreId(b.origin), 12345))
        assertEquals(setOf(shown), onScreen.kept)
        assertEquals(mapOf(b.origin to 1), onScreen.shownMore)
        assertEquals("the rest stays", state.questions, onScreen.questions)
        assertEquals(state.shownAbilities, onScreen.shownAbilities)
        assertEquals(NoticeState(), NoticeState().onScreen(emptySet()))
    }

    @Test
    fun hashFollowsWhatCountsAsTheSameQuestion() {
        assertEquals("a highlight move is the same question", questionHash(question("Go?", 0)), questionHash(question("Go?", 1)))
        assertTrue(questionHash(question("Go?")) != questionHash(question("Stop?")))
    }

    @Test
    fun theFileIsNotWatchedByTheService() {
        assertFalse(NOTICE_PREFS in BubbleService.WATCHED_PREFS)
        assertFalse(NOTICE_PREFS == FLEET_PREFS)
    }

    @Test
    fun keptSurvivesANewRoundAndAResolvedQuestionIsCancelled() {
        val key = blocked(a.origin, "p1")
        val saved = FleetRound(NoticeState(kept = setOf(key), shownLocked = false)).state()
        val restored = FleetRound(decodeNoticeState(saved.encode()))
        assertEquals(setOf(key), restored.state().kept)
        // The agent answered while no process ran: it is working now, so its notice goes.
        val agent = Agent("p1", "w1", "agent", "title", "working", false, stateSeq = 1)
        val fleet = Fleet().next(listOf(a), emptyMap(), 0, 0).next(listOf(a), mapOf(a to Poll.Done(Agents(emptyList(), listOf(agent)), emptyList())), 0, 1)
        val round = fleet.notices(before = restored.state().kept, abilities = emptyMap(), locked = false, sdkBelow31 = false)
        assertTrue(noticeId(key) in round.cancel)
        assertTrue(round.kept.isEmpty())
    }

    @Test
    fun aFreshRoundMarksAFirstQuestionMoved() {
        val round = FleetRound()
        assertTrue("today's rule: a first question redraws its notice", round.noteQuestion(a.origin to "p1", 1, question("Go?")))
        assertFalse("the same question again is no move", round.noteQuestion(a.origin to "p1", 1, question("Go?", 1)))
        assertTrue(round.noteQuestion(a.origin to "p1", 1, question("Next?")))
        assertTrue("a question going away counts", round.noteQuestion(a.origin to "p1", 1, null))
        assertFalse(round.noteQuestion(a.origin to "p1", 1, null))
    }

    @Test
    fun anEmptySavedCacheSeedsTheFirstRoundWithoutMoves() {
        val round = FleetRound(NoticeState())
        assertFalse(round.noteQuestion(a.origin to "p1", 1, question("Go?")))
        assertFalse(round.noteQuestion(b.origin to "p1", 1, question("Go?")))
        assertTrue(round.state().questions.containsKey(a.origin to "p1"))
    }

    @Test
    fun seedingEndsPerComputerAtItsFirstGoodPoll() {
        val round = FleetRound(NoticeState())
        assertFalse(round.noteQuestion(a.origin to "p1", 1, question("Go?")))
        round.polled(a.origin, setOf("p1"))
        assertTrue("a's later polls keep today's rule", round.noteQuestion(a.origin to "p2", 1, question("Go?")))
        assertTrue(round.noteQuestion(a.origin to "p1", 1, question("Next?")))
        // b was unreachable in that round: its first good poll is still seeded.
        assertFalse(round.noteQuestion(b.origin to "p1", 1, question("Go?")))
        round.polled(b.origin, setOf("p1"))
        assertTrue(round.noteQuestion(b.origin to "p2", 1, question("Go?")))
    }

    @Test
    fun aKeptBlockedNoticeWithoutASavedQuestionIsRedrawnOnItsFirstRead() {
        val round = FleetRound(NoticeState(kept = setOf(blocked(a.origin, "p1"))))
        assertTrue("its notice gains the choice buttons", round.noteQuestion(a.origin to "p1", 1, question("Go?")))
        assertFalse("a pane with no notice on screen is only filled in", round.noteQuestion(a.origin to "p2", 1, question("Go?")))
    }

    @Test
    fun anUnreadSavedQuestionIsCarriedForward() {
        val key = blocked(a.origin, "p1")
        val first = FleetRound(NoticeState(kept = setOf(key), questions = mapOf((a.origin to "p1") to SavedQuestion(1, questionHash(question("Go?"))))))
        // a was unreachable: nothing read, nothing polled.
        val carried = first.state()
        assertEquals(SavedQuestion(1, questionHash(question("Go?"))), carried.questions[a.origin to "p1"])
        // The next owner sees a new question under the same stateSeq and redraws the notice.
        val next = FleetRound(decodeNoticeState(carried.encode()))
        assertTrue(next.noteQuestion(a.origin to "p1", 1, question("Next?")))
    }

    @Test
    fun aSavedQuestionStaysUntilItsPaneIsReadOrNoLongerBlocked() {
        val hash = questionHash(question("Go?"))
        val round = FleetRound(NoticeState(questions = mapOf((a.origin to "p1") to SavedQuestion(1, hash), (a.origin to "p2") to SavedQuestion(1, hash))))
        // p1's read failed this poll, p2 is no longer blocked.
        round.polled(a.origin, setOf("p1"))
        assertEquals(setOf(a.origin to "p1"), round.state().questions.keys)
        assertTrue("after seeding a saved hash still decides", round.noteQuestion(a.origin to "p1", 1, question("Next?")))
    }

    @Test
    fun theSavedQuestionsAreChosenTheSameWayEachTime() {
        val keptKey = blocked(b.origin, "z")
        val one = FleetRound(NoticeState(kept = setOf(keptKey)))
        val two = FleetRound(NoticeState(kept = setOf(keptKey)))
        val panes = (1..40).map { "p${it.toString().padStart(2, '0')}" }
        panes.forEach { one.noteQuestion(a.origin to it, 1, question(it)) }
        panes.reversed().forEach { two.noteQuestion(a.origin to it, 1, question(it)) }
        one.noteQuestion(b.origin to "z", 1, question("z"))
        two.noteQuestion(b.origin to "z", 1, question("z"))
        assertEquals(one.state(), two.state())
        val keys = one.state().questions.keys.toList()
        assertEquals("the kept pane first", b.origin to "z", keys.first())
        assertEquals(panes.take(MAX_SAVED_QUESTIONS - 1).map { a.origin to it }, keys.drop(1))
    }

    @Test
    fun aSavedQuestionIsComparedByItsHashInTheFirstRound() {
        val saved = NoticeState(
            questions = mapOf(
                (a.origin to "same") to SavedQuestion(1, questionHash(question("Go?"))),
                (a.origin to "changed") to SavedQuestion(1, questionHash(question("Go?"))),
                (a.origin to "gone") to SavedQuestion(1, questionHash(question("Go?"))),
            ),
        )
        val round = FleetRound(saved)
        assertFalse(round.noteQuestion(a.origin to "same", 1, question("Go?", 1)))
        assertTrue(round.noteQuestion(a.origin to "changed", 1, question("Stop?")))
        assertTrue(round.noteQuestion(a.origin to "gone", 1, null))
    }

    @Test
    fun savedQuestionsPutKeptPanesFirstAndStayCapped() {
        val keptKey = blocked(a.origin, "p99")
        val round = FleetRound(NoticeState(kept = setOf(keptKey)))
        (1..99).forEach { round.noteQuestion(a.origin to "p$it", it.toLong(), question("Q$it")) }
        val questions = round.state().questions
        assertEquals(MAX_SAVED_QUESTIONS, questions.size)
        assertEquals(SavedQuestion(99, questionHash(question("Q99"))), questions[a.origin to "p99"])
    }

    @Test
    fun retainOriginsDropsOtherComputersQuestions() {
        val round = FleetRound()
        round.noteQuestion(a.origin to "p1", 1, question("Go?"))
        round.noteQuestion(b.origin to "p1", 1, question("Go?"))
        round.retainOrigins(setOf(a.origin))
        assertEquals(setOf(a.origin to "p1"), round.state().questions.keys)
        assertNull(round.state().questions[b.origin to "p1"])
    }
}
