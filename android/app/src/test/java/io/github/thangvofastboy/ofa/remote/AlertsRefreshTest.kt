package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AlertsRefreshTest {
    private val a = Server("a", "http://10.0.0.1:8787", "token-aaaa")
    private val b = Server("b", "http://10.0.0.2:8787", "token-bbbb")
    private val open = mapOf(a.origin to Abilities(true, false), b.origin to Abilities(true, false))
    private val blocked = Agent("p1", "w1", "agent-p1", "title-p1", "blocked", false, stateSeq = 1)

    private val fleet = Fleet().next(listOf(a, b), emptyMap(), 0, 0).next(
        listOf(a, b),
        mapOf(a to Poll.Done(Agents(emptyList(), listOf(blocked)), listOf(Proposal(7, "fix", null, null, ""))), b to Poll.Unreachable),
        0,
        1,
    )

    @Test
    fun refreshRedrawsKeptKeysWithTheNewLockKeepingTheirIds() {
        val first = fleet.notices(emptySet(), open, locked = false, sdkBelow31 = false)
        val again = fleet.notices(first.kept, open, locked = true, sdkBelow31 = false, refresh = first.kept)
        assertEquals(first.show.map { it.id }.toSet(), again.show.map { it.id }.toSet())
        assertEquals(first.kept, again.kept)
        assertEquals(emptySet<Int>(), again.cancel)
        again.show.forEach {
            assertNull(it.title)
            assertNull(it.detail)
        }
    }

    @Test
    fun withoutRefreshKeptKeysAreNotDrawnAgain() {
        val first = fleet.notices(emptySet(), open, locked = false, sdkBelow31 = false)
        val again = fleet.notices(first.kept, open, locked = true, sdkBelow31 = false)
        assertEquals(emptyList<Notice>(), again.show)
    }

    @Test
    fun refreshDrawsOnlyTheKeysGivenAndOnlyLiveOnes() {
        val first = fleet.notices(emptySet(), open, locked = false, sdkBelow31 = false)
        val proposal = first.kept.single { it.kind == NoticeKind.PROPOSAL }
        val gone = NoticeKey(NoticeKind.BLOCKED, a.origin, "p9")
        val again = fleet.notices(first.kept, mapOf(a.origin to Abilities(false, false)), false, false, refresh = setOf(proposal, gone))
        assertEquals(listOf(noticeId(proposal)), again.show.map { it.id })
        assertEquals(listOf(NoticeAction.REJECT), again.show.single().actions)
    }
}
