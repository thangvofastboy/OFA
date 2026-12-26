package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant

class CleanupAutoCallsTest {
    private val since = Instant.parse("2026-12-26T12:00:00Z")
    private val follow = AutoFollow(AutoStarted(run = 3, startsIn = 10, afterScanAndPick = true), since)

    private fun auto(running: Long? = null, history: List<AutoRecord> = emptyList()) = CleanupAuto(
        afterScan = false,
        everyHours = 24,
        ssh = false,
        whole = true,
        running = running?.let { AutoRunning(it, "scanning", null, "phone_run_now", null) },
        history = history,
    )

    private fun record(id: Long, at: String) = AutoRecord(id, at, false, "phone_run_now", 1, 0, 10)

    @Test
    fun the_drawer_reads_every_second_an_automatic_run_every_four_and_nothing_stops() {
        assertEquals(CLEANUP_POLL_MS, cleanupPollMs(drawerPolls = true, autoRuns = true))
        assertEquals(CLEANUP_POLL_MS, cleanupPollMs(drawerPolls = true, autoRuns = false))
        assertEquals(AUTO_POLL_MS, cleanupPollMs(drawerPolls = false, autoRuns = true))
        assertNull(cleanupPollMs(drawerPolls = false, autoRuns = false))
    }

    @Test
    fun a_followed_run_ends_when_it_stops_running_after_it_was_seen() {
        val seen = autoFollow(follow, auto(running = 3))
        assertEquals(follow.copy(seenRunning = true), seen)
        // Another run going is not this one.
        assertNull(autoFollow(seen!!, auto(running = 4)))
        assertNull(autoFollow(seen, auto()))
    }

    @Test
    fun a_record_ends_a_followed_run_only_when_it_is_newer_than_the_start() {
        // Ids start over when the computer's OFA restarts: an older record with the same id is not this run.
        val old = auto(history = listOf(record(3, "2026-12-26T11:59:00Z")))
        assertEquals(follow, autoFollow(follow, old))
        assertEquals(follow, autoFollow(follow, auto(history = listOf(record(4, "2026-12-26T12:01:00Z")))))
        assertEquals(follow, autoFollow(follow, auto(history = listOf(record(3, "not a time")))))
        assertNull(autoFollow(follow, auto(history = listOf(record(3, "2026-12-26T12:01:00Z")))))
        // Not yet running and no record: still followed.
        assertEquals(follow, autoFollow(follow, auto()))
    }

    @Test
    fun a_504_reloads_and_a_wrong_secret_asks_again_neither_sends_twice() {
        val timeout = autoAfterError(ApiError(504, "unavailable", "m"))
        assertTrue(timeout is AutoAfterError.Reload)
        assertEquals(AutoRefusal.NotAnswered, (timeout as AutoAfterError.Reload).why)
        assertEquals(AutoAfterError.AskSecret, autoAfterError(ApiError(403, "terminal_secret", "m")))
        val busy = autoAfterError(ApiError(409, "busy", "m", JSONObject("""{"error": "busy", "reason": "busy"}""")))
        assertEquals(AutoRefusal.Busy, (busy as AutoAfterError.Reload).why)
        val body = JSONObject("""{"error": "confirm_needed", "nonce": "n1", "scopes": ["schedule"], "text": {"title": "t"}, "expires_in": 120}""")
        val confirm = autoAfterError(ApiError(409, "confirm_needed", "m", body))
        assertEquals("n1", (confirm as AutoAfterError.Confirm).ask.nonce)
    }

    @Test
    fun every_refusal_but_a_wrong_secret_and_an_unknown_failure_has_its_own_string() {
        val described = setOf(AutoRefusal.NeedsSecret, AutoRefusal.Failed)
        AutoRefusal.entries.forEach { why ->
            if (why in described) assertNull(why.name, autoRefusalRes(why)) else assertNotNull(why.name, autoRefusalRes(why))
        }
    }

    @Test
    fun a_second_tap_while_a_call_is_out_does_nothing() = runBlocking {
        val gate = AutoCallGate()
        val answer = CompletableDeferred<Int>()
        var calls = 0
        var first: AutoOutcome<Int>? = null
        val job = launch {
            first = gate.run {
                calls += 1
                answer.await()
            }
        }
        yield()
        assertTrue(gate.busy)
        val second = gate.run {
            calls += 1
            0
        }
        assertNull(second)
        answer.complete(7)
        job.join()
        assertEquals(AutoOutcome.Done(7), first)
        assertEquals(1, calls)
        assertFalse(gate.busy)
    }

    @Test
    fun a_call_the_computer_did_not_answer_runs_once_and_reloads() = runBlocking {
        val gate = AutoCallGate()
        var calls = 0
        val outcome = gate.run<Unit> {
            calls += 1
            throw ApiError(504, "unavailable", "m")
        }
        assertEquals(1, calls)
        val after = (outcome as AutoOutcome.Failed).after
        assertEquals(AutoRefusal.NotAnswered, (after as AutoAfterError.Reload).why)
        assertFalse(gate.busy)
    }
}
