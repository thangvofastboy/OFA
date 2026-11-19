package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FleetSnapshotTest {
    private val a = Server("a", "http://10.0.0.1:8787", "secret-token-a", alias = "desk\twith\ttabs\nand % signs")
    private val b = Server("b", "http://10.0.0.2:8787", "secret-token-b")
    private fun agent(name: String, status: String) = Agent("p-$name", "w1", name, "title-$name", status, false)
    private val agents = Agents(
        emptyList(),
        listOf(agent("alpha", "working"), agent("beta", "working"), agent("gamma", "blocked"), agent("delta", "done"), agent("eps", "idle")),
    )
    private val done = Poll.Done(agents, listOf(Proposal(1, "fix-label", "why", null, "")))

    private fun fleet(): Fleet {
        val start = Fleet().next(listOf(a, b), emptyMap(), mono = 0, wall = 1_000)
        return start.next(listOf(a, b), mapOf(a to done, b to Poll.Rejected(401)), mono = 0, wall = 125_000)
    }

    @Test
    fun roundTripKeepsCountsAliasRefusalsAndSavedAt() {
        val snapshot = decodeFleet(encodeFleet(fleet(), wall = 3_000))
        assertEquals(3_000L, snapshot.savedAt)
        assertEquals(
            listOf(
                ComputerSnapshot(a.origin, a.alias, working = 2, blocked = 1, done = 1, queue = 1, at = 120_000),
                ComputerSnapshot(b.origin, null, working = 0, blocked = 0, done = 0, queue = 0, at = null),
            ),
            snapshot.computers,
        )
        assertEquals(listOf(b.refusalKey()), snapshot.refused)
        assertEquals(snapshot, decodeFleet(snapshot.encode()))
    }

    @Test
    fun corruptOrOldInputDecodesEmpty() {
        val good = encodeFleet(fleet(), 3_000)
        val inputs = listOf(
            null,
            "",
            "garbage",
            "ofa-fleet 0\nsaved\t1",
            good.replaceFirst("ofa-fleet 1", "ofa-fleet 9"),
            good + "\ncomputer\tonly-origin",
            good + "\ncomputer\thttp://x\t\tNaN\t0\t0\t0\t-",
            good + "\ncomputer\thttp://x\t\t-1\t0\t0\t0\t-",
            good + "\nrefused\thttp://x\tnot-a-hash",
            good + "\nunknown\tline",
            good + "\ncomputer\thttp://x\t%zz\t0\t0\t0\t0\t-",
            good.take(good.length / 2),
            "x".repeat(MAX_SNAPSHOT_CHARS + 1),
        )
        for (input in inputs) assertEquals(input, FleetSnapshot(), decodeFleet(input))
    }

    @Test
    fun outputHoldsNoTokenNorAgentText() {
        val text = encodeFleet(fleet(), 3_000)
        for (secret in listOf(a.token, b.token, "alpha", "gamma", "title-", "p-", "fix-label", "why")) {
            assertFalse(secret, secret in text)
        }
    }

    @Test
    fun refusalSurvivesRestart() {
        val restored = decodeFleet(encodeFleet(fleet(), 3_000)).restore()
        assertTrue(restored.servers.isEmpty())
        val fleet = restored.next(listOf(a, b), emptyMap(), mono = 0, wall = 4_000)
        assertTrue(fleet.servers.single { it.server == b }.refused)
        assertEquals(listOf(a), fleet.due(Long.MAX_VALUE))
        // A new pairing on that computer is a new token: it is polled again.
        val repaired = b.copy(token = "new")
        assertEquals(listOf(a, repaired), restored.next(listOf(a, repaired), emptyMap(), 0, 4_000).due(0))
    }

    @Test
    fun removedComputersDropOutOnRestore() {
        val restored = decodeFleet(encodeFleet(fleet(), 3_000)).restore()
        val fleet = restored.next(listOf(a), emptyMap(), 0, 4_000)
        assertEquals(listOf(a), fleet.servers.map { it.server })
        assertEquals(listOf(a.origin), decodeFleet(encodeFleet(fleet, 5_000)).computers.map { it.origin })
    }

    @Test
    fun sizeIsBounded() {
        val servers = (0 until 100).map { Server("s$it", "http://10.0.1.$it:8787", "t$it", alias = "x".repeat(MAX_ALIAS)) }
        val fleet = Fleet().next(servers, servers.associateWith { Poll.Rejected(401) }, 0, 1)
        val text = encodeFleet(fleet, 2)
        assertTrue(text.length <= MAX_SNAPSHOT_CHARS)
        val snapshot = decodeFleet(text)
        assertEquals(MAX_SNAPSHOT_COMPUTERS, snapshot.computers.size)
        assertEquals(MAX_REFUSED, snapshot.refused.size)
    }

    @Test
    fun sameContentIgnoresSavedAt() {
        val one = fleet().snapshot(3_000)
        assertTrue(one.sameContent(fleet().snapshot(9_000)))
        assertFalse(one.sameContent(FleetSnapshot()))
        assertNull(FleetSnapshot().savedAt)
    }

    @Test
    fun restartKeepsLastCountsUntilAGoodPoll() {
        val saved = decodeFleet(encodeFleet(fleet(), 3_000))
        val renamed = a.copy(alias = "renamed")
        val restarted = saved.restore().next(listOf(renamed, b), emptyMap(), 0, 4_000)
        val idle = restarted.snapshot(5_000, saved)
        assertEquals(saved.computers[0].copy(alias = "renamed"), idle.computers[0])
        assertEquals(120_000L, idle.computers[0].at)

        val failed = restarted.next(listOf(a, b), mapOf(a to Poll.Unreachable), 0, 6_000).snapshot(7_000, saved)
        assertEquals(saved.computers[0], failed.computers[0])
        val busy = restarted.next(listOf(a, b), mapOf(a to Poll.Rejected(503)), 0, 6_000).snapshot(7_000, saved)
        assertEquals(saved.computers[0], busy.computers[0])

        val fresh = Poll.Done(Agents(emptyList(), emptyList()), emptyList())
        val polled = restarted.next(listOf(a, b), mapOf(a to fresh), 0, 185_000).snapshot(190_000, saved)
        assertEquals(ComputerSnapshot(a.origin, a.alias, 0, 0, 0, 0, at = 180_000), polled.computers[0])
    }

    @Test
    fun restartWithNothingNewWritesNothing() {
        val saved = decodeFleet(encodeFleet(fleet(), 3_000))
        val restarted = saved.restore().next(listOf(a, b), emptyMap(), 0, 4_000)
        assertTrue(restarted.snapshot(5_000, saved).sameContent(saved))
    }

    @Test
    fun removedComputerIsNotCarriedFromPreviousSnapshot() {
        val saved = decodeFleet(encodeFleet(fleet(), 3_000))
        val restarted = saved.restore().next(listOf(b), emptyMap(), 0, 4_000)
        assertEquals(listOf(b.origin), restarted.snapshot(5_000, saved).computers.map { it.origin })
    }

    @Test
    fun snapshotRoundsAtToTheMinuteButStateKeepsItExact() {
        val fleet = fleet()
        assertEquals(125_000L, fleet.servers.first().at)
        assertEquals(120_000L, fleet.snapshot(130_000).computers.first().at)
        // A later good poll within the same minute changes nothing to write.
        val again = fleet.next(listOf(a, b), mapOf(a to done), 30_000, 170_000)
        assertTrue(again.snapshot(171_000).sameContent(fleet.snapshot(130_000)))
    }

    @Test
    fun overlongOriginIsLeftOutWhileRefusalsStay() {
        val long = Server("long", "http://" + "h".repeat(500) + ":8787", "tl")
        val fleet = Fleet().next(listOf(long, b), mapOf(b to Poll.Rejected(401)), 0, 1)
        val snapshot = decodeFleet(encodeFleet(fleet, 2))
        assertEquals(listOf(b.origin), snapshot.computers.map { it.origin })
        assertEquals(listOf(b.refusalKey()), snapshot.refused)
    }

    @Test
    fun tooManyComputerLinesDecodeEmpty() {
        val lines = (0..MAX_SNAPSHOT_COMPUTERS).map { "computer\thttp://10.0.2.$it\t\t0\t0\t0\t0\t-" }
        val text = (listOf("ofa-fleet 1", "saved\t1") + lines).joinToString("\n")
        assertEquals(FleetSnapshot(), decodeFleet(text))
        assertEquals(MAX_SNAPSHOT_COMPUTERS, decodeFleet((listOf("ofa-fleet 1", "saved\t1") + lines.drop(1)).joinToString("\n")).computers.size)
    }

    @Test
    fun truncatedEscapeDecodesEmpty() {
        val text = "ofa-fleet 1\nsaved\t1\ncomputer\thttp://x\tdesk%0\t0\t0\t0\t0\t-"
        assertEquals(FleetSnapshot(), decodeFleet(text))
    }

    @Test
    fun encodeLeavesOutRefusalsDecodeWouldReject() {
        val bad = FleetSnapshot(refused = listOf(RefusalKey("http://x", "not-a-hash"), b.refusalKey()), savedAt = 1)
        assertEquals(listOf(b.refusalKey()), decodeFleet(bad.encode()).refused)
    }
}
