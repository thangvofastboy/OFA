package io.github.thangvofastboy.ofa.remote

import java.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BrowserRemoteTest {
    @Test
    fun buildsAndValidatesRemoteBrowserArgs() {
        assertEquals(listOf("browser", "list"), browserListArgs())
        assertEquals(listOf("browser", "back", "3"), browserBackArgs(3))
        assertEquals(listOf("browser", "forward", "3"), browserForwardArgs(3))
        assertEquals(listOf("browser", "text", "3"), browserTextArgs(3))
        assertEquals(listOf("browser", "close", "3"), browserCloseArgs(3))
        assertEquals(listOf("browser", "screenshot", "3"), browserScreenshotArgs(3))
        assertNull(browserBackArgs(0))
        assertEquals(listOf("browser", "navigate", "3", "https://example.com"), browserNavigateArgs(3, " https://example.com "))
        assertNull(browserNavigateArgs(3, "--bad"))
        assertNull(browserNavigateArgs(3, "https://example.com\n"))
    }

    @Test
    fun parsesTabsTextAndBoundedScreenshots() {
        val tabs = parseBrowserTabs(
            JSONArray("""[{"id":7,"title":"Docs","location":"https://example.com","workspace":"w_1"}]"""),
        )
        assertEquals(1, tabs.size)
        assertEquals(7L, tabs[0].id)
        assertEquals("Docs", tabs[0].title)

        assertEquals("hello", parseBrowserText(JSONObject("""{"id":7,"text":"hello"}""")))

        val raw = byteArrayOf(1, 2, 3, 4)
        val b64 = Base64.getEncoder().encodeToString(raw)
        val shot = parseBrowserScreenshot(JSONObject("""{"tab":7,"mime":"image/png","data_base64":"$b64"}"""))!!
        assertEquals(7L, shot.tabId)
        assertArrayEquals(raw, shot.bytes)

        // Rejects wrong mime or oversized payload.
        assertNull(parseBrowserScreenshot(JSONObject("""{"tab":7,"mime":"image/jpeg","data_base64":"$b64"}""")))
        val huge = "A".repeat(MAX_INLINE_SCREENSHOT_BASE64 + 1)
        assertNull(parseBrowserScreenshot(JSONObject("""{"tab":7,"mime":"image/png","data_base64":"$huge"}""")))
    }
}
