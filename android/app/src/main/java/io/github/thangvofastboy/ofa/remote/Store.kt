package io.github.thangvofastboy.ofa.remote

import androidx.core.content.edit
import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/** At most `count` UTF-16 units, never splitting a surrogate pair. */
internal fun String.clip(count: Int): String {
    if (length <= count) return this
    val end = if (Character.isHighSurrogate(this[count - 1])) count - 1 else count
    return substring(0, end)
}

/** The longest name the user may give a computer, in characters. */
internal const val MAX_ALIAS = 40

/**
 * A paired OFA. The token is the device's only credential; OFA keeps just its SHA-256.
 * `name` is the host it was paired at; `alias` is what the user calls it, kept on this phone only.
 */
data class Server(
    val name: String,
    val origin: String,
    val token: String,
    val alias: String? = null,
    /** What wakes the computer, from when it paired or was first reached after; null when it has none. */
    val wake: Wake? = null,
) {
    val label: String get() = alias ?: name
}

/** `server` in place of any earlier pairing with its origin, keeping that one's alias when it brings none. */
internal fun List<Server>.putting(server: Server): List<Server> {
    val alias = server.alias ?: firstOrNull { it.origin == server.origin }?.alias
    return filter { it.origin != server.origin } + server.copy(alias = alias)
}

/** The computer at `origin` called `alias`; a blank alias gives it back its own name. */
internal fun List<Server>.renamed(origin: String, alias: String): List<Server> {
    val kept = alias.trim().clip(MAX_ALIAS).trim().ifEmpty { null }
    return map { if (it.origin == origin) it.copy(alias = kept) else it }
}

/** The computer at `origin` with `wake`, which the computer gave after it was paired. */
internal fun List<Server>.waking(origin: String, wake: Wake): List<Server> =
    map { if (it.origin == origin) it.copy(wake = wake) else it }

/**
 * Paired servers in app-private preferences, kept out of backups by the
 * manifest. The terminal secret is never stored: it lives in memory only, as
 * the PWA keeps it in `sessionStorage`.
 */
class Store(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun load(): List<Server> {
        val array = runCatching { JSONArray(prefs.getString(KEY, "[]")) }.getOrElse { JSONArray() }
        return List(array.length()) { array.optJSONObject(it) }.filterNotNull().mapNotNull {
            val origin = it.optString("origin")
            val token = it.optString("token")
            if (parseTarget(origin) == null || token.isEmpty()) null
            else Server(it.optString("name").ifEmpty { origin }, origin, token, it.optString("alias").trim().ifEmpty { null }, it.optJSONObject("wake")?.toWake())
        }
    }

    /** Saves `server`, replacing any earlier pairing with the same origin. */
    fun put(server: Server): List<Server> = save(load().putting(server))

    fun rename(origin: String, alias: String): List<Server> = save(load().renamed(origin, alias))

    fun remove(origin: String): List<Server> = save(load().filter { it.origin != origin })

    /** Keeps `wake`, found on a computer paired before OFA gave it out. */
    fun waking(origin: String, wake: Wake): List<Server> = save(load().waking(origin, wake))

    /** The server last opened, whose state colours the bubble's dot; alerts cover every computer. */
    fun last(): Server? {
        val origin = prefs.getString(LAST, null)
        val servers = load()
        return servers.firstOrNull { it.origin == origin } ?: servers.firstOrNull()
    }

    fun opened(server: Server) {
        prefs.edit { putString(LAST, server.origin) }
    }

    private fun save(servers: List<Server>): List<Server> {
        val array = JSONArray()
        servers.forEach {
            val entry = JSONObject().put("name", it.name).put("origin", it.origin).put("token", it.token)
            it.alias?.let { alias -> entry.put("alias", alias) }
            it.wake?.let { wake -> entry.put("wake", wake.toJson()) }
            array.put(entry)
        }
        prefs.edit { putString(KEY, array.toString()) }
        return servers
    }

    companion object {
        /** The SharedPreferences file; a change there is a pairing added, removed, renamed or opened. */
        internal const val PREFS = "servers"
        private const val KEY = "servers"
        private const val LAST = "last"
    }
}
