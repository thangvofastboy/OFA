package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WorkStatsTest {
    private val s1 = Server("pc1", "http://10.0.0.1:7878", "t1", alias = "Alpha")
    private val s2 = Server("pc2", "http://10.0.0.2:7878", "t2", alias = "Beta")
    private val s3 = Server("pc3", "http://10.0.0.3:7878", "t3", alias = "Offline")

    private fun agent(pane: String, status: String) = Agent(pane, "w1", pane, null, status, false)

    private fun issue(priority: Int, stateType: String) = LinearIssue(
        id = "i-$priority-$stateType",
        identifier = "ENG-$priority",
        title = "Task",
        description = null,
        priority = priority,
        state = LinearWorkflowState("s1", stateType, stateType, null, 0.0),
        assigneeName = null,
        creatorName = null,
        labels = emptyList(),
        url = null,
        updatedAt = null,
        teamId = "t1",
        teamKey = "ENG",
    )

    @Test
    fun agentMixAndFlowCountStatusesProperly() {
        val mix = agentMix(listOf("working", "working", "blocked", "done", "idle", "unknown"))
        assertEquals(AgentMix(working = 2, blocked = 1, done = 1, idle = 2), mix)
        assertEquals(6, mix.total)
        assertEquals(
            listOf(
                StageCount(FlowStage.Queued, 3),
                StageCount(FlowStage.Running, 2),
                StageCount(FlowStage.Blocked, 1),
                StageCount(FlowStage.Done, 1),
            ),
            agentFlow(mix, waiting = 3),
        )
        assertEquals(50, percentOf(2, 4))
        assertEquals(0, percentOf(0, 0))
    }

    @Test
    fun donutSweepsHandlesEmptySingleAndMultiSegmentRings() {
        assertEquals(listOf(null, null), donutSweeps(listOf(0, 0)))

        val single = donutSweeps(listOf(0, 5, 0), gap = 4f)
        assertNull(single[0])
        assertNull(single[2])
        assertEquals(-90f, single[1]!!.first, 0.01f)
        assertEquals(360f, single[1]!!.second, 0.01f)

        val multi = donutSweeps(listOf(1, 3), gap = 4f)
        assertNotNull(multi[0])
        assertNotNull(multi[1])
        assertEquals(352f, multi[0]!!.second + multi[1]!!.second, 0.01f)
    }

    @Test
    fun openByPriorityAndLinearFlowFilterCompletedAndCanceled() {
        val issues = listOf(
            issue(1, "started"),
            issue(1, "unstarted"),
            issue(2, "backlog"),
            issue(3, "completed"),
            issue(4, "canceled"),
        )
        val counts = openByPriority(issues)
        assertEquals(0, counts[0])
        assertEquals(2, counts[1])
        assertEquals(1, counts[2])
        assertEquals(0, counts[3])
        assertEquals(0, counts[4])

        val progress = summarizeLinearIssues(issues)
        assertEquals(
            listOf(
                LinearFlowStage.Backlog to 1,
                LinearFlowStage.Todo to 1,
                LinearFlowStage.InProgress to 1,
                LinearFlowStage.Done to 1,
            ),
            linearFlow(progress),
        )
    }

    @Test
    fun leastLoadedPrefersFewerBusyAgentsThenLowerCpu() {
        val heavy = MachineTelemetry(
            server = s1,
            link = MachineLink.Online,
            health = Health(cpu = 12.0, memoryUsed = null, memoryTotal = null, diskPercent = null),
            agents = Agents(emptyList(), listOf(agent("p1", "working"), agent("p2", "blocked"))),
        )
        val light = MachineTelemetry(
            server = s2,
            link = MachineLink.Online,
            health = Health(cpu = 55.0, memoryUsed = null, memoryTotal = null, diskPercent = null),
            agents = Agents(emptyList(), listOf(agent("p3", "done"))),
        )
        val down = MachineTelemetry(server = s3, link = MachineLink.Offline)
        assertEquals(s2.origin, leastLoaded(listOf(heavy, down, light))?.server?.origin)
        assertNull(leastLoaded(listOf(down)))
    }

    @Test
    fun buildTaskPromptAppendsTemplateApproachWhenChosen() {
        val plain = buildTaskPrompt("Fix auth", "Check token", null)
        assertEquals("Task: Fix auth\n\nDetails:\nCheck token", plain)
        val withTmpl = buildTaskPrompt("Fix auth", "", TaskTemplate.FixBug)
        assertTrue(withTmpl.contains("Approach: ${TaskTemplate.FixBug.instruction}"))
    }

    @Test
    fun dispatchTrackerPinsFifoPanesCapsHistoryAndRoundTripsCodec() {
        val r1 = DispatchRecord(1L, s1.origin, "Alpha", "First\tjob", "Claude Code", null, setOf("p0"), 100L)
        val r2 = DispatchRecord(2L, s1.origin, "Alpha", "Second|job\nline2", "Codex", null, setOf("p0"), 200L)
        val pinned = pinPanes(
            listOf(r2, r1),
            mapOf(s1.origin to listOf(agent("p0", "idle"), agent("p1", "working"), agent("p2", "done"))),
        )
        assertEquals("p1", pinned.first { it.id == 1L }.paneId)
        assertEquals("p2", pinned.first { it.id == 2L }.paneId)
        assertEquals(TrackState.Running, trackState(pinned.first { it.id == 1L }, listOf(agent("p1", "working"))))
        assertEquals(TrackState.Done, trackState(pinned.first { it.id == 2L }, listOf(agent("p2", "done"))))

        val encoded = encodeDispatchRecords(pinned) + "\ncorrupt_line\n"
        val decoded = decodeDispatchRecords(encoded)
        assertEquals(pinned, decoded)

        var list = emptyList<DispatchRecord>()
        for (i in 1..25) {
            list = addRecord(list, r1.copy(id = i.toLong(), atMillis = i.toLong()))
        }
        assertEquals(MAX_DISPATCH_RECORDS, list.size)
        assertEquals(25L, list.first().id)
    }

    @Test
    fun detectsHerdr095RuntimesAndComputesBreakdowns() {
        assertEquals(AgentRuntime.Claude, detectAgentRuntime("claude-1", "Refactor"))
        assertEquals(AgentRuntime.Devin, detectAgentRuntime("agent", "running devin"))
        assertEquals(AgentRuntime.Droid, detectAgentRuntime("droid", null))
        assertEquals(AgentRuntime.Hermes, detectAgentRuntime("hermes", "task"))
        assertEquals(AgentRuntime.Qoder, detectAgentRuntime("qodercli", null))
        assertEquals(AgentRuntime.Mastra, detectAgentRuntime("mastracode", null))
        assertEquals(AgentRuntime.Pi, detectAgentRuntime("pi agent", null))
        assertEquals(AgentRuntime.Omp, detectAgentRuntime("omp", null))
        // Short command `pi` must not match inside unrelated words like "api".
        assertEquals(null, detectAgentRuntime("api-server", "running api"))

        val agents = listOf(
            Agent("p1", "w1", "claude-1", null, "working", true),
            Agent("p2", "w1", "claude-2", null, "blocked", false),
            Agent("p3", "w2", "hermes", null, "done", false),
            Agent("p4", "w2", "zsh", null, "idle", false),
        )
        val runtimes = runtimeBreakdown(agents, "Other")
        assertEquals("Claude Code", runtimes[0].label)
        assertEquals(2, runtimes[0].count)
        assertEquals(1, runtimes[0].working)
        assertEquals(1, runtimes[0].blocked)
        assertEquals(setOf("Hermes", "Other"), runtimes.drop(1).map { it.label }.toSet())

        val workspaces = listOf(
            Workspace("w1", "alpha", "main", "working", true),
            Workspace("w2", "beta", "dev", "idle", false),
        )
        val tabs = listOf(
            Tab("t1", "w1", 1, "one", "working", true),
            Tab("t2", "w1", 2, "two", "idle", false),
            Tab("t3", "w2", 1, "three", "done", false),
        )
        val wsStats = workspaceBreakdown(workspaces, tabs, agents)
        assertEquals(listOf("alpha", "beta"), wsStats.map { it.label })
        assertEquals(2, wsStats[0].tabs)
        assertEquals(1, wsStats[0].mix.working)
        assertEquals(1, wsStats[0].mix.blocked)
        assertEquals(1, wsStats[1].tabs)
        assertEquals(1, wsStats[1].mix.done)
    }

    @Test
    fun summarizesDispatchesCostPaceGatesPrChecksAndPcUrls() {
        val agentsByOrigin = mapOf(
            "http://a" to listOf(
                Agent("p1", "w1", "c", null, "working", true),
                Agent("p2", "w1", "c", null, "done", false),
            ),
        )
        val records = listOf(
            DispatchRecord(1, "http://a", "A", "t1", "claude", "p1", emptySet(), 1L),
            DispatchRecord(2, "http://a", "A", "t2", "claude", "p2", emptySet(), 2L),
            DispatchRecord(3, "http://a", "A", "t3", "claude", null, emptySet(), 3L),
        )
        val ds = summarizeDispatches(records, agentsByOrigin)
        assertEquals(DispatchSummary(total = 3, running = 1, blocked = 0, done = 1, sent = 1, idle = 0), ds)

        val pace = costPace(CostSummary(true, "$2.00", "$10.00", "1k", "5k", 2_000_000L, 10_000_000L), dayOfMonth = 10)
        assertEquals(1_000_000L, pace.dailyAvgMicro)
        assertEquals(20, pace.todaySharePct)
        assertEquals(200, pace.paceRatioPct)

        val zeroPace = costPace(CostSummary(false, "$0.00", "$0.00", "0", "0", 0L, 0L), dayOfMonth = 0)
        assertEquals(0, zeroPace.todaySharePct)
        assertEquals(0, zeroPace.paceRatioPct)

        val gates = summarizeGates(
            listOf(
                GateRunItem("r1", "main", null, "passed", "ok", "failed", "bad"),
                GateRunItem("r2", "dev", null, "pending", "wait", "passed", "ok"),
            ),
        )
        assertEquals(GateSummary(total = 4, passed = 2, failed = 1, pending = 1), gates)

        val prs = summarizePrChecks(
            listOf(
                PrStackItem("w1", "a", 1, "t1", "open", "b1", "main", null, "", "", 3, 1, 2, ""),
                PrStackItem("w2", "b", 2, "t2", "open", "b2", "b1", 1, "", "", 2, 0, 1, ""),
            ),
        )
        assertEquals(PrCheckSummary(prs = 2, passed = 5, failed = 1, pending = 3), prs)

        assertEquals("http://localhost:3000", normalizePcBrowserUrl("localhost:3000"))
        assertEquals("http://127.0.0.1:8080/api", normalizePcBrowserUrl("127.0.0.1:8080/api"))
        assertEquals("https://example.com", normalizePcBrowserUrl("example.com"))
        assertEquals("https://example.com/a", normalizePcBrowserUrl(" https://example.com/a "))
        assertEquals(null, normalizePcBrowserUrl(""))
        assertEquals(null, normalizePcBrowserUrl("javascript:alert(1)"))
        assertEquals(null, normalizePcBrowserUrl("ftp://files.local"))
        assertEquals(null, normalizePcBrowserUrl("https://bad url.com"))
    }
}
