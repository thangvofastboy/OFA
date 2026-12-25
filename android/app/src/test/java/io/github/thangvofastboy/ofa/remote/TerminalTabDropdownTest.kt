package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TerminalTabDropdownTest {
    @Test
    fun parsesRichTabFieldsWithSafeFallbacks() {
        val raw = JSONObject().apply {
            put("workspaces", JSONArray())
            put("agents", JSONArray())
            put(
                "tabs",
                JSONArray().apply {
                    put(
                        JSONObject().apply {
                            put("id", "t_1")
                            put("workspace_id", "w_1")
                            put("number", 2)
                            put("label", "Build")
                            put("status", "working")
                            put("focused", true)
                            put("pane_count", 3)
                            put("cwd", "/home/alice/OFA")
                            put("pane_label", "cargo")
                            put("zoomed", true)
                        },
                    )
                    put(
                        JSONObject().apply {
                            put("id", "t_old")
                            put("workspace_id", "w_1")
                            put("number", 1)
                            put("label", "Legacy")
                            put("status", "idle")
                            put("focused", false)
                        },
                    )
                },
            )
        }

        val tabs = raw.toAgents().tabs
        assertEquals(2, tabs.size)
        assertEquals(3, tabs[0].paneCount)
        assertEquals("/home/alice/OFA", tabs[0].cwd)
        assertEquals("cargo", tabs[0].paneLabel)
        assertTrue(tabs[0].zoomed)

        assertEquals(0, tabs[1].paneCount)
        assertNull(tabs[1].cwd)
        assertNull(tabs[1].paneLabel)
        assertFalse(tabs[1].zoomed)
    }

    @Test
    fun buildsShellSingleSplitFallbackAndMultiHostEntries() {
        val workspaces = listOf(
            Workspace("w_other", "Backend", "dev", "idle", focused = false, hostId = "local", hostLabel = "Local"),
            Workspace("w_main", "OFA", "main", "working", focused = true, hostId = "local", hostLabel = "Local"),
            Workspace("w_main", "RemoteWS", "feat", "blocked", focused = false, hostId = "ssh:box", hostLabel = "Box"),
        )
        val tabs = listOf(
            Tab("t_1", "w_other", 1, "Logs", "idle", focused = false, hostId = "local", hostLabel = "Local", paneCount = 1, cwd = "/home/thang/logs", paneLabel = "tail"),
            Tab("t_2", "w_main", 2, "AgentTab", "working", focused = true, hostId = "local", hostLabel = "Local", paneCount = 2, cwd = "/home/thang/Project/OFA", paneLabel = "claude", zoomed = true),
            Tab("t_1", "w_main", 1, "RemoteTab", "blocked", focused = false, hostId = "ssh:box", hostLabel = "Box", paneCount = 1, cwd = "/srv/work/repo"),
        )
        val agents = listOf(
            Agent("p_2a", "w_main", "codex", "Review diff", "working", focused = false, tabId = "t_2", favorite = false, hostId = "local", hostLabel = "Local"),
            Agent("p_2b", "w_main", "claude", "Fix bug", "working", focused = true, tabId = "t_2", favorite = true, hostId = "local", hostLabel = "Local"),
            Agent("p_r1", "w_main", "gemini", "Ask user", "blocked", focused = false, tabId = "t_1", favorite = false, hostId = "ssh:box", hostLabel = "Box"),
            Agent("p_orphan", "w_main", "orphan", "No tab", "idle", focused = false, tabId = "", favorite = false, hostId = "local", hostLabel = "Local"),
        )

        val entries = buildTerminalTabEntries(tabs, agents, workspaces)
        // The favourite p_2b first, then by workspace label: Backend, OFA, RemoteWS.
        assertEquals("p_2b", entries[0].agent?.paneId)
        assertEquals("AgentTab", entries[0].primaryTitle)
        assertEquals("claude · Fix bug", entries[0].secondaryTitle)
        assertEquals("OFA", entries[0].workspace?.label)
        assertTrue(entries[0].focused)
        assertTrue(entries[0].favorite)
        assertTrue(entries[0].zoomed)
        assertEquals(2, entries[0].paneCount)

        assertEquals("Logs", entries[1].primaryTitle)
        assertEquals("p_2a", entries[2].agent?.paneId)
        assertEquals("codex · Review diff", entries[2].secondaryTitle)
        assertEquals("p_orphan", entries[3].agent?.paneId)
        assertNull(entries[3].tab)
        assertEquals("p_r1", entries[4].agent?.paneId)

        // Multi-host: (local, t_1) stays separate from (ssh:box, t_1).
        val localShell = entries.first { it.tab?.id == "t_1" && it.tab.hostId == "local" }
        assertNull(localShell.agent)
        assertEquals("Logs", localShell.primaryTitle)
        assertEquals("tail", localShell.secondaryTitle)
        assertEquals("Backend", localShell.workspace?.label)

        val remoteAgent = entries.first { it.tab?.id == "t_1" && it.tab.hostId == "ssh:box" }
        assertEquals("p_r1", remoteAgent.agent?.paneId)
        assertEquals("RemoteWS", remoteAgent.workspace?.label)
        assertEquals("Box", remoteAgent.hostLabel)

        val active = activeTerminalTabEntry(entries)
        assertEquals(entries[0].key, active?.key)
        assertEquals(1, otherBlockedTabCount(entries, active?.key))
    }

    @Test
    fun shortensUnixHomeAndDeepPaths() {
        assertNull(shortenTabPath(null))
        assertNull(shortenTabPath("   "))
        assertEquals("~/OFA", shortenTabPath("/home/thangvo/OFA"))
        assertEquals("~/Documents/Work", shortenTabPath("/Users/alex/Documents/Work"))
        assertEquals("~/…/Project/OFA", shortenTabPath("/home/thangvo/Documents/Project/OFA"))
        assertEquals("…/work/repo", shortenTabPath("/var/srv/projects/work/repo"))
    }

    @Test
    fun pinsFavoriteAgentAndLocalShellTabsToTopAboveFocusedWorkspace() {
        val workspaces = listOf(
            Workspace("w_main", "Main", "main", "working", focused = true, hostId = "local", hostLabel = "Local"),
            Workspace("w_side", "Side", "dev", "idle", focused = false, hostId = "local", hostLabel = "Local"),
        )
        val tabs = listOf(
            Tab("t_main_idle", "w_main", 1, "MainShell", "idle", focused = true, hostId = "local", hostLabel = "Local"),
            Tab("t_side_shell", "w_side", 2, "StarredShell", "idle", focused = false, hostId = "local", hostLabel = "Local"),
            Tab("t_side_agent", "w_side", 3, "StarredAgentTab", "working", focused = false, hostId = "local", hostLabel = "Local"),
        )
        val agents = listOf(
            Agent("p_side", "w_side", "claude", "Ship feature", "working", focused = false, tabId = "t_side_agent", favorite = true, hostId = "local", hostLabel = "Local"),
        )

        val entries = buildTerminalTabEntries(
            tabs = tabs,
            agents = agents,
            workspaces = workspaces,
            localFavorites = setOf("tab:local:t_side_shell"),
        )

        // Favorites sort before non-favorites even when the non-favorite is in the focused workspace.
        assertEquals(listOf("t_side_shell", "t_side_agent", "t_main_idle"), entries.map { it.tab?.id })
        assertTrue(entries[0].favorite)
        assertTrue(entries[1].favorite)
        assertFalse(entries[2].favorite)
    }

    @Test
    fun smartFilterKeepsFavoritesRunningAndUnreadDoneTabs() {
        val workspaces = listOf(
            Workspace("w_1", "OFA", "main", "working", focused = true),
        )
        val tabs = listOf(
            Tab("t_fav", "w_1", 1, "FavIdle", "idle", focused = false),
            Tab("t_work", "w_1", 2, "Working", "working", focused = true),
            Tab("t_block", "w_1", 3, "Blocked", "blocked", focused = false),
            Tab("t_unread_done", "w_1", 4, "UnreadDone", "done", focused = false),
            Tab("t_read_done", "w_1", 5, "ReadDone", "done", focused = false),
            Tab("t_plain_idle", "w_1", 6, "PlainIdle", "idle", focused = false),
            Tab("t_shell_unread_done", "w_1", 7, "ShellDone", "done", focused = false),
        )
        val agents = listOf(
            Agent("p_work", "w_1", "claude", "Build", "working", focused = true, tabId = "t_work"),
            Agent("p_block", "w_1", "codex", "Approve?", "blocked", focused = false, tabId = "t_block"),
            Agent("p_unread", "w_1", "gemini", "Finished", "done", focused = false, tabId = "t_unread_done"),
            Agent("p_read", "w_1", "claude", "Already read", "done", focused = false, tabId = "t_read_done"),
        )

        val entries = buildTerminalTabEntries(
            tabs = tabs,
            agents = agents,
            workspaces = workspaces,
            localFavorites = setOf("tab::t_fav"),
        )
        val seenDone = setOf("p_read")
        val all = filterTerminalTabEntries(entries, smartOnly = false, seenDone = seenDone)
        assertEquals(7, all.size)

        val smart = filterTerminalTabEntries(entries, smartOnly = true, seenDone = seenDone)
        assertEquals(
            setOf("t_fav", "t_work", "t_block", "t_unread_done", "t_shell_unread_done"),
            smart.mapNotNull { it.tab?.id }.toSet(),
        )
        assertEquals("t_fav", smart.first().tab?.id)
        assertEquals(2, otherUnreadDoneTabCount(entries, activeKey = "pane::t_work:p_work", seenDone = seenDone))
    }

    @Test
    fun favoriteTabKeyEncodingAndReconcileSeenDoneRoundTrip() {
        val toggled = toggleFavoriteTabKey(setOf("tab::t_1"), "agent::p_2")
        assertEquals(setOf("tab::t_1", "agent::p_2"), toggled)
        val decoded = decodeFavoriteTabKeys(encodeFavoriteTabKeys(toggled))
        assertEquals(toggled, decoded)
        assertEquals(setOf("agent::p_2"), toggleFavoriteTabKey(decoded, "tab::t_1"))
        assertEquals(emptySet<String>(), decodeFavoriteTabKeys("{bad}"))

        val agents = listOf(
            Agent("p_done", "w_1", "claude", "Done", "done", focused = false, tabId = "t_1"),
            Agent("p_work", "w_1", "codex", "Working", "working", focused = true, tabId = "t_2"),
        )
        val tabs = listOf(
            Tab("t_shell_done", "w_1", 3, "Shell", "done", focused = false),
            Tab("t_shell_idle", "w_1", 4, "Idle", "idle", focused = false),
        )
        val kept = reconcileSeenDone(
            agents = agents,
            seenDone = setOf("p_done", "p_work", "p_gone", "tab::t_shell_done", "tab::t_shell_idle"),
            tabs = tabs,
        )
        assertEquals(setOf("p_done", "tab::t_shell_done"), kept)
    }
}
