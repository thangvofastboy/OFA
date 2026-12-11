package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class CleanupModelsTest {
    private val full = """
        {
          "setting": "confirm_on_phone",
          "state": {"state": "report", "last_removal": null, "report": {}},
          "scan": {"id": 42, "window": "w-abc"},
          "lines": [
            {"id": 7, "group": "dev_caches", "kind": "dev_cache", "name": "npm", "size": {"bytes": 2048, "exact": true}, "ticked": true, "phone": true},
            {"id": 9, "group": "temp_files", "kind": "trash", "name": "Trash", "size": {"bytes": 10, "exact": false}, "ticked": false, "phone": true},
            {"id": 11, "group": "apt_cache", "kind": "apt_cache", "name": "apt", "size": {"bytes": 99, "exact": true}, "ticked": true, "phone": false}
          ],
          "more": {"dev_caches": 3},
          "refused": {"at": "14:05", "code": "changed", "device": "Pixel", "message": "the list changed; review it again"},
          "report": {
            "freed": [{"group": "dev_caches", "size": {"bytes": 5000, "exact": true}}],
            "skipped": [{"name": "old", "reason": "changed"}],
            "more_skipped": 4,
            "space": [{"mount": "/", "before": 1, "after": 2}]
          }
        }
    """.trimIndent()

    @Test
    fun theContractsFullReplyIsRead() {
        val view = JSONObject(full).toCleanupView()
        assertEquals(CleanupSetting.ConfirmOnPhone, view.setting)
        assertEquals(CleanupPhase.Report, view.phase)
        assertEquals(CleanupScan(42, "w-abc"), view.scan)
        assertEquals(3, view.lines.size)
        assertEquals(CleanupLine(7, "dev_caches", "dev_cache", "npm", CleanupSize(2048, true), ticked = true, phone = true), view.lines[0])
        assertEquals(mapOf("dev_caches" to 3), view.more)
        val report = view.report!!
        assertEquals(CleanupFreed("dev_caches", CleanupSize(5000, true)), report.freed.single())
        assertEquals(CleanupSkipped("old", "changed"), report.skipped.single())
        assertEquals(CleanupSpace("/", 1, 2), report.space.single())
        assertEquals(4, report.moreSkipped)
        assertEquals(CleanupRefused("14:05", "changed", "Pixel", "the list changed; review it again"), view.refused)
    }

    @Test
    fun anAskReplyCarriesOnlyTheSetting() {
        val view = JSONObject("""{"setting": "ask"}""").toCleanupView()
        assertEquals(CleanupSetting.Ask, view.setting)
        assertNull(view.phase)
        assertNull(view.scan)
        assertTrue(view.lines.isEmpty())
        assertNull(view.report)
        assertNull(view.refused)
    }

    @Test
    fun nullScanAndReportAreAbsent() {
        val view = JSONObject("""{"setting": "off", "state": {"state": "closed"}, "scan": null, "lines": [], "more": {}, "report": null}""").toCleanupView()
        assertEquals(CleanupSetting.Off, view.setting)
        assertEquals(CleanupPhase.Closed, view.phase)
        assertNull(view.scan)
        assertNull(view.report)
    }

    @Test
    fun anUnknownSettingIsNotGuessed() {
        assertNull(JSONObject("""{"setting": "future"}""").toCleanupView().setting)
        assertNull(JSONObject("{}").toCleanupView().setting)
    }

    @Test
    fun phasesAreRead() {
        fun phase(json: String) = JSONObject(json).toCleanupPhase()
        assertEquals(CleanupPhase.Scanning, phase("""{"state": "scanning", "step": null}"""))
        assertEquals(CleanupPhase.Starting(7, "Pixel"), phase("""{"state": "starting", "starts_in": 7, "device": "Pixel"}"""))
        assertEquals(
            CleanupPhase.Removing("rm -rf x", 1, 4),
            phase("""{"state": "removing", "command": "rm -rf x", "current": null, "done": 1, "stage": "caches", "total": 4}"""),
        )
        assertEquals(CleanupPhase.Failed("boom"), phase("""{"state": "failed", "message": "boom", "reason": "x"}"""))
        assertEquals(CleanupPhase.Other("paused"), phase("""{"state": "paused"}"""))
    }

    @Test
    fun linesPastTheCapAreDropped() {
        val lines = (0 until 350).joinToString(",") { """{"id": $it, "group": "caches", "kind": "k", "name": "n$it", "ticked": false, "phone": true}""" }
        val view = JSONObject("""{"setting": "confirm_on_phone", "more": {"caches": 2}, "lines": [$lines]}""").toCleanupView()
        assertEquals(CLEANUP_MAX_LINES, view.lines.size)
        assertEquals(mapOf("caches" to 52), view.more)
    }

    @Test
    fun aLineWithoutAnIdOrNameIsSkippedAndOneWithoutPhoneIsLeftToTheComputer() {
        val view = JSONObject(
            """{"lines": [{"group": "caches", "name": "a"}, {"id": 1, "group": "caches"}, {"id": 2, "group": "caches", "name": "b"}]}""",
        ).toCleanupView()
        assertEquals(listOf(2L), view.lines.map { it.id })
        assertFalse(view.lines.single().phone)
    }

    @Test
    fun ticksStartAtTheComputersDefaultsForPhoneLinesOnly() {
        val lines = JSONObject(full).toCleanupView().lines
        val ticks = CleanupTicks.defaults(lines)
        assertEquals(setOf(7L), ticks.ticked)
        assertEquals(listOf(7L), ticks.selected(lines).map { it.id })
    }

    @Test
    fun togglingFlipsAPhoneLineAndNeverATickOnALockedOne() {
        val lines = JSONObject(full).toCleanupView().lines
        var ticks = CleanupTicks.defaults(lines)
        ticks = ticks.toggle(lines[1])
        assertEquals(setOf(7L, 9L), ticks.ticked)
        ticks = ticks.toggle(lines[0])
        assertEquals(setOf(9L), ticks.ticked)
        assertEquals(ticks, ticks.toggle(lines[2]))
    }

    @Test
    fun theTotalSumsTheTickedLinesAndIsInexactWhenAnySizeIs() {
        val lines = JSONObject(full).toCleanupView().lines
        assertEquals(CleanupSize(2048, true), cleanupTotal(lines.filter { it.id == 7L }))
        assertEquals(CleanupSize(2058, false), cleanupTotal(lines.filter { it.phone }))
        assertEquals(CleanupSize(0, true), cleanupTotal(emptyList()))
    }

    @Test
    fun theRemoveBodyHasTheScanWindowAndIds() {
        val body = cleanupRemoveBody(CleanupScan(42, "w-abc"), listOf(7L, 9L))
        assertEquals(42L, body.getLong("scan"))
        assertEquals("w-abc", body.getString("window"))
        assertEquals(listOf(7L, 9L), List(body.getJSONArray("ids").length()) { body.getJSONArray("ids").getLong(it) })
    }

    @Test
    fun theRemoveBodyRefusesNoIdsAndTooMany() {
        val scan = CleanupScan(1, "w")
        assertThrows(IllegalArgumentException::class.java) { cleanupRemoveBody(scan, emptyList()) }
        assertThrows(IllegalArgumentException::class.java) { cleanupRemoveBody(scan, (0L..CLEANUP_MAX_LINES).toList()) }
        cleanupRemoveBody(scan, (0L until CLEANUP_MAX_LINES).toList())
    }

    @Test
    fun theCancelBodyHasNoIds() {
        val body = cleanupScanBody(CleanupScan(3, "w"))
        assertFalse(body.has("ids"))
        assertEquals(3L, body.getLong("scan"))
    }

    @Test
    fun aStartedReplyHasItsDelay() {
        assertEquals(CleanupStarted(10), JSONObject("""{"started": true, "starts_in": 10}""").toCleanupStarted())
    }

    @Test
    fun refusalsEachHaveTheirOwnCase() {
        assertEquals(CleanupRefusal.Outdated, cleanupRefusal(ApiError(404, "not_found", "no route")))
        assertEquals(CleanupRefusal.NotAllowed, cleanupRefusal(ApiError(403, "not_allowed", "off")))
        assertEquals(CleanupRefusal.Disabled, cleanupRefusal(ApiError(403, "cleanup_disabled", "off")))
        assertEquals(CleanupRefusal.NeedsSecret, cleanupRefusal(ApiError(403, "terminal_secret", "key")))
        assertEquals(CleanupRefusal.NoSecretSet, cleanupRefusal(ApiError(403, "terminal_network", "set a secret")))
        assertEquals(CleanupRefusal.NotLocal, cleanupRefusal(ApiError(409, "not_local", "other session")))
        assertEquals(CleanupRefusal.BadRequest, cleanupRefusal(ApiError(400, "bad_request", "empty")))
        assertEquals(CleanupRefusal.Changed, cleanupRefusal(ApiError(409, "changed", "stale")))
        assertEquals(CleanupRefusal.Busy, cleanupRefusal(ApiError(409, "busy", "running")))
        assertEquals(CleanupRefusal.NothingPending, cleanupRefusal(ApiError(409, "nothing_pending", "went ahead")))
        assertEquals(CleanupRefusal.TooSoon, cleanupRefusal(ApiError(429, "too_soon", "wait")))
        assertEquals(CleanupRefusal.Failed, cleanupRefusal(ApiError(400, "bad", "bad")))
        assertEquals(CleanupRefusal.Failed, cleanupRefusal(IOException("timeout")))
    }

    @Test
    fun theCleanUpScreenIsOfferedOnlyWhereThePhonePicksAndTheComputerIsReached() {
        fun overview(setting: CleanupSetting?) =
            JSONObject("{}").toOverview().copy(phoneCleanup = setting)
        assertTrue(cleanupOnPhone(overview(CleanupSetting.ConfirmOnPhone), online = true))
        assertFalse(cleanupOnPhone(overview(CleanupSetting.ConfirmOnPhone), online = false))
        assertFalse(cleanupOnPhone(overview(CleanupSetting.Ask), online = true))
        assertFalse(cleanupOnPhone(null, online = true))
    }
}
