package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TabRenameTest {
    @Test
    fun theNameIsTrimmed() {
        assertEquals("Build box", tabName("  Build box \n"))
    }

    @Test
    fun anEmptyNameIsRefused() {
        assertNull(tabName(""))
        assertNull(tabName(" \t "))
    }

    @Test
    fun controlCharactersAreRefused() {
        assertNull(tabName("a\nb"))
        assertNull(tabName("a\u001b[31mb"))
        assertNull(tabName("a\u007fb"))
    }

    @Test
    fun theLimitCountsCharactersLikeTheComputerDoes() {
        assertEquals("x".repeat(MAX_TAB_NAME), tabName("x".repeat(MAX_TAB_NAME)))
        assertNull(tabName("x".repeat(MAX_TAB_NAME + 1)))
        // An emoji is two UTF-16 units but one character: 64 of them are allowed.
        val emoji = "😀".repeat(MAX_TAB_NAME)
        assertEquals(emoji, tabName(emoji))
        assertNull(tabName(emoji + "x"))
        assertEquals("đ".repeat(MAX_TAB_NAME), tabName("đ".repeat(MAX_TAB_NAME)))
    }

    @Test
    fun aTooLongNameIsToldApartFromOtherRefusals() {
        assertEquals(true, tabNameTooLong("x".repeat(MAX_TAB_NAME + 1)))
        assertEquals(false, tabNameTooLong("x".repeat(MAX_TAB_NAME)))
        assertEquals(false, tabNameTooLong("a\nb"))
        assertEquals(false, tabNameTooLong(" ".repeat(MAX_TAB_NAME + 5)))
    }

    @Test
    fun theTabAnAgentSitsInIsFoundByIdOnly() {
        val tab = Tab("t_1", "w_1", 1, "Build", "idle", false)
        val agent = agentIn("t_1")
        assertEquals(tab, tabOf(agent, listOf(Tab("t_2", "w_1", 2, "Other", "idle", false), tab)))
        assertNull(tabOf(agentIn("t_9"), listOf(tab)))
        assertNull(tabOf(agentIn(""), listOf(Tab("", "w_1", 1, "No id", "idle", false))))
    }

    private fun agentIn(tabId: String) = Agent("p1", "w1", "claude", null, "idle", false, tabId = tabId)

    @Test
    fun aWorkspaceIsRenamedByItsIdOnItsHost() {
        val workspace = Workspace("w_1", "web", null, "idle", true, hostId = "desk")
        val tab = renamable(workspace)!!
        assertEquals(listOf("w_1", "web", "desk"), listOf(tab.id, tab.label, tab.hostId))
        assertEquals(null, renamable(workspace.copy(id = null)))
        assertEquals(null, renamable(workspace.copy(id = "")))
    }
}
