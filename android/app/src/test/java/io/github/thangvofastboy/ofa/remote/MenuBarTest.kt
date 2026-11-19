package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MenuBarTest {
    @Test
    fun navKeysAreTheBuiltInDefinitions() {
        assertEquals(listOf("up", "down", "left", "right", "enter", "esc", "tab"), NAV_KEYS.map { it.id })
    }

    @Test
    fun focusOverlaysWithoutTouchingTheUsersChoices() {
        val raw = TermOptions(paneOnly = false, zen = false, focus = true)
        val shown = raw.shown()
        assertTrue(shown.paneOnly && shown.zen)
        assertFalse(raw.paneOnly || raw.zen)
        assertEquals(raw, TermOptions(paneOnly = false, focus = false).shown().copy(focus = true).copy(paneOnly = false))
    }

    @Test
    fun turningFocusOffRestoresTheUsersChoices() {
        val raw = TermOptions(paneOnly = false, zen = false, focus = true)
        val back = applyEdit(raw, raw.shown(), raw.shown().copy(focus = false))
        assertEquals(raw.copy(focus = false), back)
    }

    @Test
    fun editingPaneOnlyWhileFocusedTurnsFocusOffFirst() {
        val raw = TermOptions(paneOnly = true, zen = false, focus = true)
        val shown = raw.shown()
        val out = applyEdit(raw, shown, shown.copy(paneOnly = false))
        assertEquals(TermOptions(paneOnly = false, zen = false, focus = false), out)
    }

    @Test
    fun editingZenWhileFocusedKeepsThePaneChoice() {
        val raw = TermOptions(paneOnly = false, zen = false, focus = true)
        val shown = raw.shown()
        val out = applyEdit(raw, shown, shown.copy(zen = false))
        assertEquals(TermOptions(paneOnly = false, zen = false, focus = false), out)
    }

    @Test
    fun otherEditsWhileFocusedKeepFocus() {
        val raw = TermOptions(paneOnly = false, zen = false, focus = true)
        val shown = raw.shown()
        val out = applyEdit(raw, shown, shown.copy(wrap = true))
        assertEquals(raw.copy(wrap = true), out)
    }

    @Test
    fun withoutFocusEditsPassThrough() {
        val raw = TermOptions(paneOnly = true)
        assertEquals(raw.copy(zen = true), applyEdit(raw, raw.shown(), raw.copy(zen = true)))
    }
}
