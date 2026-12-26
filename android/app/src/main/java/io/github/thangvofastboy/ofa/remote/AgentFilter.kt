// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: the phone's agent list filter and unread count
// (commits 6c1f4fcf6, 5325d20b3), as a UI reference only. Changes: "unread" is Herdr's `done` status, so
// every client agrees; no per-phone read ledger; choices kept in the "look" prefs.
package io.github.thangvofastboy.ofa.remote

import androidx.annotation.StringRes

/** Which agents the Agents tab lists; `status` is the computer's status key, null for all. */
enum class AgentFilter(val status: String?, @StringRes val label: Int) {
    All(null, R.string.filter_all),
    Waiting("blocked", R.string.group_waiting),
    Working("working", R.string.group_working),
    Done("done", R.string.group_done),
}

/** How the Agents tab orders what it lists. */
enum class AgentSort(@StringRes val label: Int) {
    /** In status groups, those waiting on the user first: the list as it always was. */
    NeedsMe(R.string.sort_needs_me),
    Name(R.string.sort_name),
    /** The latest state change first. */
    Recent(R.string.sort_recent),
}

/** The Agents tab's list controls, kept between launches. */
data class AgentListLook(val filter: AgentFilter = AgentFilter.All, val sort: AgentSort = AgentSort.NeedsMe)

internal const val FILTER_KEY = "agents_filter"
internal const val SORT_KEY = "agents_sort"

/**
 * `agents` as the tab lists them: filtered, then in status groups for
 * [AgentSort.NeedsMe], else as one list without a heading. Starred agents come
 * first in every order. Empty groups are left out.
 */
fun listedAgents(agents: List<Agent>, look: AgentListLook): List<Pair<AgentGroup?, List<Agent>>> {
    val kept = look.filter.status?.let { status -> agents.filter { it.status == status } } ?: agents
    val listed: List<Pair<AgentGroup?, List<Agent>>> = when (look.sort) {
        AgentSort.NeedsMe -> agentGroups(kept)
        AgentSort.Name -> listOf(null to favoritesFirst(kept.sortedBy { it.label.lowercase() }))
        AgentSort.Recent -> listOf(null to favoritesFirst(kept.sortedByDescending { it.stateSeq ?: Long.MIN_VALUE }))
    }
    return listed.filter { it.second.isNotEmpty() }
}

/**
 * The agents that finished: Herdr's `done`, which it clears once the agent is
 * seen on any client, so every phone and the computer show the same count.
 */
fun doneCount(agents: List<Agent>): Int = agents.count { it.status == "done" }

/** The stored controls; `read` gives null for a key not on disk, and an unknown value is the default. */
internal fun agentListOf(read: (String) -> String?): AgentListLook = AgentListLook(
    filter = read(FILTER_KEY)?.let { name -> AgentFilter.entries.firstOrNull { it.name == name } } ?: AgentFilter.All,
    sort = read(SORT_KEY)?.let { name -> AgentSort.entries.firstOrNull { it.name == name } } ?: AgentSort.NeedsMe,
)

/** Each key with the value to store, or null to remove it because it is the default. */
internal fun AgentListLook.changes(): List<Pair<String, String?>> {
    val defaults = AgentListLook()
    return listOf(
        FILTER_KEY to filter.name.takeIf { filter != defaults.filter },
        SORT_KEY to sort.name.takeIf { sort != defaults.sort },
    )
}

/** How the Agents tab shows its agents: rows, or tiles with the bottom of each screen. */
enum class AgentView(@StringRes val label: Int) {
    List(R.string.agents_view_list),
    Grid(R.string.agents_view_grid),
}

internal const val VIEW_KEY = "agents_view"

/** The stored view; a missing or unknown value is [AgentView.List]. */
internal fun agentViewOf(stored: String?): AgentView = AgentView.entries.firstOrNull { it.name == stored } ?: AgentView.List

/** The value to store, or null to remove the key because it is the default. */
internal fun AgentView.stored(): String? = name.takeIf { this != AgentView.List }
