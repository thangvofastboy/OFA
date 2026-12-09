package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FavoritesTest {
    private fun agent(pane: String, status: String = "idle", favorite: Boolean = false) =
        Agent(pane, "w1", pane, null, status, focused = false, favorite = favorite)

    @Test
    fun favoriteFieldParsesAndDefaultsToFalse() {
        val parsed = org.json.JSONObject(
            """{"agents":[{"pane_id":"p1","favorite":true},{"pane_id":"p2"}]}""",
        ).toAgents().agents
        assertEquals(listOf(true, false), parsed.map { it.favorite })
    }

    @Test
    fun starredAgentsComeFirstKeepingOrder() {
        val list = listOf(agent("a"), agent("b", favorite = true), agent("c"), agent("d", favorite = true))
        assertEquals(listOf("b", "d", "a", "c"), favoritesFirst(list).map { it.paneId })
    }

    @Test
    fun groupsPutStarredFirstWithinEachGroup() {
        val groups = agentGroups(listOf(agent("a", "working"), agent("b", "blocked"), agent("c", "working", favorite = true)))
        assertEquals(listOf(AgentGroup.Waiting, AgentGroup.Working), groups.map { it.first })
        assertEquals(listOf("c", "a"), groups[1].second.map { it.paneId })
    }

    @Test
    fun noStarsLeavesTheOrderAlone() {
        val list = listOf(agent("b"), agent("a"))
        assertEquals(list, favoritesFirst(list))
    }

    @Test
    fun aTapShowsAtOnceAndSurvivesAStaleSnapshot() {
        val (state, start) = PendingFavorites().begin("p1", true)
        assertTrue(start)
        val shown = state.applyTo(Agents(emptyList(), listOf(agent("p1"))))
        assertTrue(shown.agents.single().favorite)
        // A list sent before the computer applied the tap must not undo it.
        val settled = state.settle(listOf(agent("p1")))
        assertTrue(settled.favorite("p1", false))
    }

    @Test
    fun anAcceptedTapLastsUntilTheListShowsIt() {
        val (began, _) = PendingFavorites().begin("p1", true)
        val request = began.next("p1")!!
        val (answered, again) = began.done("p1", request.token, accepted = true, matchesServer = false)
        assertFalse(again)
        assertNull(answered.next("p1"))
        assertTrue(answered.settle(listOf(agent("p1"))).favorite("p1", false))
        assertEquals(PendingFavorites(nextToken = 2L), answered.settle(listOf(agent("p1", favorite = true))))
    }

    @Test
    fun anAcceptedTapTheListAlreadyShowsIsDropped() {
        val (began, _) = PendingFavorites().begin("p1", true)
        val (answered, _) = began.done("p1", began.next("p1")!!.token, accepted = true, matchesServer = true)
        assertFalse(answered.favorite("p1", false))
    }

    @Test
    fun aRefusedTapRevertsToTheComputersState() {
        val (began, _) = PendingFavorites().begin("p1", true)
        val (failed, again) = began.done("p1", began.next("p1")!!.token, accepted = false, matchesServer = false)
        assertFalse(again)
        assertFalse(failed.favorite("p1", false))
    }

    @Test
    fun aSecondTapWhileSendingIsSentNextAndNotClearedByTheFirstAnswer() {
        val (first, start) = PendingFavorites().begin("p1", true)
        val sent = first.next("p1")!!
        val (second, startAgain) = first.begin("p1", false)
        assertTrue(start)
        assertFalse(startAgain)
        // The first answer, accepted or refused, leaves the newer tap in place and asks for another write.
        for (accepted in listOf(true, false)) {
            val (after, again) = second.done("p1", sent.token, accepted, matchesServer = true)
            assertTrue(again)
            assertEquals(PendingFavorites.Request(false, sent.token + 1), after.next("p1"))
            assertFalse(after.favorite("p1", true))
        }
    }

    @Test
    fun aGonePaneDropsItsTap() {
        val (state, _) = PendingFavorites().begin("p1", true)
        assertFalse(state.settle(emptyList()).favorite("p1", false))
    }
}
