package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PcControlTest {
    @Test
    fun parsesFullPcAppStateWithDeduplicatedThemesAndCaffeine() {
        val raw = JSONObject()
            .put("sidebar_visible", false)
            .put("status_bar_visible", false)
            .put("zen_mode", true)
            .put("ide_mode", true)
            .put("explorer_visible", false)
            .put("fullscreen", true)
            .put("interface", "app")
            .put("font_size", 16.5)
            .put("theme", "Nord")
            .put("themes", JSONArray(listOf("Default", " Nord ", "Nord", "", "Dracula")))
            .put("caffeine", "until_agents_finish")
            .put("focused_host", "Workstation")

        val parsed = raw.toPcAppState()
        assertFalse(parsed.sidebarVisible)
        assertFalse(parsed.statusBarVisible)
        assertTrue(parsed.zenMode)
        assertTrue(parsed.ideMode)
        assertFalse(parsed.explorerVisible)
        assertTrue(parsed.fullscreen)
        assertEquals("app", parsed.interfaceMode)
        assertEquals(16.5f, parsed.fontSize, 0.01f)
        assertEquals("Nord", parsed.theme)
        assertEquals(listOf("Default", "Nord", "Dracula"), parsed.themes)
        assertEquals(CaffeineMode.UntilAgentsFinish, parsed.caffeine)
        assertEquals("Workstation", parsed.focusedHost)
    }

    @Test
    fun parsesEmptyPayloadWithSafeDefaults() {
        val parsed = JSONObject().toPcAppState()
        assertTrue(parsed.sidebarVisible)
        assertTrue(parsed.statusBarVisible)
        assertFalse(parsed.zenMode)
        assertFalse(parsed.ideMode)
        assertFalse(parsed.explorerVisible)
        assertFalse(parsed.fullscreen)
        assertEquals("terminal", parsed.interfaceMode)
        assertEquals(14f, parsed.fontSize, 0.01f)
        assertEquals("Default", parsed.theme)
        assertTrue(parsed.themes.isEmpty())
        assertEquals(CaffeineMode.Off, parsed.caffeine)
        assertNull(parsed.focusedHost)
    }

    @Test
    fun deskCommandsAreUniqueLowercaseSnakeCaseAndNonDestructive() {
        val wires = Desk.entries.map { it.wire }
        assertEquals(wires.size, wires.distinct().size)
        val validWire = Regex("^[a-z][a-z0-9_]*$")
        wires.forEach { wire ->
            assertTrue("Invalid Desk wire name: $wire", validWire.matches(wire))
            assertFalse("Unexpected destructive command: $wire", wire.startsWith("close_"))
            assertFalse(wire == "quit" || wire == "detach" || wire == "remove_worktree")
        }
    }
}
