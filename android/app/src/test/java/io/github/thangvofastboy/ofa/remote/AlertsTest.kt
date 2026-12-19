package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AlertsTest {
    private val a = Server("a", "http://10.0.0.1:8787", "token-aaaa", alias = "desk")
    private val b = Server("b", "http://10.0.0.2:8787", "token-bbbb")
    private val both = mapOf(a.origin to Abilities(approve = true, secretRefused = false), b.origin to Abilities(approve = true, secretRefused = false))

    private fun agent(pane: String, status: String = "blocked") = Agent(pane, "w1", "agent-$pane", "title-$pane", status, false, stateSeq = 1)
    private fun proposal(id: Long) = Proposal(id, "proposal-$id", "reason-$id", null, "")
    private fun done(agents: List<Agent> = emptyList(), queue: List<Proposal> = emptyList()) =
        Poll.Done(Agents(emptyList(), agents), queue)

    private fun fleet(servers: List<Server>, results: Map<Server, Poll>, before: Fleet = Fleet()) =
        before.next(servers, emptyMap(), 0, 0).next(servers, results, 0, 1)

    private fun Fleet.round(
        before: Set<NoticeKey> = emptySet(),
        abilities: Map<String, Abilities> = both,
        locked: Boolean = false,
        sdkBelow31: Boolean = false,
    ) = notices(before, abilities, locked, sdkBelow31)

    @Test
    fun newProposalGetsApproveAndReject() {
        val round = fleet(listOf(a), mapOf(a to done(queue = listOf(proposal(7))))).round()
        val note = round.show.single()
        assertEquals(NoticeKind.PROPOSAL, note.kind)
        assertEquals(listOf(NoticeAction.APPROVE, NoticeAction.REJECT), note.actions)
        assertEquals(7L, note.proposalId)
        assertNull(note.paneId)
        assertEquals("proposal-7", note.title)
        assertEquals("reason-7", note.detail)
        assertEquals(a.origin, note.origin)
        assertNull("one computer: no computer label", note.computer)
        assertTrue("buttons always need an unlocked phone", note.authRequired)
    }

    @Test
    fun newlyBlockedAgentGetsReplyAndOpen() {
        val round = fleet(listOf(a), mapOf(a to done(agents = listOf(agent("p1"), agent("p2", "working"))))).round()
        val note = round.show.single()
        assertEquals(NoticeKind.BLOCKED, note.kind)
        assertEquals(listOf(NoticeAction.REPLY, NoticeAction.OPEN), note.actions)
        assertEquals("p1", note.paneId)
        assertNull(note.proposalId)
        assertEquals("agent-p1", note.title)
    }

    @Test
    fun abilitiesGateApproveAndReply() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")), listOf(proposal(1)))))
        val unknown = f.round(abilities = emptyMap()).show
        assertEquals(listOf(NoticeAction.REJECT), unknown.single { it.kind == NoticeKind.PROPOSAL }.actions)
        assertEquals(listOf(NoticeAction.REPLY, NoticeAction.OPEN), unknown.single { it.kind == NoticeKind.BLOCKED }.actions)
        val off = f.round(abilities = mapOf(a.origin to Abilities(approve = false, secretRefused = true))).show
        assertEquals(listOf(NoticeAction.REJECT), off.single { it.kind == NoticeKind.PROPOSAL }.actions)
        assertEquals(listOf(NoticeAction.OPEN), off.single { it.kind == NoticeKind.BLOCKED }.actions)
    }

    @Test
    fun manyComputersLabelEachAndGroupPerComputer() {
        val f = fleet(listOf(a, b), mapOf(a to done(listOf(agent("p1"))), b to done(listOf(agent("p1")))))
        val round = f.round()
        assertEquals(listOf("desk", "b"), round.show.map { it.computer })
        assertNotEquals(round.show[0].group, round.show[1].group)
        assertNotEquals("same pane on two computers is two notifications", round.show[0].id, round.show[1].id)
    }

    @Test
    fun idsAndGroupsAreStableAcrossRenameAndKind() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("12")), listOf(proposal(12)))))
        val renamed = a.copy(alias = "other")
        val g = fleet(listOf(renamed), mapOf(renamed to done(listOf(agent("12")), listOf(proposal(12)))))
        assertEquals(f.round().show.map { it.id to it.group }, g.round().show.map { it.id to it.group })
        val ids = f.round().show.map { it.id }
        assertEquals("proposal 12 and pane 12 differ", 2, ids.toSet().size)
        assertTrue("clear of the fixed ids", ids.all { it >= FIRST_NOTICE_ID })
    }

    @Test
    fun stillBlockedDoesNotRepeat() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")))))
        val first = f.round()
        val again = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")))), f).round(first.kept)
        assertTrue(again.show.isEmpty())
        assertTrue(again.cancel.isEmpty())
    }

    @Test
    fun failedOrSkippedPollShowsAndCancelsNothing() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")), listOf(proposal(1)))))
        val first = f.round()
        val failed = f.next(listOf(a), mapOf(a to Poll.Unreachable), 0, 2).round(first.kept)
        assertTrue(failed.show.isEmpty())
        assertTrue(failed.cancel.isEmpty())
        val skipped = f.next(listOf(a), emptyMap(), 0, 2).round(first.kept)
        assertTrue(skipped.show.isEmpty())
        assertTrue(skipped.cancel.isEmpty())
    }

    @Test
    fun goneProposalAndUnblockedAgentAreCancelledAndShowAgainWhenBack() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")), listOf(proposal(1)))))
        val first = f.round()
        val gone = f.next(listOf(a), mapOf(a to done(listOf(agent("p1", "working")))), 0, 2)
        val cleared = gone.round(first.kept)
        assertEquals(first.show.map { it.id }.toSet(), cleared.cancel)
        assertTrue(cleared.show.isEmpty())
        val back = gone.next(listOf(a), mapOf(a to done(listOf(agent("p1")))), 0, 3).round(cleared.kept)
        assertEquals(listOf("p1"), back.show.map { it.paneId })
    }

    @Test
    fun removedOrRefusedComputerIsCancelled() {
        val f = fleet(listOf(a, b), mapOf(a to done(listOf(agent("p1"))), b to done(listOf(agent("p2")))))
        val first = f.round()
        val idOf = first.show.associate { it.origin to it.id }
        val removed = f.next(listOf(a), emptyMap(), 0, 2).round(first.kept)
        assertEquals(setOf(idOf[b.origin]), removed.cancel)
        val refused = f.next(listOf(a, b), mapOf(b to Poll.Rejected(401)), 0, 2).round(first.kept)
        assertEquals(setOf(idOf[b.origin]), refused.cancel)
    }

    @Test
    fun cancelNeverHoldsAnIdALiveNoticeUses() {
        // Two pane ids whose notice ids collide, so one leaving must not cancel the other's.
        val seen = HashMap<Int, String>()
        var pair: Pair<String, String>? = null
        var i = 0
        while (pair == null) {
            val pane = "p$i"
            val id = noticeId(NoticeKey(NoticeKind.BLOCKED, a.origin, pane))
            seen.put(id, pane)?.let { pair = it to pane }
            i++
        }
        val (x, y) = checkNotNull(pair)
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent(x), agent(y)))))
        val first = f.round()
        val left = f.next(listOf(a), mapOf(a to done(listOf(agent(y)))), 0, 2).round(first.kept)
        assertTrue(left.cancel.isEmpty())
    }

    @Test
    fun lockedHidesAllTextOnEverySdk() {
        val f = fleet(listOf(a, b), mapOf(a to done(listOf(agent("p1")), listOf(proposal(1)))))
        for (below in listOf(true, false)) {
            val round = f.round(locked = true, sdkBelow31 = below)
            val texts = listOf(round.toString()) + round.show.map { it.extras().toString() }
            for (text in texts) for (label in listOf("agent-p1", "title-p1", "proposal-1", "reason-1", "desk")) {
                assertFalse(text, label in text)
            }
            for (note in round.show) {
                assertNull(note.title)
                assertNull(note.detail)
                assertNull(note.computer)
            }
        }
    }

    @Test
    fun lockedBelowAndroid12HasNoActions() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")), listOf(proposal(1)))))
        val old = f.round(locked = true, sdkBelow31 = true).show
        assertTrue(old.all { it.actions.isEmpty() && !it.authRequired })
        val new = f.round(locked = true, sdkBelow31 = false).show
        assertTrue(new.all { it.actions.isNotEmpty() && it.authRequired })
        val open = f.round(locked = false, sdkBelow31 = true).show
        assertTrue(open.all { it.actions.isNotEmpty() && it.authRequired })
    }

    @Test
    fun onScreenIsCappedAndTheRestStayPending() {
        val many = (1..10).map { agent("p$it") }
        val f = fleet(listOf(a, b), mapOf(a to done(many), b to done(many)))
        val round = f.round()
        assertEquals(MAX_NOTICES_ON_SCREEN, round.show.size)
        assertEquals(MAX_NOTICES_PER_COMPUTER, round.show.count { it.origin == a.origin })
        assertEquals(listOf("p1", "p2", "p3", "p4"), round.show.filter { it.origin == a.origin }.map { it.paneId })
        assertEquals(mapOf(a.origin to 6, b.origin to 6), round.hidden)
        // Nothing frees a slot: nothing new shows, and the rest are still counted.
        val again = fleet(listOf(a, b), mapOf(a to done(many), b to done(many)), f).round(round.kept)
        assertTrue(again.show.isEmpty())
        assertEquals(mapOf(a.origin to 6, b.origin to 6), again.hidden)
    }

    @Test
    fun thirdComputerIsNotStarved() {
        val c = Server("c", "http://10.0.0.3:8787", "token-cccc")
        val many = (1..10).map { agent("p$it") }
        val round = fleet(listOf(a, b, c), mapOf(a to done(many), b to done(many), c to done(many))).round()
        assertEquals(MAX_NOTICES_ON_SCREEN, round.show.size)
        for (server in listOf(a, b, c)) assertTrue(round.show.count { it.origin == server.origin } >= 2)
    }

    @Test
    fun freedSlotShowsAPendingItem() {
        val five = (1..5).map { agent("p$it") }
        val f = fleet(listOf(a), mapOf(a to done(five)))
        val first = f.round()
        assertEquals(mapOf(a.origin to 1), first.hidden)
        val next = f.next(listOf(a), mapOf(a to done(five.drop(1))), 0, 2).round(first.kept)
        assertEquals(setOf(first.show.single { it.paneId == "p1" }.id), next.cancel)
        assertEquals(listOf("p5"), next.show.map { it.paneId })
        assertEquals(emptyMap<String, Int>(), next.hidden)
    }

    @Test
    fun keptItemLateInALongListIsNeitherCancelledNorRepeated() {
        val huge = (1..1000).map { agent("p$it") }
        val f = fleet(listOf(a), mapOf(a to done(huge)))
        val late = NoticeKey(NoticeKind.BLOCKED, a.origin, "p999")
        val round = f.round(before = setOf(late))
        assertTrue(round.cancel.isEmpty())
        assertTrue(round.show.none { it.paneId == "p999" })
        assertTrue(late in round.kept)
    }

    @Test
    fun computerNotPolledYetKeepsItsNotices() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")))))
        val first = f.round()
        // A new pairing on the same origin starts unpolled.
        val repaired = a.copy(token = "token-new")
        val waiting = f.next(listOf(repaired), emptyMap(), 0, 2).round(first.kept)
        assertTrue(waiting.cancel.isEmpty())
        assertEquals(first.kept, waiting.kept)
        val polled = f.next(listOf(repaired), emptyMap(), 0, 2).next(listOf(repaired), mapOf(repaired to done(listOf(agent("p1")))), 0, 3)
        assertTrue(polled.round(waiting.kept).show.isEmpty())
    }

    @Test
    fun renameCarriesAcrossRounds() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")))))
        val first = f.round()
        val renamed = a.copy(alias = "other")
        val next = f.next(listOf(renamed), mapOf(renamed to done(listOf(agent("p1")))), 0, 2).round(first.kept)
        assertTrue(next.show.isEmpty())
        assertTrue(next.cancel.isEmpty())
    }

    @Test
    fun anAgentWithoutAStateSequenceGetsNoReply() {
        // An older desktop sends no state_seq: a reply could land in the agent's next prompt.
        val old = fleet(listOf(a), mapOf(a to done(listOf(agent("p1").copy(stateSeq = null))))).round().show.single()
        assertEquals(listOf(NoticeAction.OPEN), old.actions)
    }

    @Test
    fun fingerprintIsStableAndChangesWithTheAgent() {
        val p1 = agent("p1")
        assertEquals(fingerprint(p1), fingerprint(p1.copy(status = "blocked", focused = true, title = "other")))
        assertNotEquals(fingerprint(p1), fingerprint(p1.copy(label = "else")))
        assertNotEquals(fingerprint(p1), fingerprint(p1.copy(workspaceId = "w2")))
        assertNotEquals(fingerprint(p1), fingerprint(p1.copy(paneId = "p9")))
        assertNotEquals(fingerprint(p1), fingerprint(p1.copy(stateSeq = 2)))
        assertEquals(16, fingerprint(p1).length)
        val note = fleet(listOf(a), mapOf(a to done(listOf(p1)))).round().show.single()
        assertEquals(fingerprint(p1), note.extras()[NotificationContract.EXTRA_FINGERPRINT])
    }

    @Test
    fun keptStateAndTextAreBounded() {
        val huge = (1..1000).map { agent("p$it") }
        val long = Agent("long", "w", "x".repeat(5000), "y".repeat(5000), "blocked", false)
        val round = fleet(listOf(a), mapOf(a to done(listOf(long) + huge))).round()
        assertTrue(round.kept.size <= MAX_NOTICES_ON_SCREEN)
        val note = round.show.first()
        assertTrue(note.title!!.length <= MAX_NOTICE_TEXT)
        assertTrue(note.detail!!.length <= MAX_NOTICE_TEXT)
    }

    @Test
    fun noTokenAnywhere() {
        val f = fleet(listOf(a, b), mapOf(a to done(listOf(agent("p1")), listOf(proposal(1))), b to done(listOf(agent("p2")))))
        val round = f.round()
        val texts = listOf(round.toString(), round.kept.toString()) + round.show.map { it.extras().toString() }
        for (text in texts) for (token in listOf(a.token, b.token)) assertFalse(text, token in text)
    }

    @Test
    fun extrasCarryWhatTheReceiverNeeds() {
        val f = fleet(listOf(a), mapOf(a to done(listOf(agent("p1")), listOf(proposal(9)))))
        val notes = f.round().show
        val p = notes.single { it.kind == NoticeKind.PROPOSAL }.extras()
        assertEquals(a.origin, p[NotificationContract.EXTRA_ORIGIN])
        assertEquals(9L, p[NotificationContract.EXTRA_PROPOSAL_ID])
        assertFalse(NotificationContract.EXTRA_PANE_ID in p)
        val blocked = notes.single { it.kind == NoticeKind.BLOCKED }
        val e = blocked.extras()
        assertEquals("p1", e[NotificationContract.EXTRA_PANE_ID])
        assertEquals(blocked.id, e[NotificationContract.EXTRA_NOTIFICATION_ID])
        val actions = NoticeAction.entries.map { it.intent }
        assertEquals(actions.size, actions.toSet().size)
        assertTrue(actions.all { it.startsWith(NotificationContract.PREFIX) })
    }
}
