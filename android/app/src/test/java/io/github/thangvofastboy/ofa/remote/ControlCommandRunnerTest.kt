package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ControlCommandRunnerTest {
    @Test
    fun parseWindowListHandlesTopLevelArrayAndWrappedObject() {
        val raw = JSONArray().put(
            JSONObject()
                .put("id", 7)
                .put("title", "OFA - main")
                .put("active", true)
                .put("fullscreen", false)
                .put("width", 1440.0)
                .put("height", 900.0)
                .put("workspace", "w_1")
                .put(
                    "hosts",
                    JSONArray().put(
                        JSONObject().put("id", "local").put("label", "This PC").put("status", "online"),
                    ),
                ),
        )
        val parsed = parseWindowList(Relayed.Ran(JSONObject(), raw))
        assertEquals(1, parsed.size)
        assertEquals(7L, parsed[0].id)
        assertEquals("OFA - main", parsed[0].title)
        assertTrue(parsed[0].active)
        assertEquals(1440, parsed[0].width)
        assertEquals(900, parsed[0].height)
        assertEquals("w_1", parsed[0].workspace)
        assertEquals(listOf("This PC (online)"), parsed[0].hosts)

        val wrapped = parseWindowList(Relayed.Ran(JSONObject().put("windows", raw)))
        assertEquals(parsed, wrapped)
        assertTrue(parseWindowList(Relayed.Ran(JSONObject())).isEmpty())
    }

    @Test
    fun windowArgBuildersValidateIdsAndSessionNames() {
        assertEquals(listOf("window", "new"), windowNewArgs("   "))
        assertEquals(listOf("window", "new", "--session", "dev"), windowNewArgs(" dev "))
        assertNull(windowNewArgs("bad\nname"))
        assertNull(windowNewArgs("x".repeat(65)))

        assertEquals(listOf("window", "focus", "3"), windowFocusArgs(3))
        assertNull(windowFocusArgs(0))
        assertEquals(listOf("window", "close", "9"), windowCloseArgs(9))
        assertNull(windowCloseArgs(-1))
    }

    @Test
    fun parseCommandWordsHandlesQuotesEscapesAndBounds() {
        assertEquals(listOf("tab", "list"), parseCommandWords("  tab   list "))
        assertEquals(listOf("notes", "set", "hello world"), parseCommandWords("""notes set "hello world""""))
        assertEquals(listOf("notes", "set", "it's ok"), parseCommandWords("notes set \"it's ok\""))
        assertEquals(listOf("a", "b c"), parseCommandWords("a b\\ c"))
        assertNull(parseCommandWords("   "))
        assertNull(parseCommandWords("""notes set "unclosed"""))
        assertNull(parseCommandWords("trailing\\"))
        assertNull(parseCommandWords("bad\u0007cmd"))
        assertNull(parseCommandWords(List(MAX_CONTROL_WORDS + 1) { "x" }.joinToString(" ")))
    }

    @Test
    fun formatControlOutputBoundsLargePayloads() {
        assertEquals("OK", formatControlOutput(Relayed.Ran(JSONObject())))
        val huge = JSONObject().put("blob", "a".repeat(MAX_CONTROL_OUTPUT_CHARS + 500))
        val formatted = formatControlOutput(Relayed.Ran(huge))
        assertTrue(formatted.length <= MAX_CONTROL_OUTPUT_CHARS + 2)
        assertTrue(formatted.endsWith("…"))
    }
}
