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
}
