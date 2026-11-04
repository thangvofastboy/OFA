package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class FindTest {
    @Test
    fun findsEveryMatchIgnoringCase() {
        assertEquals(listOf(0..2, 8..10), findAll("Foo bar foo", "foo"))
        assertEquals(listOf(0..1, 2..3), findAll("aaaa", "aa"))
        assertEquals(emptyList<IntRange>(), findAll("text", ""))
        assertEquals(emptyList<IntRange>(), findAll("text", "x y"))
    }

    @Test
    fun agentsAreGroupedWaitingFirstWithoutEmptyGroups() {
        fun agent(id: String, status: String) = Agent(id, "w", id, null, status, false)
        val groups = agentGroups(listOf(agent("a", "done"), agent("b", "blocked"), agent("c", "unknown"), agent("d", "blocked")))
        assertEquals(listOf(AgentGroup.Waiting, AgentGroup.Done, AgentGroup.Idle), groups.map { it.first })
        assertEquals(listOf("b", "d"), groups[0].second.map { it.paneId })
        assertEquals(listOf("c"), groups[2].second.map { it.paneId })
    }
}
