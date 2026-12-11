package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit

enum class AgentFilterMode(val key: String) {
    All("all"),
    Waiting("waiting"),
    Active("active"),
    Unread("unread"),
    ;

    companion object {
        fun fromKey(key: String?): AgentFilterMode = entries.firstOrNull { it.key == key } ?: All
    }
}

enum class AgentSortMode(val key: String) {
    Attention("attention"),
    Name("name"),
    ;

    companion object {
        fun fromKey(key: String?): AgentSortMode = entries.firstOrNull { it.key == key } ?: Attention
    }
}

internal fun isUnreadDone(agent: Agent, seenDone: Set<String>): Boolean =
    agent.status == "done" && agent.paneId !in seenDone

/** Drops `seenDone` entries for panes that disappeared or resumed working so future finishes highlight again. */
internal fun reconcileSeenDone(agents: List<Agent>, seenDone: Set<String>): Set<String> {
    if (seenDone.isEmpty()) return emptySet()
    val donePanes = agents.asSequence().filter { it.status == "done" }.mapTo(HashSet()) { it.paneId }
    return seenDone.filterTo(LinkedHashSet()) { it in donePanes }
}

/** Count of agents needing attention on the badge: blocked or newly finished (`done` and unread). */
internal fun attentionCount(agents: List<Agent>, seenDone: Set<String>): Int =
    agents.count { it.status == "blocked" || isUnreadDone(it, seenDone) }

internal fun filterAgents(
    agents: List<Agent>,
    filter: AgentFilterMode,
    seenDone: Set<String>,
): List<Agent> = when (filter) {
    AgentFilterMode.All -> agents
    AgentFilterMode.Waiting -> agents.filter { it.status == "blocked" }
    AgentFilterMode.Active -> agents.filter { it.status == "working" || it.status == "blocked" }
    AgentFilterMode.Unread -> agents.filter { isUnreadDone(it, seenDone) }
}

private fun attentionRank(agent: Agent, seenDone: Set<String>): Int = when {
    agent.status == "blocked" -> 0
    isUnreadDone(agent, seenDone) -> 1
    agent.status == "working" -> 2
    agent.status == "done" -> 3
    else -> 4
}

internal fun sortAgents(
    agents: List<Agent>,
    sort: AgentSortMode,
    seenDone: Set<String>,
    isFavorite: (Agent) -> Boolean,
): List<Agent> {
    val base = when (sort) {
        AgentSortMode.Attention -> agents.sortedBy { attentionRank(it, seenDone) }
        AgentSortMode.Name -> agents.sortedBy { it.label.lowercase() }
    }
    return pinFavorites(base, isFavorite)
}

internal fun filterAndSortAgents(
    agents: List<Agent>,
    filter: AgentFilterMode,
    sort: AgentSortMode,
    seenDone: Set<String>,
    isFavorite: (Agent) -> Boolean,
): List<Agent> = sortAgents(filterAgents(agents, filter, seenDone), sort, seenDone, isFavorite)

object AgentListPrefs {
    private const val FILTER_KEY = "agent_filter"
    private const val SORT_KEY = "agent_sort"

    private fun prefs(context: Context) = context.getSharedPreferences("look", Context.MODE_PRIVATE)

    fun loadFilter(context: Context): AgentFilterMode =
        AgentFilterMode.fromKey(prefs(context).getString(FILTER_KEY, null))

    fun loadSort(context: Context): AgentSortMode =
        AgentSortMode.fromKey(prefs(context).getString(SORT_KEY, null))

    fun saveFilter(context: Context, mode: AgentFilterMode) {
        prefs(context).edit { putString(FILTER_KEY, mode.key) }
    }

    fun saveSort(context: Context, mode: AgentSortMode) {
        prefs(context).edit { putString(SORT_KEY, mode.key) }
    }
}
