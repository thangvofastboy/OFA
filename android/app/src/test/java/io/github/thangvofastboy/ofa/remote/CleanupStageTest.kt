package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CleanupStageTest {
    private val scan = CleanupScan(42, "7")
    private val oldReport = CleanupReport(listOf(CleanupFreed("caches", CleanupSize(1, true))), emptyList(), 0, emptyList())
    private val newReport = oldReport.copy(freed = listOf(CleanupFreed("dev_caches", CleanupSize(9, true))))

    private fun view(
        phase: CleanupPhase?,
        setting: CleanupSetting? = CleanupSetting.ConfirmOnPhone,
        report: CleanupReport? = oldReport,
        refused: CleanupRefused? = null,
    ) = CleanupView(setting, phase, scan, emptyList(), emptyMap(), report, refused)

    @Test
    fun anotherSettingOrAnUnknownWordSeparatesAskFromOff() {
        assertEquals(CleanupStage.AskOnly, cleanupStage(view(CleanupPhase.Report, CleanupSetting.Ask), null))
        assertFalse(CleanupStage.AskOnly.polls)
        assertEquals(CleanupStage.Off, cleanupStage(view(CleanupPhase.Report, CleanupSetting.Off), null))
        assertFalse(CleanupStage.Off.polls)
        assertEquals(CleanupStage.Outdated, cleanupStage(view(CleanupPhase.Report, null), null))
    }

    @Test
    fun aFinishedScanIsReviewedAndAClosedDrawerIsClosed() {
        assertEquals(CleanupStage.Review, cleanupStage(view(CleanupPhase.Report), null))
        assertEquals(CleanupStage.Closed, cleanupStage(view(CleanupPhase.Closed), null))
        assertEquals(CleanupStage.Closed, cleanupStage(view(CleanupPhase.Report).copy(scan = null), null))
        assertEquals(CleanupStage.Closed, cleanupStage(view(null), null))
    }

    @Test
    fun theCountdownAndTheRunPoll() {
        val starting = cleanupStage(view(CleanupPhase.Starting(8, "Pixel")), CleanupSent(scan, oldReport))
        assertEquals(CleanupStage.Starting(8, "Pixel"), starting)
        assertTrue(starting.polls)
        val running = cleanupStage(view(CleanupPhase.Removing("rm -rf x", 1, 3)), CleanupSent(scan, oldReport))
        assertEquals(CleanupStage.Running("rm -rf x", 1, 3), running)
        assertTrue(running.polls)
        assertTrue(cleanupStage(view(CleanupPhase.Scanning), null).polls)
        assertFalse(cleanupStage(view(CleanupPhase.Report), null).polls)
    }

    @Test
    fun aNewReportAfterASendIsThisPhonesRunEvenWhileRescanning() {
        val sent = CleanupSent(scan, oldReport)
        assertEquals(CleanupStage.Report(newReport), cleanupStage(view(CleanupPhase.Report, report = newReport), sent))
        assertEquals(CleanupStage.Report(newReport), cleanupStage(view(CleanupPhase.Scanning, report = newReport), sent))
        assertEquals(CleanupStage.Report(newReport), cleanupStage(view(CleanupPhase.Report, report = newReport), CleanupSent(scan, null)))
    }

    @Test
    fun theSameReportAfterASendMeansItDidNotRun() {
        val refused = CleanupRefused("14:05", "changed", "Pixel", "the list changed; review it again")
        val sent = CleanupSent(scan, oldReport)
        assertEquals(CleanupStage.Stopped(refused), cleanupStage(view(CleanupPhase.Report, refused = refused), sent))
        assertEquals(CleanupStage.Stopped(null), cleanupStage(view(CleanupPhase.Closed), sent))
        // An earlier report is never shown as this phone's run.
        assertEquals(CleanupStage.Review, cleanupStage(view(CleanupPhase.Report), null))
    }

    @Test
    fun aFailedScanSaysWhy() {
        assertEquals(CleanupStage.Failed("disk"), cleanupStage(view(CleanupPhase.Failed("disk")), null))
    }

    @Test
    fun theOverviewReadsThePhoneCleanupSetting() {
        val overview = org.json.JSONObject("""{"cleanup_request": true, "phone_cleanup": "confirm_on_phone"}""").toOverview()
        assertEquals(CleanupSetting.ConfirmOnPhone, overview.phoneCleanup)
        assertEquals(null, org.json.JSONObject("""{"cleanup_request": true}""").toOverview().phoneCleanup)
    }
}
