package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class ConnectionStabilityTest {
    private val server = Server("Workstation", "http://100.64.0.1:7878", "tok")

    @Test
    fun sseReconnectDelayProgressesAndCapsAtEightSeconds() {
        assertEquals(400L, sseReconnectDelayMs(0))
        assertEquals(400L, sseReconnectDelayMs(1))
        assertEquals(1_200L, sseReconnectDelayMs(2))
        assertEquals(2_500L, sseReconnectDelayMs(3))
        assertEquals(5_000L, sseReconnectDelayMs(4))
        assertEquals(8_000L, sseReconnectDelayMs(5))
        assertEquals(8_000L, sseReconnectDelayMs(20))
    }

    @Test
    fun reconcileMachinePollHoldsOnlineOnFirstTransientMissThenMarksOfflineWithCache() {
        val agents = Agents(
            workspaces = listOf(Workspace("w_1", "OFA", "main", "working", focused = true)),
            agents = listOf(Agent("p_1", "w_1", "claude", "Task", "working", focused = true)),
        )
        val online = MachineTelemetry(
            server = server,
            link = MachineLink.Online,
            agents = agents,
            rttMs = 18L,
            cpuHistory = listOf(22f, 25f),
            ramHistory = listOf(50f),
        )
        val freshOffline = MachineTelemetry(server = server, link = MachineLink.Offline)

        // 1st transient miss preserves Online status and resets after subsequent success.
        val (afterFirstMiss, misses1) = reconcileMachinePoll(online, freshOffline, 0)
        assertEquals(MachineLink.Online, afterFirstMiss.link)
        assertEquals(1, misses1)

        val (recovered, recoveredMisses) = reconcileMachinePoll(afterFirstMiss, online, misses1)
        assertEquals(MachineLink.Online, recovered.link)
        assertEquals(0, recoveredMisses)

        // 2nd consecutive miss transitions to Offline while carrying last cached telemetry.
        val (afterSecondMiss, misses2) = reconcileMachinePoll(afterFirstMiss, freshOffline, misses1)
        assertEquals(MachineLink.Offline, afterSecondMiss.link)
        assertEquals(2, misses2)
        assertEquals(agents, afterSecondMiss.agents)
        assertEquals(18L, afterSecondMiss.rttMs)
        assertEquals(listOf(22f, 25f), afterSecondMiss.cpuHistory)

        // 401 Refused surfaces immediately with zero grace delay.
        val refused = MachineTelemetry(server = server, link = MachineLink.Refused)
        val (afterRefused, refusedMisses) = reconcileMachinePoll(online, refused, 0)
        assertEquals(MachineLink.Refused, afterRefused.link)
        assertEquals(0, refusedMisses)
    }

    @Test
    fun chatPollIntervalAdaptsToAgentActivityAndAvailability() {
        assertEquals(CHAT_ACTIVE_POLL_MS, chatPollIntervalMs("working", unavailable = false))
        assertEquals(CHAT_ACTIVE_POLL_MS, chatPollIntervalMs("blocked", unavailable = false))
        assertEquals(CHAT_IDLE_POLL_MS, chatPollIntervalMs("idle", unavailable = false))
        assertEquals(CHAT_IDLE_POLL_MS, chatPollIntervalMs("done", unavailable = false))
        assertEquals(CHAT_IDLE_POLL_MS, chatPollIntervalMs(null, unavailable = false))
        assertEquals(CHAT_UNAVAILABLE_POLL_MS, chatPollIntervalMs("working", unavailable = true))
        assertEquals(CHAT_UNAVAILABLE_POLL_MS, chatPollIntervalMs(null, unavailable = true))
    }
}
