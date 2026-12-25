package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class HeaderProfileTest {
    private val profiles = Profiles(
        "main",
        listOf(Profile("main", false, 10.0, 1.0, null), Profile("work", false, 70.0, 30.0, null), Profile("side", false, 40.0, 4.0, null)),
    )

    private fun overview(paneProfile: String? = null) =
        Overview(null, null, 0, null, null, null, false, null, profiles, paneProfile = paneProfile)

    private fun agent(pane: String, focused: Boolean, profile: String?, host: String? = "local") =
        Agent(pane, "w1", "claude", null, "idle", focused, hostId = host, profile = profile)

    private fun agents(vararg list: Agent) = Agents(emptyList(), list.toList(), selectedHostId = "local")

    @Test
    fun theFocusedPanesProfileComesFirst() {
        val shown = agents(agent("p1", false, "side"), agent("p2", true, "work"))
        assertEquals("side", shownProfile(overview(paneProfile = "side"), shown))
        assertEquals(HeaderMeters("side", listOf("5h" to 40f, "7d" to 4f)), headerMeters(overview(paneProfile = "side"), shown))
    }

    @Test
    fun anUnknownPaneProfileFallsBackToTheFocusedAgentThenTheCurrent() {
        val shown = agents(agent("p1", false, "side"), agent("p2", true, "work"))
        assertEquals("work", shownProfile(overview(), shown))
        assertEquals(HeaderMeters("work", listOf("5h" to 70f, "7d" to 30f)), headerMeters(overview(), shown))
        assertEquals("main", shownProfile(overview(), agents(agent("p2", true, null))))
        assertEquals("main", shownProfile(overview(), null))
        assertEquals("side", shownProfile(overview(paneProfile = "side"), agents()))
    }

    @Test
    fun anotherHostsFocusedAgentIsNotTheShownOne() {
        val other = agents(agent("p2", true, "work", host = "ssh"))
        assertEquals("main", shownProfile(overview(), other))
    }

    @Test
    fun aProfileMissingFromTheListShowsTheCurrentOnesQuota() {
        val gone = agents(agent("p2", true, "removed"))
        assertEquals(HeaderMeters("main", listOf("5h" to 10f, "7d" to 1f)), headerMeters(overview(), gone))
    }

    @Test
    fun theNewFieldsAreReadAndOptional() {
        assertEquals("work", JSONObject("""{"pane_profile":"work"}""").toOverview().paneProfile)
        assertNull(JSONObject("{}").toOverview().paneProfile)
        val parsed = JSONObject("""{"agents":[{"pane_id":"p1","profile":"side"},{"pane_id":"p2"}]}""").toAgents()
        assertEquals(listOf("side", null), parsed.agents.map { it.profile })
    }
}
