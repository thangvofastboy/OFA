package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentFilterTest {
    private fun agent(id: String, label: String, status: String, favorite: Boolean = false) = Agent(
        paneId = id,
        workspaceId = "w1",
        label = label,
        title = null,
        status = status,
        focused = false,
        favorite = favorite,
    )

    @Test
    fun seenDoneDropsPanesNoLongerDone() {
        val agents = listOf(
            agent("p1", "one", "done"),
            agent("p2", "two", "working"),
        )
        assertEquals(setOf("p1"), reconcileSeenDone(agents, setOf("p1", "p2", "p3")))
        assertFalse(isUnreadDone(agents[0], setOf("p1")))
        assertTrue(isUnreadDone(agents[0], emptySet()))
    }

    @Test
    fun attentionCountIncludesBlockedAndUnreadDone() {
        val agents = listOf(
            agent("p1", "alpha", "blocked"),
            agent("p2", "beta", "done"),
            agent("p3", "gamma", "done"),
            agent("p4", "delta", "working"),
        )
        assertEquals(2, attentionCount(agents, setOf("p3")))
    }

    @Test
    fun filterAndSortPrioritizeFavoritesAndAttentionOrName() {
        val blocked = agent("p1", "zeta", "blocked")
        val doneUnread = agent("p2", "alpha", "done")
        val doneRead = agent("p3", "beta", "done")
        val workingFav = agent("p4", "omega", "working", favorite = true)
        val idle = agent("p5", "charlie", "idle")
        val all = listOf(idle, doneRead, doneUnread, blocked, workingFav)
        val seen = setOf("p3")

        assertEquals(
            listOf("p4", "p1", "p2", "p3", "p5"),
            filterAndSortAgents(all, AgentFilterMode.All, AgentSortMode.Attention, seen) { it.favorite }
                .map { it.paneId },
        )
        assertEquals(
            listOf("p4", "p2", "p3", "p5", "p1"),
            filterAndSortAgents(all, AgentFilterMode.All, AgentSortMode.Name, seen) { it.favorite }
                .map { it.paneId },
        )
        assertEquals(
            listOf("p2"),
            filterAndSortAgents(all, AgentFilterMode.Unread, AgentSortMode.Attention, seen) { it.favorite }
                .map { it.paneId },
        )
        assertEquals(
            listOf("p4", "p1"),
            filterAndSortAgents(all, AgentFilterMode.Active, AgentSortMode.Attention, seen) { it.favorite }
                .map { it.paneId },
        )
        assertEquals(
            listOf("p1"),
            filterAndSortAgents(all, AgentFilterMode.Waiting, AgentSortMode.Attention, seen) { it.favorite }
                .map { it.paneId },
        )
    }
}
