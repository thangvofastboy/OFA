package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class ChipLabelTest {
    private val agent = Agent("p1", "w1", "claude", null, "working", true, tabId = "t1")

    @Test
    fun namesTheChipAfterItsTab() {
        assertEquals("api · claude", chipLabel(agent, listOf(Tab("t1", "w1", 1, "api", "working", true))))
    }

    @Test
    fun fallsBackToTheAgentWithoutATabName() {
        assertEquals("claude", chipLabel(agent, listOf(Tab("t1", "w1", 1, " ", "working", true))))
        assertEquals("claude", chipLabel(agent.copy(tabId = ""), emptyList()))
    }
}
