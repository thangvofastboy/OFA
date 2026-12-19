package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit
import org.json.JSONArray

/** Stable per-host storage key for a Terminal dropdown tab/agent entry. */
fun favoriteTabStorageKey(tab: Tab?, agent: Agent?, fallbackKey: String): String = when {
    agent != null -> "agent:${agent.hostId.orEmpty()}:${agent.paneId}"
    tab != null -> "tab:${tab.hostId.orEmpty()}:${tab.id}"
    else -> fallbackKey
}

/** Convenience overload for an assembled [TerminalTabEntry]. */
fun favoriteTabStorageKey(entry: TerminalTabEntry): String =
    favoriteTabStorageKey(entry.tab, entry.agent, entry.key)

/** Encodes favorite tab keys into a deterministic JSON array string. */
fun encodeFavoriteTabKeys(keys: Set<String>): String = JSONArray().apply {
    keys.asSequence().map { it.trim() }.filter { it.isNotEmpty() }.distinct().sorted().forEach(::put)
}.toString()

/** Decodes a JSON array string of favorite tab keys, ignoring blank or malformed values. */
fun decodeFavoriteTabKeys(raw: String?): Set<String> {
    if (raw.isNullOrBlank()) return emptySet()
    val array = runCatching { JSONArray(raw) }.getOrNull() ?: return emptySet()
    val result = LinkedHashSet<String>()
    for (i in 0 until array.length()) {
        val value = array.optString(i).trim()
        if (value.isNotEmpty()) result.add(value)
    }
    return result
}

/** Toggles [key] inside [current] without mutating the original set. */
fun toggleFavoriteTabKey(current: Set<String>, key: String): Set<String> =
    if (key in current) current - key else current + key

/**
 * Local per-computer persistence for favorite terminal tabs (including plain shell tabs that have no
 * server-side agent record).
 */
class FavoriteTabStore(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun load(origin: String): Set<String> =
        decodeFavoriteTabKeys(prefs.getString(prefKey(origin), null))

    fun save(origin: String, keys: Set<String>) {
        prefs.edit { putString(prefKey(origin), encodeFavoriteTabKeys(keys)) }
    }

    fun toggle(origin: String, key: String): Set<String> {
        val next = toggleFavoriteTabKey(load(origin), key)
        save(origin, next)
        return next
    }

    companion object {
        private const val PREFS = "favorite_tabs"
        private fun prefKey(origin: String) = "fav:$origin"
    }
}
