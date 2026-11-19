package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WatcherTest {
    private val a = Server("a", "http://10.0.0.1:8787", "ta")
    private val b = Server("b", "http://10.0.0.2:8787", "tb")
    private val agents = Agents(emptyList(), listOf(Agent("p1", "w1", "claude", null, "blocked", false)))
    private val queue = listOf(Proposal(1, "fix", null, null, ""))
    private val done = Poll.Done(agents, queue)
    private val WALL = 1_700_000_000_000L

    // Tests that do not care about the two clocks run the wall clock a fixed offset ahead.
    private fun Fleet.step(servers: List<Server>, results: Map<Server, Poll>, now: Long) =
        next(servers, results, mono = now, wall = now + WALL)

    private fun Fleet.of(server: Server) = servers.single { it.server.origin == server.origin }

    @Test
    fun newServersAppearDueNowInStoreOrder() {
        val fleet = Fleet().step(listOf(a, b), emptyMap(), now = 100)
        assertEquals(listOf(a, b), fleet.servers.map { it.server })
        assertEquals(listOf(a, b), fleet.due(100))
        assertEquals(emptyList<Server>(), fleet.due(99))
    }

    @Test
    fun outcomesOfSeveralServersAreMerged() {
        val start = Fleet().step(listOf(a, b), emptyMap(), 0)
        val fleet = start.step(listOf(a, b), mapOf(a to done, b to Poll.Unreachable), 1_000)
        assertEquals(agents, fleet.of(a).agents)
        assertEquals(queue, fleet.of(a).queue)
        assertEquals(1_000L + WALL, fleet.of(a).at)
        assertNull(fleet.of(b).agents)
        assertNull(fleet.of(b).at)
        assertEquals(1, fleet.of(b).failures)
    }

    @Test
    fun backoffDoublesPerServerUpToTenMinutes() {
        var fleet = Fleet().step(listOf(a, b), emptyMap(), 0)
        var now = 0L
        val waits = mutableListOf<Long>()
        repeat(8) {
            fleet = fleet.step(listOf(a, b), mapOf(a to Poll.Unreachable, b to done), now)
            waits += fleet.of(a).nextAt - now
            assertEquals(now + WATCH_POLL_MS, fleet.of(b).nextAt)
            assertEquals(0, fleet.of(b).failures)
            now = fleet.of(a).nextAt
        }
        assertEquals(listOf(60_000L, 120_000L, 240_000L, 480_000L, 600_000L, 600_000L, 600_000L, 600_000L), waits)
    }

    @Test
    fun serversNotPolledThisRoundAreCarriedOver() {
        val start = Fleet().step(listOf(a, b), emptyMap(), 0)
        val polled = start.step(listOf(a, b), mapOf(a to Poll.Unreachable, b to done), 0)
        val fleet = polled.step(listOf(a, b), mapOf(b to done), 30_000)
        assertEquals(polled.of(a), fleet.of(a))
        assertEquals(emptyList<Server>(), fleet.due(59_999))
        assertEquals(listOf(a, b), fleet.due(60_000))
    }

    @Test
    fun failureKeepsLastGoodData() {
        val ok = Fleet().step(listOf(a), mapOf(a to done), 1_000)
        val failed = ok.step(listOf(a), mapOf(a to Poll.Rejected(503)), 31_000)
        assertEquals(agents, failed.of(a).agents)
        assertEquals(queue, failed.of(a).queue)
        assertEquals(1_000L + WALL, failed.of(a).at)
        assertEquals(503, failed.of(a).error)
        assertFalse(failed.of(a).refused)
    }

    @Test
    fun successResetsBackoff() {
        var fleet = Fleet().step(listOf(a), emptyMap(), 0)
        repeat(3) { fleet = fleet.step(listOf(a), mapOf(a to Poll.Rejected(500)), 0) }
        assertEquals(3, fleet.of(a).failures)
        fleet = fleet.step(listOf(a), mapOf(a to done), 5_000)
        assertEquals(0, fleet.of(a).failures)
        assertNull(fleet.of(a).error)
        assertEquals(5_000 + WATCH_POLL_MS, fleet.of(a).nextAt)
    }

    @Test
    fun unauthorizedStopsThatServerForGood() {
        val start = Fleet().step(listOf(a, b), emptyMap(), 0)
        var fleet = start.step(listOf(a, b), mapOf(a to Poll.Rejected(401), b to done), 0)
        assertTrue(fleet.of(a).refused)
        assertEquals(401, fleet.of(a).error)
        assertEquals(listOf(b), fleet.due(Long.MAX_VALUE))
        // A late success cannot revive it.
        fleet = fleet.step(listOf(a, b), mapOf(a to done), 1_000)
        assertTrue(fleet.of(a).refused)
        assertEquals(listOf(b), fleet.due(Long.MAX_VALUE))
    }

    @Test
    fun otherRejectionsOnlyBackOff() {
        for (status in listOf(403, 429, 500)) {
            val fleet = Fleet().step(listOf(a), mapOf(a to Poll.Rejected(status)), 0)
            assertFalse(fleet.of(a).refused)
            assertEquals(listOf(a), fleet.due(60_000))
        }
    }

    @Test
    fun renameKeepsRefusalAndBackoff() {
        val refused = Fleet().step(listOf(a, b), mapOf(a to Poll.Rejected(401), b to Poll.Unreachable), 0)
        val renamedA = a.copy(alias = "desk")
        val renamedB = b.copy(alias = "laptop")
        val fleet = refused.step(listOf(renamedA, renamedB), emptyMap(), 0)
        assertEquals(renamedA, fleet.of(a).server)
        assertTrue(fleet.of(a).refused)
        assertEquals(1, fleet.of(b).failures)
        assertEquals(60_000L, fleet.of(b).nextAt)
    }

    @Test
    fun newTokenOnSameOriginStartsFresh() {
        val refused = Fleet().step(listOf(a), mapOf(a to Poll.Rejected(401)), 0)
        val repaired = a.copy(token = "ta2")
        val fleet = refused.step(listOf(repaired), emptyMap(), 500)
        assertFalse(fleet.of(a).refused)
        assertEquals(listOf(repaired), fleet.due(500))
    }

    @Test
    fun lateOutcomeForOldTokenIsIgnored() {
        val repaired = a.copy(token = "ta2")
        val fleet = Fleet().step(listOf(repaired), mapOf(a to Poll.Rejected(401)), 0)
        assertFalse(fleet.of(repaired).refused)
        assertEquals(listOf(repaired), fleet.due(0))
    }

    @Test
    fun serverJoiningAFleetIsDueNowAndOthersKeepTheirState() {
        val backedOff = Fleet().step(listOf(a), mapOf(a to Poll.Unreachable), 0)
        val fleet = backedOff.step(listOf(a, b), emptyMap(), 500)
        assertEquals(backedOff.of(a), fleet.of(a))
        assertEquals(listOf(b), fleet.due(500))
    }

    @Test
    fun removedServersDisappear() {
        val start = Fleet().step(listOf(a, b), mapOf(a to done), 0)
        val fleet = start.step(listOf(b), mapOf(a to done), 0)
        assertEquals(listOf(b), fleet.servers.map { it.server })
    }

    @Test
    fun schedulingUsesMonotonicClockAndAtUsesWallClock() {
        val fleet = Fleet().next(listOf(a), mapOf(a to done), mono = 5_000, wall = 1_000)
        assertEquals(1_000L, fleet.of(a).at)
        assertEquals(5_000 + WATCH_POLL_MS, fleet.of(a).nextAt)
        assertEquals(listOf(a), fleet.due(5_000 + WATCH_POLL_MS))
        assertEquals(5_000 + WATCH_POLL_MS, fleet.nextDue())
    }

    @Test
    fun manyFailuresStayAtTheCap() {
        var fleet = Fleet().step(listOf(a), emptyMap(), 0)
        var now = 0L
        repeat(70) {
            fleet = fleet.step(listOf(a), mapOf(a to Poll.Unreachable), now)
            now = fleet.of(a).nextAt
        }
        assertEquals(70, fleet.of(a).failures)
        val before = now
        fleet = fleet.step(listOf(a), mapOf(a to Poll.Unreachable), before)
        assertEquals(WATCH_MAX_MS, fleet.of(a).nextAt - before)
    }

    @Test
    fun outcomeKeyedByPreRenameServerAppliesToRenamedState() {
        val renamed = a.copy(alias = "desk")
        val start = Fleet().step(listOf(a), emptyMap(), 0)
        val fleet = start.step(listOf(renamed), mapOf(a to done), 0)
        assertEquals(renamed, fleet.of(a).server)
        assertEquals(agents, fleet.of(a).agents)
    }

    @Test
    fun refusedPairingStaysRefusedWhenRemovedAndAddedBack() {
        val refused = Fleet().step(listOf(a, b), mapOf(a to Poll.Rejected(401)), 0)
        val removed = refused.step(listOf(b), emptyMap(), 1_000)
        assertEquals(listOf(b), removed.servers.map { it.server })
        val back = removed.step(listOf(a, b), emptyMap(), 2_000)
        assertTrue(back.of(a).refused)
        assertEquals(listOf(b), back.due(Long.MAX_VALUE))
        // A new pairing is still a new server.
        val repaired = removed.step(listOf(a.copy(token = "ta2"), b), emptyMap(), 2_000)
        assertFalse(repaired.of(a).refused)
    }

    @Test
    fun rememberedRefusalsAreBounded() {
        var fleet = Fleet()
        repeat(40) { i ->
            val s = Server("s$i", "http://10.0.1.$i:8787", "t$i")
            fleet = fleet.step(listOf(s), mapOf(s to Poll.Rejected(401)), 0)
        }
        assertEquals(MAX_REFUSED, fleet.refused.size)
        val newest = Server("s39", "http://10.0.1.39:8787", "t39")
        assertTrue(fleet.step(listOf(newest), emptyMap(), 0).of(newest).refused)
        val oldest = Server("s0", "http://10.0.1.0:8787", "t0")
        assertFalse(fleet.step(listOf(oldest), emptyMap(), 0).of(oldest).refused)
    }

    @Test
    fun nextDueIsEarliestAmongServersNotRefused() {
        assertNull(Fleet().nextDue())
        val fleet = Fleet().step(listOf(a, b), mapOf(a to Poll.Rejected(401), b to Poll.Unreachable), 0)
        assertEquals(60_000L, fleet.nextDue())
        assertNull(Fleet().step(listOf(a), mapOf(a to Poll.Rejected(401)), 0).nextDue())
    }

    @Test
    fun pairingKeyIgnoresAlias() {
        assertEquals(a.key(), a.copy(alias = "desk").key())
        assertTrue(a.key() != a.copy(token = "x").key())
    }

    @Test
    fun refusedListHoldsNoRawToken() {
        val refused = Fleet().step(listOf(a), mapOf(a to Poll.Rejected(401)), 0)
        assertEquals(listOf(a.refusalKey()), refused.refused)
        assertTrue(refused.refused.none { (origin, hash) -> a.token in origin || a.token == hash })
        assertTrue(Regex("[0-9a-f]{64}").matches(a.refusalKey().hash))
        val key: RefusalKey = a.refusalKey()
        assertEquals(a.origin, key.origin)
        val back = refused.step(emptyList(), emptyMap(), 1).step(listOf(a), emptyMap(), 2)
        assertTrue(back.of(a).refused)
    }
}
