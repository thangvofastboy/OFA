package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit

fun favoriteKey(origin: String, paneId: String): String = "$origin|$paneId"

/** Stable partition placing favorite items first while preserving relative order. */
fun <T> pinFavorites(items: List<T>, isFavorite: (T) -> Boolean): List<T> {
    val pinned = ArrayList<T>()
    val rest = ArrayList<T>()
    for (item in items) {
        if (isFavorite(item)) pinned += item else rest += item
    }
    return pinned + rest
}

/** Pure effective favorite resolution combining server state, phone fallback, and unconfirmed toggles. */
internal fun effectiveFavorite(
    origin: String,
    paneId: String,
    serverFavorite: Boolean,
    localPinned: Set<String>,
    pending: Map<String, Boolean>,
): Boolean {
    val key = favoriteKey(origin, paneId)
    return pending[key] ?: (serverFavorite || key in localPinned)
}

object Favorites {
    private const val PREFS = "favorites"
    private const val KEY = "pinned_agents"
    private const val MAX_PINNED = 64

    var pinned by mutableStateOf<Set<String>>(emptySet())
        private set

    var pending by mutableStateOf<Map<String, Boolean>>(emptyMap())
        private set

    fun load(context: Context) {
        val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getStringSet(KEY, null).orEmpty()
        pinned = raw.take(MAX_PINNED).toSet()
    }

    fun isPinned(origin: String, paneId: String): Boolean = favoriteKey(origin, paneId) in pinned

    fun isFavorite(origin: String, agent: Agent): Boolean =
        effectiveFavorite(origin, agent.paneId, agent.favorite, pinned, pending)

    fun setPending(origin: String, paneId: String, value: Boolean) {
        pending = pending + (favoriteKey(origin, paneId) to value)
    }

    fun clearPending(origin: String, paneId: String) {
        val key = favoriteKey(origin, paneId)
        if (key in pending) pending = pending - key
    }

    fun reconcile(origin: String, agents: List<Agent>) {
        if (pending.isEmpty()) return
        val byPane = agents.associateBy { favoriteKey(origin, it.paneId) }
        val next = pending.filter { (key, expected) ->
            val agent = byPane[key] ?: return@filter key.startsWith("$origin|").not()
            agent.favorite != expected
        }
        if (next.size != pending.size) pending = next
    }

    fun setLocal(context: Context, origin: String, paneId: String, value: Boolean) {
        val k = favoriteKey(origin, paneId)
        val next = if (!value) {
            pinned - k
        } else {
            val base = if (pinned.size >= MAX_PINNED) pinned.drop(1).toSet() else pinned
            base + k
        }
        if (next != pinned) {
            pinned = next
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putStringSet(KEY, next) }
        }
    }

    fun toggle(context: Context, origin: String, paneId: String) {
        setLocal(context, origin, paneId, !isPinned(origin, paneId))
    }

    fun forgetServer(context: Context, origin: String) {
        val prefix = "$origin|"
        pending = pending.filterKeys { !it.startsWith(prefix) }
        val next = pinned.filterNot { it.startsWith(prefix) }.toSet()
        if (next.size == pinned.size) return
        pinned = next
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putStringSet(KEY, next) }
    }

    internal fun resetForTest() {
        pinned = emptySet()
        pending = emptyMap()
    }
}
