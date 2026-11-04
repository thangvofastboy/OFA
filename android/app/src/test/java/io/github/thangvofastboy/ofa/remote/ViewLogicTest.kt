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
        assertEquals("work · 5h 34% · 7d 12%", usageHeadline(overview(profiles = profiles)))
        val usage = Usage(listOf(Provider("Claude", "Max", null, listOf(UsageWindow("Session", 20f, null), UsageWindow("Weekly", 5f, null)))), null, null)
        assertEquals("5h 20% · 7d 5%", usageHeadline(overview(usage = usage)))
        assertNull(usageHeadline(overview()))
        assertNull(usageHeadline(null))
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
}
