package io.github.thangvofastboy.ofa.remote

import androidx.core.content.edit
import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/** A paired OFA. The token is the device's only credential; OFA keeps just its SHA-256. */
data class Server(val name: String, val origin: String, val token: String)

/**
 * Paired servers in app-private preferences, kept out of backups by the
 * manifest. The terminal secret is never stored: it lives in memory only, as
 * the PWA keeps it in `sessionStorage`.
 */
class Store(context: Context) {
    private val prefs = context.getSharedPreferences("servers", Context.MODE_PRIVATE)

    fun load(): List<Server> {
        val array = runCatching { JSONArray(prefs.getString(KEY, "[]")) }.getOrElse { JSONArray() }
        return List(array.length()) { array.optJSONObject(it) }.filterNotNull().mapNotNull {
            val origin = it.optString("origin")
            val token = it.optString("token")
            if (parseTarget(origin) == null || token.isEmpty()) null
            else Server(it.optString("name").ifEmpty { origin }, origin, token)
        }
    }

    /** Saves `server`, replacing any earlier pairing with the same origin. */
    fun put(server: Server): List<Server> = save(load().filter { it.origin != server.origin } + server)

    fun remove(origin: String): List<Server> = save(load().filter { it.origin != origin })

    /** The server last opened, which the bubble watches. */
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
        servers.forEach { array.put(JSONObject().put("name", it.name).put("origin", it.origin).put("token", it.token)) }
        prefs.edit { putString(KEY, array.toString()) }
        return servers
    }

    private companion object {
        const val KEY = "servers"
        const val LAST = "last"
    }
}
