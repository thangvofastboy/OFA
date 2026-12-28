package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class CleanupJunkTest {
    private val whole = """
        {
          "setting": "confirm_on_phone",
          "junk": {
            "every_minutes": 15, "docker": true,
            "consent": {"schedule": "on", "docker": "not_confirmed"},
            "next_due": {"state": "now"},
            "last_skip": {"at": "2026-12-28T08:00:00Z", "reason": "runs_as_root"},
            "last_finished": "2026-12-28T09:00:00Z",
            "term_secs": 10, "platform": "supported", "state_file": "ok",
            "running": {"run": 3, "phase": "sampling", "trigger": {"by": "schedule"}},
            "history": [
              {"at": "2026-12-28T09:00:00Z", "id": 2, "kind": "processes", "outcome": "done", "result": {"kind": "processes", "stopped": 2, "forced": 1, "left": 1, "memory": 4096}, "trigger": {"by": "schedule"}},
              {"at": "2026-12-28T08:00:00Z", "id": 1, "kind": "files", "outcome": "done", "result": {"kind": "files", "freed": 0, "left": 0, "removed": 0}, "trigger": {"by": "schedule"}}
            ]
          }
        }
    """.trimIndent()

    @Test
    fun the_whole_view_reads_consent_running_and_junk_history_only() {
        val junk = JSONObject(whole).toCleanupView().junk!!
        assertTrue(junk.whole)
        assertEquals(15L, junk.everyMinutes)
        assertTrue(junk.docker)
        assertEquals(AutoScopeState.On, junk.consentSchedule)
        assertEquals(AutoScopeState.NotConfirmed, junk.consentDocker)
        assertEquals(AutoNext.Now, junk.next)
        assertEquals("runs_as_root", junk.lastSkip?.reason)
        assertEquals("2026-12-28T09:00:00Z", junk.lastFinished)
        assertEquals(JunkRunning(3, "sampling"), junk.running)
        assertEquals(listOf(JunkRecord(2, "2026-12-28T09:00:00Z", false, 2, 1, 4096)), junk.history)
        assertEquals(10L, junk.termSecs)
        assertTrue(junk.supported)
        assertFalse("a run is going", junkCanRunNow(junk))
        assertTrue(junkCanRunNow(junk.copy(running = null)))
    }

    @Test
    fun flags_alone_and_an_older_computer_read_as_such() {
        val flags = JSONObject("""{"setting": "ask", "junk": {"every_minutes": 0, "docker": false}}""").toCleanupView().junk!!
        assertFalse(flags.whole)
        assertFalse(junkCanRunNow(flags))
        assertTrue("no platform field reads as supported", flags.supported)
        assertNull(JSONObject("""{"setting": "ask"}""").toCleanupView().junk)
        val other = JSONObject("""{"every_minutes": 15, "docker": false, "consent": {"schedule": "on"}, "platform": "unsupported"}""")
        assertFalse(junkCanRunNow(other.toCleanupJunk()))
    }

    @Test
    fun bodies_carry_the_interval_or_docker_off_and_the_nonce() {
        assertEquals("""{"every_minutes":60}""", junkChangeBody(JunkChange.EveryMinutes(60)).toString())
        val off = junkChangeBody(JunkChange.DockerOff, "n1")
        assertEquals(false, off.get("docker"))
        assertEquals("n1", off.getString("confirm"))
        assertEquals(2, off.length())
        assertEquals("""{"every_minutes":0}""", junkChangeBody(JunkChange.EveryMinutes(0)).toString())
        assertThrows(IllegalArgumentException::class.java) { junkChangeBody(JunkChange.EveryMinutes(5)) }
        assertEquals(60, JSONObject("""{"started": true, "second_look_secs": 60}""").toJunkStarted().secondLookSecs)
    }

    @Test
    fun a_junk_confirm_reads_what_it_stops_and_refusals_have_their_words() {
        val body = JSONObject(
            """{"error": "confirm_needed", "nonce": "abc", "scopes": ["schedule"], "expires_in": 120,
               "text": {"title": "Turn on?", "stops": ["Every 15 minutes"], "never": ["Never a pane"]}}""",
        )
        val ask = autoConfirmOf(ApiError(409, "confirm_needed", "", body))!!
        assertEquals(listOf("Every 15 minutes"), ask.deletes)
        assertEquals(listOf("Never a pane"), ask.never)
        fun refusal(status: Int, word: String) = autoRefusal(ApiError(status, word, "", JSONObject().put("reason", word)))
        assertEquals(AutoRefusal.DockerAtComputer, refusal(403, "docker_at_computer"))
        assertEquals(AutoRefusal.RunsAsRoot, refusal(409, "runs_as_root"))
        assertEquals(AutoRefusal.Unsupported, refusal(409, "unsupported"))
        assertEquals(AutoRefusal.Failed, autoRefusal(IOException("down")))
    }
}
