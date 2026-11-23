package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class ReachTest {
    private val a = Server("a", "http://192.168.1.20:7878", "ta")
    private val b = Server("b", "http://192.168.1.21:7878", "tb")

    @Test
    fun thePhonesOwnRefusalsAreNeitherUpNorDown() = runBlocking {
        assertEquals(Reach.Unasked, reach { throw ApiError(401, TOKEN_LOST, "pair again") })
        assertEquals(Reach.Unasked, reach { throw ApiError(503, VAULT_UNAVAILABLE, "locked") })
        assertFalse(Reach.Unasked.answered)
        assertTrue(Reach.Refused.answered)
        assertTrue(reach { throw ApiError(503, "busy", "later") } is Reach.Up)
    }

    @Test
    fun onlyARefusalOrALocalFailureStopsTheAsking() {
        assertTrue(Reach.Refused.final)
        assertTrue(Reach.Unasked.final)
        assertFalse(Reach.Down.final)
        assertFalse(Reach.Up(null).final)
    }

    @Test
    fun aRefusedPairingIsNeverAskedAgainButANewTokenIs() = runBlocking {
        val poll = ReachPoll(HashSet())
        val asked = mutableListOf<String>()
        val ask: suspend (Server) -> Reach = { server ->
            asked += server.token
            if (server.token == "ta") Reach.Refused else Reach.Down
        }
        var now = 0L
        repeat(3) {
            val round = poll.round(listOf(a, b), now, ask)
            assertEquals(Reach.Refused, round[a.origin])
            assertEquals(Reach.Down, round[b.origin])
            now += REACH_STEPS_MS.last()
        }
        poll.restart()
        poll.round(listOf(a, b), now, ask)
        assertEquals(listOf("ta", "tb", "tb", "tb", "tb"), asked)

        val repaired = a.copy(token = "ta2")
        assertTrue(poll.round(listOf(repaired), now) { Reach.Up(null) }[a.origin] is Reach.Up)
    }

    @Test
    fun aTokenThePhoneCannotUseStopsAskingUntilItChanges() = runBlocking {
        val poll = ReachPoll(HashSet())
        var asks = 0
        repeat(3) {
            poll.restart()
            poll.round(listOf(a), it * 60_000L) {
                asks++
                reach { throw ApiError(503, VAULT_UNAVAILABLE, "locked") }
            }
        }
        assertEquals(1, asks)
    }

    @Test
    fun aComputerThatAnsweredIsNotAskedAgainUntilARestart() = runBlocking {
        val poll = ReachPoll(HashSet())
        var asks = 0
        val ask: suspend (Server) -> Reach = { asks++; Reach.Up(null) }
        poll.round(listOf(a), 0, ask)
        assertEquals(null, poll.nextIn(listOf(a), 0))
        poll.round(listOf(a), 600_000, ask)
        assertEquals(1, asks)
        poll.restart()
        assertTrue(poll.round(listOf(a), 600_000, ask)[a.origin] is Reach.Up)
        assertEquals(2, asks)
    }

    @Test
    fun aSilentComputerIsAskedLessOftenTheLongerItStaysSilent() = runBlocking {
        val poll = ReachPoll(HashSet())
        val at = mutableListOf<Long>()
        var now = 0L
        repeat(5) {
            poll.round(listOf(a), now) { at += now; reach { throw IOException("timeout") } }
            now += poll.nextIn(listOf(a), now) ?: error("a silent computer must be asked again")
        }
        assertEquals(listOf(0L, 5_000L, 10_000L, 40_000L, 100_000L), at)
        // Not due yet: the last answer stands, and nobody is asked.
        assertEquals(Reach.Down, poll.round(listOf(a), now - 1) { error("asked too soon") }[a.origin])
    }

    @Test
    fun anAnswerAfterSilenceStartsTheStepsOver() = runBlocking {
        val poll = ReachPoll(HashSet())
        var now = 0L
        repeat(3) {
            poll.round(listOf(a), now) { Reach.Down }
            now += poll.nextIn(listOf(a), now) ?: error("a silent computer must be asked again")
        }
        poll.restart()
        poll.round(listOf(a), now) { Reach.Up(null) }
        poll.restart()
        poll.round(listOf(a), now) { Reach.Down }
        assertEquals(REACH_STEPS_MS.first(), poll.nextIn(listOf(a), now))
    }

    @Test
    fun aRefusalOutlivesTheScreenAndASavedOneIsNeverAsked() = runBlocking {
        val refused = HashSet<RefusalKey>()
        var asks = 0
        ReachPoll(refused).round(listOf(a), 0) { asks++; Reach.Refused }
        // The next visit to the screen is a new poll over the same refusals.
        assertEquals(Reach.Refused, ReachPoll(refused).round(listOf(a), 0) { asks++; Reach.Up(null) }[a.origin])
        assertEquals(1, asks)

        // A cold start: only the fleet snapshot's saved refusal is known.
        val cold = ReachPoll(HashSet()).apply { seed(listOf(b.refusalKey())) }
        assertEquals(Reach.Refused, cold.round(listOf(b), 0) { error("a saved refusal was asked") }[b.origin])
    }
}
