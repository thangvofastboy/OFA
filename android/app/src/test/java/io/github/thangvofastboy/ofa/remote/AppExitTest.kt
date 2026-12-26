package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AppExitTest {
    private val bools = listOf(false, true)
    private val computers = listOf(true, false, null)

    // The modes and visibility have their own matrix in RunModeTest.
    private fun backgroundPlan(exited: Boolean, wantOverlay: Boolean, wantAlerts: Boolean, hasComputers: Boolean?) =
        backgroundPlan(exited, wantOverlay, wantAlerts, hasComputers, RunMode.Balanced, visible = false)

    @Test
    fun exitedStopsWhateverTheSettings() {
        for (overlay in bools) for (alerts in bools) for (has in computers) {
            assertEquals(BackgroundPlan.Stop, backgroundPlan(exited = true, wantOverlay = overlay, wantAlerts = alerts, hasComputers = has))
        }
    }

    @Test
    fun nothingWantedStops() {
        for (has in computers) {
            assertEquals(BackgroundPlan.Stop, backgroundPlan(exited = false, wantOverlay = false, wantAlerts = false, hasComputers = has))
        }
    }

    @Test
    fun wantedFollowsThePairedComputers() {
        for ((overlay, alerts) in listOf(true to false, false to true, true to true)) {
            assertEquals(BackgroundPlan.Start, backgroundPlan(false, overlay, alerts, hasComputers = true))
            assertEquals(BackgroundPlan.Stop, backgroundPlan(false, overlay, alerts, hasComputers = false))
            assertEquals(BackgroundPlan.AskStore, backgroundPlan(false, overlay, alerts, hasComputers = null))
        }
    }

    @Test
    fun nodeStartsOnlyWhenOnLoggedInAndNotExited() {
        assertTrue(nodeAllowed(enabled = true, loggedIn = true, exited = false))
        for (enabled in bools) for (loggedIn in bools) {
            assertFalse(nodeAllowed(enabled, loggedIn, exited = true))
        }
        assertFalse(nodeAllowed(enabled = false, loggedIn = true, exited = false))
        assertFalse(nodeAllowed(enabled = true, loggedIn = false, exited = false))
    }
}
