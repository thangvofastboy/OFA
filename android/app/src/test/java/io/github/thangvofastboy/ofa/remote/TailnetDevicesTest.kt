package io.github.thangvofastboy.ofa.remote

import org.json.JSONException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class TailnetDevicesTest {
    @Test
    fun parsesEveryFieldAndKeepsTheOrder() {
        val json = """[
            {"name":"pixel","dns":"pixel.t.ts.net","os":"android","ips":["100.64.0.5","fd7a::5"],"online":true,"lastSeen":0,"self":true},
            {"name":"old-mac","dns":"old-mac.t.ts.net","os":"macOS","ips":["100.64.0.9"],"online":false,"lastSeen":1766450000,"self":false,"extra":1}
        ]"""
        assertEquals(
            listOf(
                TailnetDevice("pixel", "pixel.t.ts.net", "android", listOf("100.64.0.5", "fd7a::5"), online = true, lastSeen = 0, self = true),
                TailnetDevice("old-mac", "old-mac.t.ts.net", "macOS", listOf("100.64.0.9"), online = false, lastSeen = 1766450000, self = false),
            ),
            parseDevices(json),
        )
    }

    @Test
    fun missingFieldsTakeDefaultsAndNonObjectsAreSkipped() {
        assertEquals(
            listOf(TailnetDevice("", "", "", emptyList(), online = false, lastSeen = 0, self = false)),
            parseDevices("""[{}, 3, "x", null]"""),
        )
        assertEquals(emptyList<TailnetDevice>(), parseDevices("[]"))
    }

    @Test
    fun malformedJsonThrows() {
        assertThrows(JSONException::class.java) { parseDevices("{") }
        assertThrows(JSONException::class.java) { parseDevices("""{"name":"x"}""") }
    }

    @Test
    fun osKindGroupsPhonesAndComputers() {
        for (os in listOf("android", "iOS", "ios")) assertEquals(os, OsKind.Phone, osKind(os))
        for (os in listOf("linux", "windows", "macOS", "MACOS")) assertEquals(os, OsKind.Computer, osKind(os))
        for (os in listOf("", "freebsd", "tvOS", "js")) assertEquals(os, OsKind.Other, osKind(os))
    }
}
