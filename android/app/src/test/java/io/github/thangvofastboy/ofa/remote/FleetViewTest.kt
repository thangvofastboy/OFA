package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FleetViewTest {
    private val a = Server("a", "http://a:1", "ta", alias = "Alpha")
    private val b = Server("b", "http://b:1", "tb")
    private val c = Server("c", "http://c:1", "tc")

    private fun agent(pane: String, status: String) = Agent(pane, "w", pane, null, status, false)

    @Test
    fun groupsMergeAcrossComputersWaitingFirstKeepingStoreOrder() {
        val view = mergeAgents(
            listOf(
                ComputerAgents.Listed(a, listOf(agent("a1", "done"), agent("a2", "working"))),
                ComputerAgents.Listed(b, listOf(agent("b1", "blocked"), agent("b2", "working"), agent("b3", "weird"))),
            ),
        )
        assertEquals(listOf(AgentGroup.Waiting, AgentGroup.Working, AgentGroup.Done, AgentGroup.Idle), view.groups.map { it.first })
        val working = view.groups.first { it.first == AgentGroup.Working }.second
        assertEquals(listOf("a2" to a, "b2" to b), working.map { it.agent.paneId to it.server })
        assertEquals("Alpha", working[0].server.label)
        assertEquals(listOf("b3"), view.groups.last().second.map { it.agent.paneId })
        assertEquals(2, view.reached)
        assertTrue(view.unreachable.isEmpty())
    }

    @Test
    fun emptyGroupsAreLeftOut() {
        val view = mergeAgents(listOf(ComputerAgents.Listed(a, listOf(agent("a1", "done")))))
        assertEquals(listOf(AgentGroup.Done), view.groups.map { it.first })
    }

    @Test
    fun failedComputerIsListedAndOthersStay() {
        val view = mergeAgents(
            listOf(
                ComputerAgents.Listed(a, listOf(agent("a1", "working"))),
                ComputerAgents.Failed(b),
                ComputerAgents.Failed(c, refused = true),
            ),
        )
        assertEquals(listOf(b), view.unreachable)
        assertEquals(listOf(c), view.refused)
        assertEquals(1, view.groups.single().second.size)
        assertEquals(1, view.reached)
    }

    @Test
    fun pollTurnsOneFailureIntoARowAndKeepsTheRest() = runBlocking {
        val results = pollAgents(listOf(a, b, c)) { server ->
            when (server) {
                a -> listOf(agent("a1", "blocked"))
                b -> throw java.io.IOException("down")
                else -> throw ApiError(401, null, "no")
            }
        }
        assertEquals(listOf(a), results.filterIsInstance<ComputerAgents.Listed>().map { it.server })
        assertEquals(ComputerAgents.Failed(b, refused = false), results[1])
        assertEquals(ComputerAgents.Failed(c, refused = true), results[2])
        assertEquals(listOf(b), mergeAgents(results).unreachable)
        assertEquals(listOf(c), mergeAgents(results).refused)
    }

    @Test
    fun skippedComputersAreNotAsked() = runBlocking {
        val asked = mutableListOf<String>()
        val results = pollAgents(listOf(a, b), skip = { it.origin == b.origin }) { asked += it.origin; emptyList() }
        assertEquals(listOf(a.origin), asked)
        assertEquals(ComputerAgents.Failed(b, refused = true), results[1])
    }
}
