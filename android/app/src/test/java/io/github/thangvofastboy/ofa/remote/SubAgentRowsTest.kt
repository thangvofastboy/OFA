package io.github.thangvofastboy.ofa.remote

import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class SubAgentRowsTest {
    private val now = 10_000L

    private fun job(label: String, state: String, ended: Long? = null, started: Long? = null) = ActivityJob(label, state, started, ended)

    private fun agent(hostId: String? = null) = Agent("p1", "w1", "claude", null, "working", focused = true, hostId = hostId)

    @Before
    fun reset() = SubAgentStops.clear()

    @Test
    fun keepsRunningAndRecentlyEndedInTheComputersOrder() {
        val jobs = listOf(
            job("run", "running"),
            job("edge", "done", ended = now - 600),
            job("old", "done", ended = now - 601),
            job("no end", "failed"),
            job("stopped", "stopped", ended = now - 5),
        )
        val (shown, more) = shownSubAgents(jobs, now)
        assertEquals(listOf("run", "edge", "stopped"), shown.map { it.label })
        assertEquals(0, more)
    }

    @Test
    fun capsAtFourIncludingRunningAndCountsTheRest() {
        val jobs = (1..6).map { job("r$it", "running") }
        val (shown, more) = shownSubAgents(jobs, now)
        assertEquals(listOf("r1", "r2", "r3", "r4"), shown.map { it.label })
        assertEquals(2, more)
    }

    @Test
    fun nothingShownForNoJobs() {
        assertEquals(emptyList<ActivityJob>() to 0, shownSubAgents(emptyList(), now))
    }

    @Test
    fun hostGate() {
        val local = HostInfo("a", "here", remote = false, selected = true)
        val ssh = HostInfo("b", "box", remote = true, selected = true)
        val other = HostInfo("c", "there", remote = false, selected = false)
        assertTrue(subAgentsHost(agent(), listOf(ssh)))
        assertTrue(subAgentsHost(agent("a"), emptyList()))
        assertTrue(subAgentsHost(agent("a"), listOf(local, other)))
        assertFalse(subAgentsHost(agent("b"), listOf(ssh)))
        assertFalse(subAgentsHost(agent("c"), listOf(local, other)))
        assertFalse(subAgentsHost(agent("missing"), listOf(local)))
    }

    @Test
    fun stopsOnlyOnRefusals() {
        assertTrue(stopsPolling(ApiError(401, null, "")))
        assertTrue(stopsPolling(ApiError(403, "terminal_secret", "")))
        assertTrue(stopsPolling(ApiError(403, "terminal_network", "")))
        assertTrue(stopsPolling(ApiError(403, null, "")))
        assertTrue(stopsPolling(ApiError(404, null, "")))
        assertFalse(stopsPolling(ApiError(409, "refused", "")))
        assertFalse(stopsPolling(ApiError(503, null, "")))
        assertFalse(stopsPolling(ApiError(504, "unavailable", "")))
        assertFalse(stopsPolling(IOException("offline")))
    }

    @Test
    fun secretRefusalStopsEveryPaneUntilTheSecretChanges() {
        SubAgentStops.stop(ApiError(403, "terminal_secret", ""), "http://pc", "tok", "bad", "p1")
        assertTrue(SubAgentStops.stopped("http://pc", "tok", "bad", "p1"))
        assertTrue(SubAgentStops.stopped("http://pc", "tok", "bad", "p2"))
        assertFalse(SubAgentStops.stopped("http://pc", "tok", "good", "p1"))
        assertFalse(SubAgentStops.stopped("http://other", "tok", "bad", "p1"))
    }

    @Test
    fun rePairingPollsAgain() {
        SubAgentStops.stop(ApiError(401, null, ""), "http://pc", "old", "s", "p1")
        assertTrue(SubAgentStops.stopped("http://pc", "old", "s", "p1"))
        assertFalse(SubAgentStops.stopped("http://pc", "new", "s", "p1"))
        assertFalse(SubAgentStops.stopped("http://pc", null, "s", "p1"))
    }

    @Test
    fun paneRefusalStopsOnlyThatPane() {
        SubAgentStops.stop(ApiError(404, null, ""), "http://pc", "tok", null, "p1")
        assertTrue(SubAgentStops.stopped("http://pc", "tok", null, "p1"))
        assertFalse(SubAgentStops.stopped("http://pc", "tok", null, "p2"))
        assertFalse(SubAgentStops.stopped("http://pc", "tok", "set", "p1"))
    }

    @Test
    fun staysBounded() {
        repeat(200) { SubAgentStops.stop(ApiError(404, null, ""), "http://pc", "tok", null, "p$it") }
        assertTrue(SubAgentStops.paneKeys() <= 64)
        assertTrue(SubAgentStops.stopped("http://pc", "tok", null, "p199"))
    }

    @Test
    fun evictingPanesKeepsSecretRefusals() {
        SubAgentStops.stop(ApiError(403, "terminal_secret", ""), "http://pc", "tok", "bad", "p0")
        repeat(200) { SubAgentStops.stop(ApiError(404, null, ""), "http://pc", "tok", "bad", "p$it") }
        assertTrue(SubAgentStops.stopped("http://pc", "tok", "bad", "p0"))
        assertTrue(SubAgentStops.stopped("http://pc", "tok", "bad", "anything"))
    }

    @Test
    fun elapsed() {
        assertEquals(30L, subAgentElapsedSec(job("r", "running", started = now - 30), now))
        assertEquals(42L, subAgentElapsedSec(job("d", "done", started = 100, ended = 142), now))
        assertNull(subAgentElapsedSec(job("d", "done", started = 100), now))
        assertNull(subAgentElapsedSec(job("r", "running"), now))
    }
}
