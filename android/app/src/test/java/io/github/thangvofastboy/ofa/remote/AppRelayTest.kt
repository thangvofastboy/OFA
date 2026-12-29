package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AppRelayTest {
    @Test
    fun buildsAndBoundsUpdateLogsAndMiscArgs() {
        assertEquals(listOf("update", "status"), updateArgs("status"))
        assertEquals(listOf("update", "check"), updateArgs("check"))
        assertEquals(listOf("update", "install"), updateArgs("install"))
        assertNull(updateArgs("force"))

        assertEquals(listOf("logs", "--lines", "200"), logsArgs(5000))
        assertEquals(listOf("logs", "--lines", "1"), logsArgs(0))
        assertEquals(listOf("db", "list"), dbListArgs())
        assertEquals(listOf("discord", "status"), discordStatusArgs())
        assertEquals(listOf("guard", "status", "--repo", "/src/app"), guardStatusArgs("/src/app"))
        assertNull(guardStatusArgs(""))
    }

    @Test
    fun parsesUpdateStatusAndRedactedLogs() {
        val status = parseUpdateStatus(
            JSONObject("""{"state":"available","latest":"0.2.0","detail":"Ready"}"""),
        )
        assertEquals("available", status.state)
        assertEquals("0.2.0", status.latest)
        assertEquals("Ready", status.detail)

        val lines = parseRedactedLogs(
            JSONObject("""{"lines":["info ok","token=<redacted>"],"redacted":true}"""),
        )
        assertEquals(listOf("info ok", "token=<redacted>"), lines)
    }
}
