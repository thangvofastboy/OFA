package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ProfilesAndRuntimesTest {

    @Test
    fun sortProfilesPlacesCurrentFirstThenMostRemainingQuotaThenDisabled() {
        val list = listOf(
            Profile("disabled", disabled = true, fiveHour = 1.0, sevenDay = 1.0, note = null),
            Profile("busy", disabled = false, fiveHour = 78.0, sevenDay = 40.0, note = null),
            Profile("fresh", disabled = false, fiveHour = 10.0, sevenDay = 25.0, note = null),
            Profile("unknown", disabled = false, fiveHour = null, sevenDay = null, note = null),
            Profile("active", disabled = false, fiveHour = 65.0, sevenDay = 50.0, note = null),
        )
        val profiles = Profiles(current = "active", list = list, best = "fresh")

        assertEquals(
            listOf("active", "fresh", "busy", "unknown", "disabled"),
            sortProfilesForDisplay(profiles).map { it.name },
        )
        assertEquals("fresh", recommendedProfile(profiles))

        // Already on the best profile -> no switch suggestion needed.
        assertNull(recommendedProfile(profiles.copy(current = "fresh", best = "fresh")))
    }

    @Test
    fun overviewParsesEnrichedProfilesEmailLimitsAndBest() {
        val raw = JSONObject(
            """
            {
              "company": "Acme",
              "mode": "supervised",
              "waiting": 0,
              "profiles": {
                "current": "work",
                "best": "personal",
                "list": [
                  {
                    "name": "work",
                    "email": "work@acme.dev",
                    "disabled": false,
                    "five_hour": 60.0,
                    "seven_day": 35.0,
                    "limits": [
                      {"label": "5 giờ", "used": 60.0},
                      {"label": "7 ngày", "used": 35.0}
                    ],
                    "updated_epoch": 1790000000,
                    "note": null
                  },
                  {
                    "name": "personal",
                    "email": "me@home.dev",
                    "disabled": false,
                    "five_hour": 12.5,
                    "seven_day": 8.0,
                    "limits": [],
                    "updated_epoch": null,
                    "note": "Ready"
                  }
                ]
              }
            }
            """.trimIndent(),
        ).toOverview()

        val profiles = raw.profiles!!
        assertEquals("work", profiles.current)
        assertEquals("personal", profiles.best)
        assertEquals("work@acme.dev", profiles.list[0].email)
        assertEquals(2, profiles.list[0].limits.size)
        assertEquals(1790000000L, profiles.list[0].updatedEpoch)
        assertEquals("Ready", profiles.list[1].note)
    }

    @Test
    fun agentRuntimesHaveUniqueCommandsAndExpandedProviders() {
        val cmds = AgentRuntime.entries.map { it.command }
        assertEquals(cmds.size, cmds.toSet().size)
        assertTrue(cmds.containsAll(listOf("claude", "codex", "gemini", "opencode", "copilot", "cursor-agent", "aider", "amp", "goose")))
    }
}
