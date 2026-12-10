package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ViewLogicTest {
    @Test
    fun movingAKeyKeepsEveryOtherInOrderAndClampsAtTheEnds() {
        val keys = listOf("a", "b", "c", "d")
        assertEquals(listOf("b", "a", "c", "d"), keys.moved(1, 0))
        assertEquals(listOf("a", "c", "d", "b"), keys.moved(1, 9))
        assertEquals(keys, keys.moved(7, 0))
    }

    @Test
    fun countdownsReadAsMinutesHoursOrDays() {
        assertEquals("<1m", countdown(30))
        assertEquals("45m", countdown(45 * 60))
        assertEquals("2h 15m", countdown(2 * 3600 + 15 * 60))
        assertEquals("3d 4h", countdown(3 * 86_400 + 4 * 3600))
    }

    private fun overview(usage: Usage? = null, profiles: Profiles? = null) =
        Overview(null, null, 0, null, null, null, false, usage, profiles)

    @Test
    fun theHeaderPrefersTheCurrentProfilesQuotaThenTheStatusBarsUsage() {
        val profiles = Profiles("work", listOf(Profile("work", false, 34.4, 12.0, null), Profile("home", false, 90.0, 50.0, null)))
        assertEquals(HeaderMeters("work", listOf("5h" to 34.4f, "7d" to 12f)), headerMeters(overview(profiles = profiles)))
        val usage = Usage(listOf(Provider("Claude", "Max", null, listOf(UsageWindow("Session", 20f, null), UsageWindow("Weekly", 5f, null)))), null)
        assertEquals(HeaderMeters(null, listOf("5h" to 20f, "7d" to 5f)), headerMeters(overview(usage = usage)))
        assertNull(headerMeters(overview()))
        assertNull(headerMeters(null))
    }

    @Test
    fun theHeaderAddsTheContextAfterTheUsage() {
        val usage = Usage(listOf(Provider("Claude", "Max", null, listOf(UsageWindow("Session", 20f, null)))), null)
        assertEquals(HeaderMeters(null, listOf("5h" to 20f, "ctx" to 9f)), headerMeters(overview(usage = usage).copy(contextPercent = 9f)))
        assertEquals(HeaderMeters(null, listOf("ctx" to 85f)), headerMeters(overview().copy(contextPercent = 85f)))
    }

    @Test
    fun metersTurnAmberAt60AndRedAt80LikeTheStatusBar() {
        assertEquals(Level.Ok, usageLevel(59.9f))
        assertEquals(Level.Warn, usageLevel(60f))
        assertEquals(Level.Warn, usageLevel(79.9f))
        assertEquals(Level.Bad, usageLevel(80f))
    }

    @Test
    fun aFileNameIsMadePlainAsciiForItsHeader() {
        assertEquals("anh_chup_man_hinh.jpg", headerName("ảnh chụp màn hình.jpg"))
        assertEquals("Do_an.pdf", headerName("Đồ án.pdf"))
        assertEquals("file", headerName(""))
    }

    @Test
    fun slashCommandsMatchWhatHasBeenTyped() {
        assertEquals(listOf("/compact", "/config", "/context", "/cost"), slashCommands("/co").map { it.first })
        assertEquals(emptyList<String>(), slashCommands("hello").map { it.first })
        assertEquals(emptyList<String>(), slashCommands("/model opus").map { it.first })
    }

    @Test
    fun aMetersShortTagIsSpokenInWords() {
        assertEquals(R.string.meter_5h, meterLabel("5h"))
        assertEquals(R.string.meter_7d, meterLabel("7d"))
        assertEquals(R.string.meter_ctx, meterLabel("ctx"))
        // A provider's own title is read as it is.
        assertNull(meterLabel("Opus"))
    }
}
