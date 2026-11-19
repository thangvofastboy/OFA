package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SeenTest {
    private val a = Server("a", "http://10.0.0.1:8787", "ta")
    private val b = Server("b", "http://10.0.0.2:8787", "tb")
    private val p1 = Agent("p1", "w1", "claude", null, "blocked", false)
    private val idle = Agent("p2", "w1", "codex", null, "idle", false)

    private fun done(vararg agents: Agent, waiting: Int = 0) =
        Poll.Done(Agents(emptyList(), agents.toList()), List(waiting) { Proposal(it.toLong(), "fix", null, null, "") })

    @Test
    fun firstPollAlertsWhatIsAlreadyBlockedAndWaiting() {
        val (seen, alerts) = emptyMap<Pairing, Seen>().after(listOf(a), mapOf(a to done(p1, idle, waiting = 1)))
        assertEquals(listOf(a to p1), alerts.newlyBlocked)
        assertTrue(alerts.moreWaiting)
        assertEquals(Seen(setOf("p1"), 1), seen[a.key()])
    }

    @Test
    fun anotherComputersPollNeitherRefiresNorClears() {
        val (seen, _) = emptyMap<Pairing, Seen>().after(listOf(a, b), mapOf(a to done(p1, waiting = 2)))
        // B has the same pane id: it is a different agent, so it alerts; A stays as it was.
        val (after, alerts) = seen.after(listOf(a, b), mapOf(b to done(p1)))
        assertEquals(listOf(b to p1), alerts.newlyBlocked)
        assertFalse(alerts.moreWaiting)
        assertEquals(Seen(setOf("p1"), 2), after[a.key()])
        val (_, again) = after.after(listOf(a, b), mapOf(a to done(p1, waiting = 2)))
        assertEquals(emptyList<Pair<Server, Agent>>(), again.newlyBlocked)
        assertFalse(again.moreWaiting)
    }

    @Test
    fun failedPollKeepsWhatWasSeen() {
        val (seen, _) = emptyMap<Pairing, Seen>().after(listOf(a), mapOf(a to done(p1, waiting = 1)))
        val (failed, _) = seen.after(listOf(a), mapOf(a to Poll.Unreachable))
        assertEquals(seen, failed)
        val (back, alerts) = failed.after(listOf(a), mapOf(a to done(p1, waiting = 1)))
        assertEquals(seen, back)
        assertEquals(Alerts(emptyList(), false), alerts)
    }

    @Test
    fun queueThatShrinksThenGrowsAlertsAgain() {
        val (two, _) = emptyMap<Pairing, Seen>().after(listOf(a), mapOf(a to done(waiting = 2)))
        val (one, shrank) = two.after(listOf(a), mapOf(a to done(waiting = 1)))
        assertFalse(shrank.moreWaiting)
        val (_, grew) = one.after(listOf(a), mapOf(a to done(waiting = 2)))
        assertTrue(grew.moreWaiting)
    }

    @Test
    fun removedComputerIsDroppedAndRenameKeepsSeen() {
        val (seen, _) = emptyMap<Pairing, Seen>().after(listOf(a, b), mapOf(a to done(p1), b to done(p1)))
        val renamed = a.copy(alias = "desk")
        val (after, alerts) = seen.after(listOf(renamed), emptyMap())
        assertEquals(setOf(a.key()), after.keys)
        assertEquals(Alerts(emptyList(), false), alerts)
        val (_, again) = after.after(listOf(renamed), mapOf(renamed to done(p1)))
        assertEquals(emptyList<Pair<Server, Agent>>(), again.newlyBlocked)
    }

    @Test
    fun blockedAgentsOfSeveralComputersAreAllNamedWithTheirComputer() {
        val (_, alerts) = emptyMap<Pairing, Seen>().after(listOf(a, b), mapOf(a to done(p1), b to done(p1)))
        assertEquals(listOf(a to p1, b to p1), alerts.newlyBlocked)
        assertEquals("${a.label} · ${p1.label}, ${b.label} · ${p1.label}", alerts.blockedLabels(manyComputers = true))
        assertEquals("${p1.label}, ${p1.label}", alerts.blockedLabels(manyComputers = false))
    }

    @Test
    fun waitingCountsOnlyComputersWhoseLastPollSucceeded() {
        val c = Server("c", "http://10.0.0.3:8787", "tc")
        val start = Fleet().next(listOf(a, b, c), emptyMap(), 0, 0)
        val polled = start.next(listOf(a, b, c), mapOf(a to done(waiting = 2), b to done(waiting = 3), c to done(waiting = 4)), 1, 1)
        val fleet = polled.next(listOf(a, b, c), mapOf(b to Poll.Rejected(500), c to Poll.Rejected(401)), 2, 2)
        assertEquals(2, fleet.waiting())
    }
}
