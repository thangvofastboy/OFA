package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException
import java.time.ZoneOffset

class CleanupAutoTest {
    private val whole = """
        {
          "setting": "confirm_on_phone",
          "auto": {
            "after_scan": true, "every_hours": 24, "ssh": true,
            "consent": {"after_scan": "on", "schedule": "not_confirmed", "ssh": "off"},
            "next_due": {"state": "at", "at": "2026-12-27T08:00:00Z", "grace": true},
            "last_skip": {"at": "2026-12-26T08:00:00Z", "reason": "on_battery"},
            "delay_secs": 300, "max_gib": 20, "state_file": "other_version",
            "running": {"run": 9, "phase": "countdown", "host": null, "trigger": {"by": "phone_run_now", "device_id": "a1"}, "countdown_left": 7},
            "history": [
              {"at": "2026-12-26T09:00:00Z", "id": 4, "kind": "files", "outcome": "done", "result": {"kind": "files", "freed": 2048, "left": 1, "removed": 3}, "trigger": {"by": "schedule"}, "items": [], "more": 0, "host": null},
              {"at": "2026-12-26T10:00:00Z", "id": 5, "kind": "processes", "outcome": "done", "result": {"kind": "processes", "left": 0, "stopped": 1}, "trigger": {"by": "schedule"}},
              {"at": "2026-12-26T11:00:00Z", "id": 6, "kind": "files", "outcome": "cancelled", "result": {"kind": "files", "freed": 0, "left": 0, "removed": 0}, "trigger": {"by": "after_scan"}}
            ]
          }
        }
    """.trimIndent()

    @Test
    fun the_whole_view_reads_consent_next_run_skip_running_and_files_history() {
        val auto = JSONObject(whole).toCleanupView().auto!!
        assertTrue(auto.whole)
        assertTrue(auto.afterScan)
        assertEquals(24L, auto.everyHours)
        assertTrue(auto.ssh)
        assertEquals(AutoScopeState.On, auto.consentAfterScan)
        assertEquals(AutoScopeState.NotConfirmed, auto.consentSchedule)
        assertEquals(AutoScopeState.Off, auto.consentSsh)
        assertEquals(AutoNext.At("2026-12-27T08:00:00Z", grace = true), auto.next)
        assertEquals(AutoSkip("2026-12-26T08:00:00Z", "on_battery"), auto.lastSkip)
        assertEquals(AutoRunning(9, "countdown", null, "phone_run_now", 7), auto.running)
        // Only the files job is listed.
        assertEquals(listOf(4L, 6L), auto.history.map { it.id })
        assertEquals(AutoRecord(4, "2026-12-26T09:00:00Z", false, "schedule", 3, 1, 2048), auto.history[0])
        assertTrue(auto.history[1].cancelled)
        assertEquals(300L, auto.delaySecs)
        assertEquals(20L, auto.maxGib)
        assertTrue(auto.stateOtherVersion)
    }

    @Test
    fun the_flags_alone_are_not_the_whole_view_and_no_field_is_no_auto() {
        val flags = JSONObject("""{"setting": "ask", "auto": {"after_scan": false, "every_hours": 0, "ssh": false}}""")
            .toCleanupView().auto!!
        assertFalse(flags.whole)
        assertEquals(AutoScopeState.Unknown, flags.consentSchedule)
        assertNull(flags.running)
        assertNull(JSONObject("""{"setting": "ask"}""").toCleanupView().auto)
        assertEquals(AutoScopeState.Unknown, autoScopeState("future"))
    }

    @Test
    fun run_now_is_offered_only_for_a_confirmed_schedule_with_nothing_running() {
        val on = CleanupAuto(false, 24, false, whole = true, consentSchedule = AutoScopeState.On)
        assertTrue(autoCanRunNow(on))
        assertFalse(autoCanRunNow(on.copy(everyHours = 0)))
        assertFalse(autoCanRunNow(on.copy(consentSchedule = AutoScopeState.NotConfirmed)))
        assertFalse(autoCanRunNow(on.copy(whole = false)))
        assertFalse(autoCanRunNow(on.copy(running = AutoRunning(1, "scanning", null, null, null))))
    }

    @Test
    fun the_interval_presets_and_custom_hours_stay_within_the_computer_s_bounds() {
        assertEquals(AutoInterval.Off, AutoInterval.of(0))
        assertEquals(AutoInterval.Daily, AutoInterval.of(24))
        assertEquals(AutoInterval.ThreeDays, AutoInterval.of(72))
        assertEquals(AutoInterval.Weekly, AutoInterval.of(168))
        assertEquals(AutoInterval.Custom(48), AutoInterval.of(48))
        assertEquals(6L, autoCustomHours(" 6 "))
        assertEquals(2160L, autoCustomHours("2160"))
        assertNull(autoCustomHours("5"))
        assertNull(autoCustomHours("2161"))
        assertNull(autoCustomHours("0"))
        assertNull(autoCustomHours("abc"))
    }

