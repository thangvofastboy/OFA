package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AgentFilterTest {
    private fun agent(pane: String, status: String, seq: Long? = null, favorite: Boolean = false, label: String = pane) =
        Agent(pane, "w1", label, null, status, focused = false, stateSeq = seq, favorite = favorite)

    private val agents = listOf(
        agent("a", "done", seq = 5, label = "beta"),
        agent("b", "blocked", seq = 9, label = "Alpha"),
        agent("c", "working", seq = 1, label = "gamma", favorite = true),
        agent("d", "done", seq = 7, label = "delta"),
    )

    @Test
    fun theDefaultIsTheGroupedListAsBefore() {
        val listed = listedAgents(agents, AgentListLook())
        assertEquals(agentGroups(agents), listed)
    }

    @Test
    fun aFilterKeepsOnlyItsStatus() {
        val done = listedAgents(agents, AgentListLook(filter = AgentFilter.Done))
        assertEquals(listOf("a", "d"), done.flatMap { it.second }.map { it.paneId })
        val waiting = listedAgents(agents, AgentListLook(filter = AgentFilter.Waiting, sort = AgentSort.Name))
        assertEquals(listOf("b"), waiting.flatMap { it.second }.map { it.paneId })
        assertEquals(emptyList<Pair<AgentGroup?, List<Agent>>>(), listedAgents(emptyList(), AgentListLook(filter = AgentFilter.Working)))
    }

    @Test
    fun nameAndRecentAreOneListWithStarredFirst() {
        val byName = listedAgents(agents, AgentListLook(sort = AgentSort.Name))
        assertEquals(1, byName.size)
        assertNull(byName[0].first)
        assertEquals(listOf("c", "b", "a", "d"), byName[0].second.map { it.paneId })
        val recent = listedAgents(agents, AgentListLook(sort = AgentSort.Recent))
        assertEquals(listOf("c", "b", "d", "a"), recent[0].second.map { it.paneId })
    }

    @Test
    fun anAgentWithoutAStateSeqSortsLast() {
        val list = listOf(agent("x", "idle"), agent("y", "idle", seq = 2))
        val recent = listedAgents(list, AgentListLook(sort = AgentSort.Recent))
        assertEquals(listOf("y", "x"), recent[0].second.map { it.paneId })
    }

    @Test
    fun doneCountsTheFinishedAgents() {
        assertEquals(2, doneCount(agents))
        assertEquals(0, doneCount(emptyList()))
    }

    @Test
    fun defaultsAreNotStoredAndUnknownValuesFallBack() {
        assertEquals(listOf(FILTER_KEY to null, SORT_KEY to null), AgentListLook().changes())
        val chosen = AgentListLook(AgentFilter.Done, AgentSort.Recent)
        val stored = chosen.changes().toMap()
        assertEquals(chosen, agentListOf { stored[it] })
        assertEquals(AgentListLook(), agentListOf { "Bogus" })
        assertEquals(AgentListLook(), agentListOf { null })
    }
}
