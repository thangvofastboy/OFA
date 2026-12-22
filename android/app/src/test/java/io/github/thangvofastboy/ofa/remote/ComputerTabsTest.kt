package io.github.thangvofastboy.ofa.remote

import io.github.thangvofastboy.ofa.remote.widget.DeepLink
import io.github.thangvofastboy.ofa.remote.widget.TAB_AGENTS
import io.github.thangvofastboy.ofa.remote.widget.TAB_CHAT
import io.github.thangvofastboy.ofa.remote.widget.noticeLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ComputerTabsTest {
    private val allIds = ComputerTab.entries.map { it.id }

    @Test
    fun nothingHiddenShowsEveryTabInBarOrder() {
        assertEquals(allIds, visibleTabs(emptySet()))
    }

    @Test
    fun barMapsPositionsToTabsAndBack() {
        val bar = barTabs(setOf(ComputerTab.Overview, ComputerTab.Workspaces))
        assertEquals(listOf(ComputerTab.Agents, ComputerTab.Terminal, ComputerTab.Chat), bar)
        assertEquals(0, barPosition(bar, AGENTS_TAB))
        assertEquals(2, barPosition(bar, CHAT_TAB))
        bar.forEachIndexed { position, tab -> assertEquals(position, barPosition(bar, tab.id)) }
    }

    @Test
    fun aHiddenTabHasNoBarPosition() {
        val bar = barTabs(setOf(ComputerTab.Agents))
        assertEquals(-1, barPosition(bar, AGENTS_TAB))
        assertEquals(-1, barPosition(bar, 99))
    }

    @Test
    fun hiddenTabsLeaveTheBar() {
        assertEquals(
            allIds - TERMINAL_TAB - CHAT_TAB,
            visibleTabs(setOf(ComputerTab.Terminal, ComputerTab.Chat)),
        )
    }

    @Test
    fun aSetHidingEveryTabShowsThemAll() {
        assertEquals(allIds, visibleTabs(ComputerTab.entries.toSet()))
    }

    @Test
    fun aShownTabResolvesToItself() {
        val visible = visibleTabs(setOf(ComputerTab.Overview))
        assertEquals(CHAT_TAB, resolveTab(CHAT_TAB, visible))
    }

    @Test
    fun aHiddenTabResolvesToTheFirstShown() {
        val visible = visibleTabs(setOf(ComputerTab.Overview, ComputerTab.Workspaces, ComputerTab.Terminal))
        assertEquals(AGENTS_TAB, resolveTab(TERMINAL_TAB, visible))
        assertEquals(AGENTS_TAB, resolveTab(0, visible))
    }

    @Test
    fun anUnknownTabIdResolvesToTheFirstShown() {
        assertEquals(0, resolveTab(99, visibleTabs(emptySet())))
    }

    @Test
    fun toggleHidesThenShows() {
        val hidden = toggleTab(emptySet(), ComputerTab.Chat)
        assertEquals(setOf(ComputerTab.Chat), hidden)
        assertEquals(emptySet<ComputerTab>(), toggleTab(hidden, ComputerTab.Chat))
    }

    @Test
    fun toggleRefusesToHideTheLastShownTab() {
        val allButChat = (ComputerTab.entries - ComputerTab.Chat).toSet()
        assertEquals(allButChat, toggleTab(allButChat, ComputerTab.Chat))
        assertEquals(allButChat - ComputerTab.Overview, toggleTab(allButChat, ComputerTab.Overview))
    }

    @Test
    fun keysAreUnique() {
        assertEquals(ComputerTab.entries.size, ComputerTab.entries.map { it.key }.toSet().size)
        assertEquals(ComputerTab.entries.size, allIds.toSet().size)
        assertEquals(AppFeature.entries.size, AppFeature.entries.map { it.key }.toSet().size)
        assertEquals(NoticeOpens.entries.size, NoticeOpens.entries.map { it.key }.toSet().size)
    }

    @Test
    fun noticeOpensDefaultsToChat() {
        assertEquals(NoticeOpens.Chat, NoticeOpens.fromKey(null))
        assertEquals(NoticeOpens.Chat, NoticeOpens.fromKey("bogus"))
        assertEquals(NoticeOpens.Terminal, NoticeOpens.fromKey("terminal"))
    }

    @Test
    fun notificationTapOpensTheChosenTab() {
        val server = Server("office", "http://10.0.0.1:8787", "token")
        val opens = NoticeOpens.Terminal.tab.id
        assertEquals(DeepLink(server, TERMINAL_TAB, "p1"), noticeLink(listOf(server), server.origin, TAB_CHAT, "p1", opens))
        assertEquals(DeepLink(server, CHAT_TAB, "p1"), noticeLink(listOf(server), server.origin, TAB_CHAT, "p1"))
    }

    @Test
    fun notificationLinkStillNeedsItsMarker() {
        val server = Server("office", "http://10.0.0.1:8787", "token")
        assertNull(noticeLink(listOf(server), server.origin, TAB_AGENTS, "p1", TERMINAL_TAB))
        assertNull(noticeLink(listOf(server), server.origin, null, "p1", TERMINAL_TAB))
    }
}
