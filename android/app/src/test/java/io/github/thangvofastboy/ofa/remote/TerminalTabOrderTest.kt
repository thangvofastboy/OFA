package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TerminalTabOrderTest {
    private fun order(focusedWorkspace: String, focusedTab: String): List<TerminalTabEntry> {
        val workspaces = listOf(
            Workspace("w_a", "Alpha", "main", "idle", focused = focusedWorkspace == "w_a"),
            Workspace("w_b", "Beta", "main", "idle", focused = focusedWorkspace == "w_b"),
        )
        val tabs = listOf(
            Tab("t_a1", "w_a", 1, "A1", "idle", focused = focusedTab == "t_a1"),
            Tab("t_a2", "w_a", 2, "A2", "idle", focused = focusedTab == "t_a2"),
            Tab("t_b1", "w_b", 1, "B1", "idle", focused = focusedTab == "t_b1"),
        )
        return buildTerminalTabEntries(tabs, emptyList(), workspaces)
    }

    @Test
    fun focusingAnotherTabKeepsTheOrderAndMarksIt() {
        val before = order(focusedWorkspace = "w_a", focusedTab = "t_a1")
        val after = order(focusedWorkspace = "w_b", focusedTab = "t_b1")

        assertEquals(listOf("t_a1", "t_a2", "t_b1"), before.map { it.tab?.id })
        assertEquals(before.map { it.key }, after.map { it.key })
        assertEquals("t_b1", after.single { it.focused }.tab?.id)
    }

    @Test
    fun favouritesStayFirstWhenFocusIsElsewhere() {
        val workspaces = listOf(
            Workspace("w_a", "Alpha", "main", "idle", focused = true),
            Workspace("w_z", "Zulu", "main", "idle", focused = false),
        )
        val tabs = listOf(
            Tab("t_a1", "w_a", 1, "A1", "idle", focused = true),
            Tab("t_z1", "w_z", 1, "Z1", "idle", focused = false),
        )
        val entries = buildTerminalTabEntries(tabs, emptyList(), workspaces, setOf("tab::t_z1"))
        assertEquals(listOf("t_z1", "t_a1"), entries.map { it.tab?.id })
    }

    @Test
    fun sameNamedWorkspacesOnTwoHostsStayInSeparateBlocks() {
        val workspaces = listOf(
            Workspace("w_1", "OFA", "main", "idle", focused = true, hostId = "local"),
            Workspace("w_1", "OFA", "main", "idle", focused = false, hostId = "ssh:box"),
        )
        val tabs = listOf(
            Tab("t_1", "w_1", 1, "L1", "idle", focused = true, hostId = "local"),
            Tab("t_1", "w_1", 1, "B1", "idle", focused = false, hostId = "ssh:box"),
            Tab("t_2", "w_1", 2, "L2", "idle", focused = false, hostId = "local"),
            Tab("t_2", "w_1", 2, "B2", "idle", focused = false, hostId = "ssh:box"),
        )
        val entries = buildTerminalTabEntries(tabs, emptyList(), workspaces)
        assertEquals(listOf("L1", "L2", "B1", "B2"), entries.map { it.primaryTitle })
    }

    @Test
    fun aFocusedTabWhoseShellPaneHasFocusMarksItsFirstAgentRow() {
        val workspaces = listOf(
            Workspace("w_a", "Alpha", "main", "idle", focused = false),
            Workspace("w_b", "Beta", "main", "idle", focused = true),
        )
        val tabs = listOf(
            Tab("t_a1", "w_a", 1, "A1", "idle", focused = false),
            Tab("t_b1", "w_b", 1, "B1", "working", focused = true),
        )
        val agents = listOf(
            Agent("p_b", "w_b", "claude", "Build", "working", focused = false, tabId = "t_b1"),
        )
        val entries = buildTerminalTabEntries(tabs, agents, workspaces)
        assertEquals("p_b", entries.single { it.focused }.agent?.paneId)
        assertEquals("p_b", activeTerminalTabEntry(entries)?.agent?.paneId)
    }
}
