package io.github.thangvofastboy.ofa.remote

import java.io.IOException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.json.JSONObject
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
        val (shown, more) = shownSubAgents(jobs, now, 4)
        assertEquals(listOf("run", "edge", "stopped"), shown.map { it.label })
        assertEquals(0, more)
    }

    @Test
    fun capsAtFourIncludingRunningAndCountsTheRest() {
        val jobs = (1..6).map { job("r$it", "running") }
        val (shown, more) = shownSubAgents(jobs, now, 4)
        assertEquals(listOf("r1", "r2", "r3", "r4"), shown.map { it.label })
        assertEquals(2, more)
    }

    @Test
    fun nothingShownForNoJobs() {
        assertEquals(emptyList<ActivityJob>() to 0, shownSubAgents(emptyList(), now, 4))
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
    fun stopsOnlyOnAuthRefusals() {
        assertTrue(stopsPolling(ApiError(401, null, "")))
        assertTrue(stopsPolling(ApiError(403, "terminal_secret", "")))
        assertTrue(stopsPolling(ApiError(403, "terminal_network", "")))
        assertTrue(stopsPolling(ApiError(403, null, "")))
        assertFalse(stopsPolling(ApiError(404, null, "")))
        assertFalse(stopsPolling(ApiError(409, "refused", "")))
        assertFalse(stopsPolling(ApiError(503, null, "")))
        assertFalse(stopsPolling(ApiError(504, "unavailable", "")))
        assertFalse(stopsPolling(IOException("offline")))
    }

    @Test
    fun refusalStopsTheServerUntilTheSecretOrTokenChanges() {
        SubAgentStops.stop("http://pc", "tok", "bad")
        assertTrue(SubAgentStops.stopped("http://pc", "tok", "bad"))
        assertFalse(SubAgentStops.stopped("http://pc", "tok", "good"))
        assertFalse(SubAgentStops.stopped("http://pc", "new", "bad"))
        assertFalse(SubAgentStops.stopped("http://pc", null, "bad"))
        assertFalse(SubAgentStops.stopped("http://other", "tok", "bad"))
    }

    private fun claude(pane: String, focused: Boolean = false, hostId: String? = null, kind: String? = "claude") =
        Agent(pane, "w1", "a", null, "idle", focused = focused, hostId = hostId, kind = kind)

    @Test
    fun asksForClaudeAgentsOnTheReadableHostFocusedFirst() {
        val hosts = listOf(HostInfo("a", "here", remote = false, selected = true), HostInfo("b", "box", remote = true, selected = false))
        val agents = listOf(
            claude("p1", hostId = "a"),
            claude("codex", hostId = "a", kind = "codex"),
            claude("old", hostId = "a", kind = null),
            claude("away", hostId = "b"),
            claude("p2", focused = true, hostId = "a"),
            claude("p3", hostId = "a"),
        )
        assertEquals(listOf("p2", "p1", "p3"), subAgentPanes(agents, hosts, all = true))
        assertEquals(listOf("p2"), subAgentPanes(agents, hosts, all = false))
    }

    @Test
    fun asksForAtMostSixteenPanesKeepingTheFocusedOne() {
        val agents = (1..30).map { claude("p$it", focused = it == 30) }
        val panes = subAgentPanes(agents, emptyList(), all = true)
        assertEquals(16, panes.size)
        assertEquals("p30", panes.first())
    }

    @Test
    fun rowsOnlyForAskedPanesAndNeverForASameNamedPaneElsewhere() {
        val hosts = listOf(HostInfo("a", "here", remote = false, selected = true), HostInfo("b", "box", remote = true, selected = false))
        val jobs = mapOf("p1" to listOf(job("r", "running")))
        assertEquals(jobs["p1"], subAgentJobs(claude("p1", hostId = "a"), hosts, listOf("p1"), jobs))
        assertNull(subAgentJobs(claude("p1", hostId = "b"), hosts, listOf("p1"), jobs))
        assertNull(subAgentJobs(claude("p1", hostId = "a"), hosts, emptyList(), jobs))
    }

    @Test
    fun otherAgentsShowTwo() {
        val (shown, more) = shownSubAgents((1..5).map { job("r$it", "running") }, now, 2)
        assertEquals(listOf("r1", "r2"), shown.map { it.label })
        assertEquals(3, more)
    }

    @Test
    fun summaryCountsRunningOfListed() {
        val jobs = listOf(job("run", "running"), job("new", "done", ended = now - 5), job("old", "done", ended = now - 601))
        assertEquals(1 to 2, subAgentsSummary(jobs, now))
        assertEquals(0 to 0, subAgentsSummary(emptyList(), now))
    }

    @Test
    fun parsesTheSubAgentsAnswerAndAgentKind() {
        val answer = JSONObject(
            """{"agents":[{"pane_id":"p1","sub_agents":[{"label":"x","state":"done","started":1,"ended":2}]},{"pane_id":"p2","sub_agents":[]}]}""",
        )
        assertEquals(mapOf("p1" to listOf(ActivityJob("x", "done", 1, 2)), "p2" to emptyList()), answer.toSubAgents())
        val agents = JSONObject("""{"agents":[{"pane_id":"p1","kind":"claude"},{"pane_id":"p2"}]}""").toAgents().agents
        assertEquals(listOf("claude", null), agents.map { it.kind })
    }

    @Test
    fun overlappingPollsSendARefusedSecretOnce() = runBlocking {
        var sent = 0
        List(3) {
            async {
                runCatching {
                    SubAgentStops.guarded<Unit>("http://pc", "tok", "bad") {
                        sent++
                        yield()
                        throw ApiError(403, "terminal_secret", "")
                    }
                }
            }
        }.awaitAll()
        assertEquals(1, sent)
    }

    @Test
    fun elapsed() {
        assertEquals(30L, subAgentElapsedSec(job("r", "running", started = now - 30), now))
        assertEquals(42L, subAgentElapsedSec(job("d", "done", started = 100, ended = 142), now))
        assertNull(subAgentElapsedSec(job("d", "done", started = 100), now))
        assertNull(subAgentElapsedSec(job("r", "running"), now))
    }
}
