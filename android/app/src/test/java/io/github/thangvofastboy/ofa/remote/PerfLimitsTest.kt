package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PerfLimitsTest {
    private val steps = longArrayOf(5, 30, 60)
    private val a = Server("a", "http://192.168.1.20:7878", "ta")
    private val b = Server("b", "http://192.168.1.21:7878", "tb")

    @Test
    fun theWaitClimbsTheStepsAndStaysOnTheLast() {
        assertEquals(listOf(5L, 30L, 60L, 60L), (0..3).map { pollWait(steps, it) })
        assertEquals(5L, pollWait(steps, -1))
    }

    @Test
    fun healthIsAskedInsideTheKeepAliveWhileItAnswers() {
        // The computer closes an idle connection after 10 s; asking sooner reuses it.
        assertTrue(HEALTH_STEPS_MS.first() < 10_000)
        assertTrue(HEALTH_STEPS_MS.toList() == HEALTH_STEPS_MS.sorted())
        assertTrue(PR_STEPS_MS.toList() == PR_STEPS_MS.sorted())
    }

    @Test
    fun quietAsksWaitLongerAndNewsStartsOver() {
        val backoff = Backoff<String>(steps)
        assertTrue(backoff.due("pc", 0))
        backoff.record("pc", 0, quiet = false)
        assertFalse(backoff.due("pc", 4))
        assertTrue(backoff.due("pc", 5))
        backoff.record("pc", 5, quiet = true)
        backoff.record("pc", 10, quiet = true)
        assertEquals(30L, backoff.nextIn(listOf("pc"), 10))
        backoff.record("pc", 40, quiet = false)
        assertEquals(5L, backoff.nextIn(listOf("pc"), 40))
    }

    @Test
    fun theUsersRetryMakesEveryoneDue() {
        val backoff = Backoff<String>(steps)
        backoff.record("pc", 0, quiet = true)
        backoff.reset()
        assertTrue(backoff.due("pc", 0))
        assertNull(backoff.nextIn(listOf("pc"), 0))
    }

    @Test
    fun theAllAgentsScreenAsksOnlyWhoIsDueOrNew() {
        val schedule = Backoff<Pairing>(steps)
        val previous = mapOf<Pairing, ComputerAgents>(a.key() to ComputerAgents.Failed(a))
        schedule.record(a.key(), 0, quiet = true)
        assertEquals(listOf(b), dueServers(listOf(a, b), previous, schedule, 1))
        assertEquals(listOf(a, b), dueServers(listOf(a, b), previous, schedule, 5))
    }

    @Test
    fun onlyRepeatedFailuresAreQuietAndAnAnswerNeverIs() {
        val one = listOf(Agent("p1", "w1", "claude", null, "idle", false))
        assertTrue(quiet(ComputerAgents.Failed(a), ComputerAgents.Failed(a)))
        assertFalse(quiet(null, ComputerAgents.Failed(a)))
        // The same agents again still poll at the first step, so a change shows within it.
        assertFalse(quiet(ComputerAgents.Listed(a, one), ComputerAgents.Listed(a, one)))
        assertFalse(quiet(ComputerAgents.Failed(a), ComputerAgents.Listed(a, one)))
        assertTrue(FLEET_VIEW_STEPS_MS.first() <= 10_000)
    }

    @Test
    fun aPhotoIsSampledBeforeItsPixelsAreAllocated() {
        // A 12 MP photo decodes at 2016 px, not 4032: about 12 MiB instead of 47.
        assertEquals(2, sampleFor(4032, 3024))
        assertEquals(2, sampleFor(3024, 4032))
        assertEquals(1, sampleFor(2048, 1536))
        assertEquals(1, sampleFor(800, 600))
        assertEquals(1, sampleFor(0, 0))
        for (side in listOf(3000, 4032, 6000, 8192, 12000, 16384)) {
            val decoded = side / sampleFor(side, side)
            assertTrue("$side -> $decoded", decoded >= IMAGE_SIDE * 3 / 4 && decoded < IMAGE_SIDE * 3 / 2)
        }
    }

    @Test
    fun aReaderOfNamesNeverOpensASealedToken() {
        assertEquals(TokenRead.Unavailable, readUnopened(StoredToken(plain = null, sealed = "x")))
        assertEquals(TokenRead.Unavailable, readUnopened(StoredToken(plain = "t", sealed = "x")))
        assertEquals(TokenRead.Ready("t"), readUnopened(StoredToken(plain = "t", sealed = null)))
        assertEquals(TokenRead.Missing, readUnopened(StoredToken(null, null)))
    }
}
