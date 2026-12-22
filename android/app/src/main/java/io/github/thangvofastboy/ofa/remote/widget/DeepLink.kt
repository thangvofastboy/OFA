package io.github.thangvofastboy.ofa.remote.widget

import io.github.thangvofastboy.ofa.remote.AGENTS_TAB
import io.github.thangvofastboy.ofa.remote.CHAT_TAB
import io.github.thangvofastboy.ofa.remote.Server

/** Extras of the intent a widget row or notification sends to MainActivity. */
internal const val EXTRA_ORIGIN = "origin"
internal const val EXTRA_TAB = "tab"
internal const val EXTRA_PANE_ID = "pane_id"
internal const val TAB_AGENTS = "agents"
internal const val TAB_CHAT = "chat"

/** Where a widget link opens: a paired computer, on one of its tabs. */
data class DeepLink(val server: Server, val tab: Int, val paneId: String? = null)

/**
 * The computer and tab a widget link names, or null. MainActivity is exported, so any app can send
 * these extras: the origin must equal a paired computer's, and only the Agents tab can be asked for.
 */
fun deepLink(servers: List<Server>, origin: String?, tab: String?): DeepLink? {
    if (origin == null || tab != TAB_AGENTS) return null
    val server = servers.firstOrNull { it.origin == origin } ?: return null
    return DeepLink(server, AGENTS_TAB)
}

/**
 * Routes a system notification tap (which carries the [TAB_CHAT] marker and an optional pane) to
 * [DeepLink] on [opens], the tab the user chose for notifications, read at tap time.
 */
fun noticeLink(servers: List<Server>, origin: String?, tab: String?, paneId: String?, opens: Int = CHAT_TAB): DeepLink? {
    if (origin == null || tab != TAB_CHAT) return null
    val server = servers.firstOrNull { it.origin == origin } ?: return null
    return DeepLink(server, opens, paneId?.takeIf { it.isNotEmpty() })
}
