package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RunModeTest {
    private val bools = listOf(false, true)
    private val computers = listOf(true, false, null)

    private fun neverAsked(): Boolean = throw AssertionError("the pairings are read only without a saved mode")

    @Test
    fun aNewInstallIsBalanced() {
        assertEquals(RunMode.Balanced, resolveRunMode(null, 30) { false })
        assertEquals(RunMode.Balanced, resolveRunMode(null, 120) { false })
    }

    @Test
    fun anExistingInstallFollowsItsPollSetting() {
        assertEquals(RunMode.Balanced, resolveRunMode(null, 120) { true })
        assertEquals(RunMode.Balanced, resolveRunMode(null, 300) { true })
        assertEquals(RunMode.Performance, resolveRunMode(null, 30) { true })
        assertEquals(RunMode.Performance, resolveRunMode(null, 60) { true })
        assertEquals(RunMode.Performance, resolveRunMode(null, 15) { true })
    }

    @Test
    fun aSavedModeWinsWithoutReadingThePairings() {
        for (mode in RunMode.entries) {
            assertEquals(mode, resolveRunMode(mode.key, 120, ::neverAsked))
        }
    }

    @Test
    fun anUnknownSavedKeyIsMigratedAgain() {
        assertEquals(RunMode.Performance, resolveRunMode("turbo", 30) { true })
        assertEquals(RunMode.Balanced, resolveRunMode("", 30) { false })
    }

    @Test
    fun keysAreUniqueAndRoundTrip() {
        assertEquals(RunMode.entries.size, RunMode.entries.map { it.key }.toSet().size)
        assertEquals(RunMode.entries.size, RunMode.entries.map { it.labelRes }.toSet().size)
        assertEquals(RunMode.entries.size, RunMode.entries.map { it.hintRes }.toSet().size)
        for (mode in RunMode.entries) assertEquals(mode, RunMode.fromKey(mode.key))
        assertNull(RunMode.fromKey("turbo"))
        assertNull(RunMode.fromKey(null))
    }

    @Test
    fun pollIntervalFollowsTheMode() {
        assertEquals(15_000L, bgPollMs(RunMode.Performance, 15))
        assertEquals(30_000L, bgPollMs(RunMode.Performance, 30))
        assertEquals(60_000L, bgPollMs(RunMode.Performance, 60))
        assertEquals("Performance stays within its own choices", 60_000L, bgPollMs(RunMode.Performance, 120))
        for (sec in listOf(15, 30, 60, 120, 300)) {
            assertEquals(120_000L, bgPollMs(RunMode.Balanced, sec))
            assertEquals(120_000L, bgPollMs(RunMode.Saver, sec))
        }
    }

    @Test
    fun thePerformancePickerAlwaysShowsTheIntervalThatRuns() {
        assertEquals(PERFORMANCE_POLL_OPTIONS.size, PERFORMANCE_POLL_OPTIONS.toSet().size)
        for (sec in PERFORMANCE_POLL_OPTIONS) {
            assertEquals(sec, performancePollSec(sec))
            assertEquals(sec * 1_000L, bgPollMs(RunMode.Performance, sec))
        }
        // Every value the old picker offered, and the bounds, selects one of the segments.
        for (saved in listOf(1, 15, 30, 60, 120, 300)) {
            assertTrue("$saved", performancePollSec(saved) in PERFORMANCE_POLL_OPTIONS)
        }
        assertEquals(60, performancePollSec(120))
    }

    @Test
    fun exitedOrNothingWantedStopsInEveryMode() {
        for (mode in RunMode.entries) for (visible in bools) for (has in computers) {
            for (overlay in bools) for (alerts in bools) {
                assertEquals(BackgroundPlan.Stop, backgroundPlan(true, overlay, alerts, has, mode, visible))
            }
            assertEquals(BackgroundPlan.Stop, backgroundPlan(false, false, false, has, mode, visible))
        }
    }

    @Test
    fun saverHibernatesWhileHiddenWithoutReadingThePairings() {
        for ((overlay, alerts) in listOf(true to false, false to true, true to true)) {
            for (has in computers) {
                assertEquals(BackgroundPlan.Hibernate, backgroundPlan(false, overlay, alerts, has, RunMode.Saver, visible = false))
            }
            assertEquals(BackgroundPlan.Start, backgroundPlan(false, overlay, alerts, true, RunMode.Saver, visible = true))
            assertEquals(BackgroundPlan.Stop, backgroundPlan(false, overlay, alerts, false, RunMode.Saver, visible = true))
            assertEquals(BackgroundPlan.AskStore, backgroundPlan(false, overlay, alerts, null, RunMode.Saver, visible = true))
        }
    }

    @Test
    fun balancedAndPerformanceKeepTheServiceWhileHidden() {
        for (mode in listOf(RunMode.Balanced, RunMode.Performance)) for (visible in bools) {
            assertEquals(BackgroundPlan.Start, backgroundPlan(false, false, true, true, mode, visible))
            assertEquals(BackgroundPlan.Stop, backgroundPlan(false, false, true, false, mode, visible))
            assertEquals(BackgroundPlan.AskStore, backgroundPlan(false, false, true, null, mode, visible))
        }
    }

    @Test
    fun theServiceKeepsRunningOnlyWhileThePlanStarts() {
        assertTrue(keepsRunning(BackgroundPlan.Start))
        assertTrue("the store is read by the loop itself", keepsRunning(BackgroundPlan.AskStore))
        assertEquals(false, keepsRunning(BackgroundPlan.Stop))
        assertEquals(false, keepsRunning(BackgroundPlan.Hibernate))
    }
}
