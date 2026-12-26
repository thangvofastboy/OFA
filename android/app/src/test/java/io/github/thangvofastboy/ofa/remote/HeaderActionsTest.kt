package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HeaderActionsTest {
    @Test
    fun narrowTerminalOrChatHeaderDropsExit() {
        assertFalse(exitInHeader(360, termOrChat = true))
    }

    @Test
    fun wideHeaderKeepsExit() {
        assertTrue(exitInHeader(400, termOrChat = true))
        assertTrue(exitInHeader(800, termOrChat = false))
    }

    @Test
    fun otherTabsKeepExit() {
        assertTrue(exitInHeader(360, termOrChat = false))
    }
}
