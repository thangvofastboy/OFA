package io.github.thangvofastboy.ofa.remote.widget

import io.github.thangvofastboy.ofa.remote.Server

/** Extras of the intent a widget row sends to MainActivity. */
internal const val EXTRA_ORIGIN = "origin"
internal const val EXTRA_TAB = "tab"
internal const val TAB_AGENTS = "agents"

// Same index as Home.kt's tab bar (TERMINAL_TAB is 3); keep the two in step.
internal const val AGENTS_TAB = 2

/** Where a widget link opens: a paired computer, on one of its tabs. */
data class DeepLink(val server: Server, val tab: Int)

/**
 * The computer and tab a widget link names, or null. MainActivity is exported, so any app can send
 * these extras: the origin must equal a paired computer's, and only the Agents tab can be asked for.
 */
fun deepLink(servers: List<Server>, origin: String?, tab: String?): DeepLink? {
    if (origin == null || tab != TAB_AGENTS) return null
    val server = servers.firstOrNull { it.origin == origin } ?: return null
    return DeepLink(server, AGENTS_TAB)
}
