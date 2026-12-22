package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class HeaderProfilePicksTest {

    @Test
    fun picksFollowTheCardOrderAndOnlyOtherEnabledProfilesArePickable() {
        val profiles = Profiles(
            current = "work",
            list = listOf(
                Profile("off", disabled = true, fiveHour = 1.0, sevenDay = 1.0, note = null),
                Profile("spare", disabled = false, fiveHour = 5.0, sevenDay = 9.0, note = null),
                Profile("work", disabled = false, fiveHour = 70.0, sevenDay = 40.0, note = null),
            ),
        )

        val picks = profilePicks(profiles).map { Triple(it.profile.name, it.current, it.pickable) }

        assertEquals(
            listOf(Triple("work", true, false), Triple("spare", false, true), Triple("off", false, false)),
            picks,
        )
    }

    @Test
    fun noProfilesMeansNoMenu() {
        assertTrue(profilePicks(null).isEmpty())
        assertTrue(profilePicks(Profiles(current = null, list = emptyList())).isEmpty())
    }
}
