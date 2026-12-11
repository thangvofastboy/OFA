package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MonitorTest {
    private val s1 = Server("pc1", "http://100.64.0.1:7878", "tok1", alias = "Workstation")
    private val s2 = Server("pc2", "http://100.64.0.2:7878", "tok2", alias = "BuildBox")

    @Test
    fun healthSupportsExtendedTelemetryWithBackwardCompatibleDefaults() {
        val h = Health(
            cpu = 68.5,
            memoryUsed = 8L shl 30,
            memoryTotal = 32L shl 30,
            diskPercent = 80.0,
            cores = 16,
            load = listOf(1.25, 0.9, 0.45),
            uptimeSec = 93784L,
            diskAvailable = 100L shl 30,
            diskTotal = 500L shl 30,
        )
        assertEquals(68.5, h.cpu!!, 0.01)
        assertEquals(16, h.cores)
        assertEquals(93784L, h.uptimeSec)
        assertEquals(listOf(1.25, 0.9, 0.45), h.load)
        assertEquals(25.0, h.memoryPercent!!, 0.01)
        assertEquals(100L shl 30, h.diskAvailable)
        assertEquals(500L shl 30, h.diskTotal)
    }

    @Test
    fun metricHistoryKeepsLatestBoundedSamples() {
        val hist = MetricHistory(max = 3)
        hist.add(10f)
        hist.add(20f)
        hist.add(150f) // clamped to 100
        hist.add(40f)
        assertEquals(listOf(20f, 100f, 40f), hist.samples())
    }

    @Test
    fun summarizesFleetCountsAndHotMachines() {
        val m1 = MachineTelemetry(
            server = s1,
            link = MachineLink.Online,
            health = Health(cpu = 85.0, memoryUsed = 4, memoryTotal = 16, diskPercent = 40.0),
            overview = Overview(null, null, waiting = 2, null, null, null, true, null, null),
            agents = Agents(
                workspaces = listOf(
                    Workspace("w1", "repo1", null, "working", true),
                    Workspace("w2", "repo2", null, "blocked", false),
                ),
                agents = emptyList(),
            ),
        )
        val m2 = MachineTelemetry(server = s2, link = MachineLink.Offline)
        val summary = summarizeFleet(listOf(m1, m2))
        assertEquals(1, summary.online)
        assertEquals(2, summary.total)
        assertEquals(1, summary.working)
        assertEquals(1, summary.blocked)
        assertEquals(2, summary.waitingProposals)
        assertEquals(1, summary.hotMachines)
    }

    @Test
    fun formatsUptimeAndMemoryCleanly() {
        assertEquals("<1m", formatUptime(30))
        assertEquals("12m", formatUptime(12 * 60))
        assertEquals("3h 15m", formatUptime(3 * 3600 + 15 * 60))
        assertEquals("2d 4h", formatUptime(2 * 86400 + 4 * 3600))
        assertEquals("0 KB", formatMemory(0))
        assertEquals("512 KB", formatMemory(512 * 1024))
        assertEquals("4.5 MB", formatMemory(4 * 1024 * 1024 + 512 * 1024))
        assertEquals("256 MB", formatMemory(256L * 1024 * 1024))
        assertEquals("1.5 GB", formatMemory(1536L * 1024 * 1024))
    }

    @Test
    fun filtersFleetAgentsByQueryStatusAndServer() {
        val entries = listOf(
            FleetAgent(s1, Agent("p1", "w1", "Claude Alpha", "fix bug", "working", false)),
            FleetAgent(s1, Agent("p2", "w1", "Codex Beta", null, "blocked", false)),
            FleetAgent(s2, Agent("p3", "w2", "Claude Gamma", null, "done", false)),
        )
        assertEquals(2, filterFleetAgents(entries, "claude", null, null).size)
        assertEquals(listOf("p2"), filterFleetAgents(entries, "", AgentGroup.Waiting, null).map { it.agent.paneId })
        assertEquals(listOf("p3"), filterFleetAgents(entries, "", null, s2.origin).map { it.agent.paneId })
        assertTrue(filterFleetAgents(entries, "missing", null, null).isEmpty())
        assertFalse(isHot(Health(20.0, 2, 16, 30.0)))
    }
}
