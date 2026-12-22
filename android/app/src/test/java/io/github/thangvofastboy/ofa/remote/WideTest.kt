package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WideTest {
    @Test
    fun widthPicksLayout() {
        assertFalse(isWide(411, smallestDp = 411))
        assertFalse(isWide(839, smallestDp = 411))
        assertTrue(isWide(840, smallestDp = 411))
        assertTrue(isWide(1280, smallestDp = 411))
    }

    @Test
    fun terminalIsShownBesideAgentsOnlyWhenWide() {
        assertTrue(terminalShown(TERMINAL_TAB, wide = false))
        assertFalse(terminalShown(AGENTS_TAB, wide = false))
        assertTrue(terminalShown(AGENTS_TAB, wide = true))
        assertFalse(terminalShown(0, wide = true))
    }
}