    @Test
    fun the_bodies_carry_the_change_the_nonce_and_never_ssh() {
        val on = autoChangeBody(AutoChange.AfterScan(true))
        assertEquals(setOf("after_scan"), on.keys().asSequence().toSet())
        assertTrue(on.getBoolean("after_scan"))
        val confirmed = autoChangeBody(AutoChange.EveryHours(72), confirm = "n1")
        assertEquals(setOf("every_hours", "confirm"), confirmed.keys().asSequence().toSet())
        assertEquals(72L, confirmed.getLong("every_hours"))
        assertEquals("n1", confirmed.getString("confirm"))
        assertEquals(0L, autoChangeBody(AutoChange.EveryHours(0)).getLong("every_hours"))
        assertThrows(IllegalArgumentException::class.java) { autoChangeBody(AutoChange.EveryHours(5)) }
        assertEquals(9L, autoCancelBody(9).getLong("run"))
    }

    @Test
    fun a_confirm_needed_reply_gives_the_server_text_and_its_nonce() {
        val body = JSONObject(
            """{"error": "confirm_needed", "confirm_needed": true, "nonce": "abc", "scopes": ["after_scan"],
                "text": {"title": "Turn on?", "deletes": ["caches", ""], "never": ["projects"]}, "expires_in": 120}""",
        )
        val confirm = autoConfirmOf(ApiError(409, "confirm_needed", "m", body))!!
        assertEquals(AutoConfirm("abc", listOf("after_scan"), "Turn on?", listOf("caches"), listOf("projects"), 120), confirm)
        assertNull(autoConfirmOf(ApiError(409, "confirm_needed", "m", JSONObject("""{"error": "confirm_needed"}"""))))
        assertNull(autoConfirmOf(ApiError(409, "busy", "m", body)))
        assertNull(autoConfirmOf(IOException("x")))
    }

    private fun refusal(status: Int, code: String?, reason: String? = null) =
        autoRefusal(ApiError(status, code, "m", JSONObject().apply { reason?.let { put("reason", it) } }))

    @Test
    fun every_code_the_routes_answer_reads_as_its_refusal() {
        assertEquals(AutoRefusal.Disabled, refusal(403, "cleanup_disabled"))
        assertEquals(AutoRefusal.SshAtComputer, refusal(403, "ssh_at_computer"))
        assertEquals(AutoRefusal.NeedsSecret, refusal(403, "terminal_secret"))
        assertEquals(AutoRefusal.NoSecretSet, refusal(403, "terminal_network"))
        assertEquals(AutoRefusal.OtherVersion, refusal(409, "other_version"))
        for ((word, want) in listOf(
            "schedule_off" to AutoRefusal.ScheduleOff,
            "not_confirmed" to AutoRefusal.NotConfirmed,
            "busy" to AutoRefusal.Busy,
            "countdown" to AutoRefusal.Countdown,
            "drawer_open" to AutoRefusal.DrawerOpen,
            "not_local" to AutoRefusal.NotLocal,
            "other_process" to AutoRefusal.OtherProcess,
            "nothing_running" to AutoRefusal.NothingRunning,
        )) {
            assertEquals(word, want, refusal(409, word, word))
        }
        // The reason word wins over the error code.
        assertEquals(AutoRefusal.DrawerOpen, refusal(409, "refused", "drawer_open"))
        assertEquals(AutoRefusal.TooSoon, refusal(429, "too_soon"))
        assertEquals(AutoRefusal.NotAnswered, refusal(504, "unavailable"))
        assertEquals(AutoRefusal.Outdated, refusal(404, null))
        assertEquals(AutoRefusal.Failed, refusal(409, "future"))
        assertEquals(AutoRefusal.Failed, autoRefusal(IOException("x")))
    }

    @Test
    fun a_run_now_reply_keeps_its_countdown_and_the_scan_and_pick_flag() {
        assertEquals(
            AutoStarted(7, 10, afterScanAndPick = true),
            JSONObject("""{"run": 7, "starts_in": 10, "after_scan_and_pick": true}""").toAutoStarted(),
        )
        // An older reply without the flag still waits for the scan and the pick.
        assertTrue(JSONObject("""{"run": 7, "starts_in": 10}""").toAutoStarted().afterScanAndPick)
    }

    @Test
    fun times_show_in_the_phone_s_zone_or_as_sent() {
        val shown = autoLocalTime("2026-12-27T08:05:00Z", ZoneOffset.ofHours(7))
        assertTrue(shown, shown.contains("15:05") || shown.contains("3:05"))
        assertEquals("not a time", autoLocalTime("not a time"))
    }
}
