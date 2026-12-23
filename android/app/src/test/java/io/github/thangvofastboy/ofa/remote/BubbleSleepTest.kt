package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BubbleSleepTest {
    private val now = 100_000L

    private fun screenOff(screenOffNextAt: Long, nextDue: Long?) =
        watchSleepMs(visible = false, interactive = false, screenOffPoll = true, screenOffNextAt = screenOffNextAt, nextDue = nextDue, now = now)

    @Test
    fun screenOffWithEveryComputerBackingOffSleepsUntilTheNextIsDue() {
        // The screen-off gate is open (past), but the only computer waits 4 minutes: no 1 s spin.
        assertEquals(240_000L, screenOff(screenOffNextAt = now - 5_000, nextDue = now + 240_000))
    }

    @Test
    fun screenOffHealthyCadenceIsOneInterval() {
        // Polled at `asked`; the computer is due one interval after its reply, a little after the gate.
        val asked = now - 1_000
        val gate = asked + 60_000
        val due = asked + 1_500 + 60_000
        assertEquals(due - now, screenOff(screenOffNextAt = gate, nextDue = due))
    }

    @Test
    fun screenOffWaitsForTheGateWhenAComputerIsDueSooner() {
        assertEquals(30_000L, screenOff(screenOffNextAt = now + 30_000, nextDue = now))
    }

    @Test
    fun screenOffNeverSpinsFasterThanASecond() {
        assertEquals(1_000L, screenOff(screenOffNextAt = now - 10, nextDue = now - 10))
    }

    @Test
    fun noComputerToPollWaitsForAWake() {
        assertNull(screenOff(screenOffNextAt = now - 5_000, nextDue = null))
        assertNull(watchSleepMs(visible = false, interactive = true, screenOffPoll = true, screenOffNextAt = 0, nextDue = null, now = now))
    }

    @Test
    fun visibleAppOrScreenOffWithoutPollingWaitsForAWake() {
        assertNull(watchSleepMs(visible = true, interactive = true, screenOffPoll = true, screenOffNextAt = 0, nextDue = now, now = now))
        assertNull(watchSleepMs(visible = false, interactive = false, screenOffPoll = false, screenOffNextAt = 0, nextDue = now, now = now))
    }

    @Test
    fun screenOnSleepsUntilTheNextDue() {
        assertEquals(5_000L, watchSleepMs(visible = false, interactive = true, screenOffPoll = true, screenOffNextAt = now + 60_000, nextDue = now + 5_000, now = now))
        assertEquals(0L, watchSleepMs(visible = false, interactive = true, screenOffPoll = false, screenOffNextAt = 0, nextDue = now - 1, now = now))
    }
}
