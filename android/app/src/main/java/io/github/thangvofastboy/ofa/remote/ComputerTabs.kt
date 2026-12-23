package io.github.thangvofastboy.ofa.remote

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.Workspaces
import androidx.compose.ui.graphics.vector.ImageVector

/** A computer's bottom tabs, in bar order; [id] is the tab number Home keeps. */
enum class ComputerTab(val key: String, val id: Int, val label: Int, val icon: ImageVector) {
    Overview("overview", 0, R.string.tab_overview, Icons.Default.Home),
    Workspaces("workspaces", 1, R.string.tab_workspaces, Icons.Rounded.Workspaces),
    Agents("agents", AGENTS_TAB, R.string.tab_agents, Icons.Rounded.SmartToy),
    Terminal("terminal", TERMINAL_TAB, R.string.tab_terminal, Icons.Default.Edit),
    Chat("chat", CHAT_TAB, R.string.tab_chat, Icons.Rounded.Forum),
}

/** The tab a notification tap opens. */
enum class NoticeOpens(val key: String, val tab: ComputerTab) {
    Chat("chat", ComputerTab.Chat),
    Terminal("terminal", ComputerTab.Terminal),
    ;

    companion object {
        fun fromKey(raw: String?): NoticeOpens = entries.firstOrNull { it.key == raw } ?: Chat
    }
}

/**
 * Secondary screens and extras the user can hide: a screen's entry points (⋮ menu, Overview pills,
 * sidebar), or an extra such as the sub-agent rows in the Agents tab.
 */
enum class AppFeature(val key: String, val label: Int) {
    Browser("browser", R.string.browser),
    Changes("changes", R.string.changes),
    Cleanup("cleanup", R.string.cleanup_title),
    Reports("reports", R.string.dev_section_reports),
    DevTools("dev_tools", R.string.dev_tools_title),
    PcControl("pc_control", R.string.pc_control_title),
    SubAgents("sub_agents", R.string.sub_agents_feature),
    SubAgentsAll("sub_agents_all", R.string.sub_agents_all_feature),
    SubAgentsExpanded("sub_agents_expanded", R.string.sub_agents_expanded_feature),
}

/** The tabs the bar shows, in order; never empty, so a set hiding every tab shows them all. */
fun barTabs(hidden: Set<ComputerTab>): List<ComputerTab> =
    ComputerTab.entries.filterNot { it in hidden }.ifEmpty { ComputerTab.entries }

/** Tab ids the bar shows, in order. */
fun visibleTabs(hidden: Set<ComputerTab>): List<Int> = barTabs(hidden).map { it.id }

/** The bar position of tab [id], or -1 when the bar does not show it. */
fun barPosition(bar: List<ComputerTab>, id: Int): Int = bar.indexOfFirst { it.id == id }

/** [wanted] when shown, else the first shown tab. */
fun resolveTab(wanted: Int, visible: List<Int>): Int = if (wanted in visible) wanted else visible.first()

/** Shows or hides [tab], refusing to hide the last one shown. */
fun toggleTab(hidden: Set<ComputerTab>, tab: ComputerTab): Set<ComputerTab> = when {
    tab in hidden -> hidden - tab
    ComputerTab.entries.all { it == tab || it in hidden } -> hidden
    else -> hidden + tab
}
