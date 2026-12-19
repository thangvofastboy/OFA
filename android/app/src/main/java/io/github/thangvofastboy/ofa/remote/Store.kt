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
 * [LOST_TOKEN] and [UNAVAILABLE_TOKEN] stand for a stored token this phone cannot open: for good, or for now.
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
 * Paired servers in app-private preferences, kept out of backups by the manifest. Each device
 * token is sealed by [TokenVault]; a token written in plain text by an older build is sealed on
 * first read. A sealed token that will never open loads as [LOST_TOKEN], which [Api] refuses as a
 * 401 without sending, so the computer takes the usual path to pairing again; one Keystore cannot
 * open now loads as [UNAVAILABLE_TOKEN], a passing failure. The terminal secret is never stored:
 * it lives in memory only, as the PWA keeps it in `sessionStorage`.
 *
 * Every reader of a token goes through here, off the main thread: Keystore may stall. All
 * instances share one lock, so a migration on the watcher's thread and a change elsewhere never
 * write over each other.
 */
class Store(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun load(): List<Server> = synchronized(LOCK) { stored().map { it.server } }

    /**
     * The pairings with every sealed token left unopened ([readUnopened]): no Keystore work and no
     * write. For a reader that shows names only, such as the widget; never for asking a computer.
     */
    fun loadUnopened(): List<Server> = synchronized(LOCK) { stored(unseal = false).map { it.server } }

    /** Saves `server`, replacing any earlier pairing with the same origin. */
    fun put(server: Server): List<Server> = change { it.putting(server) }

    fun rename(origin: String, alias: String): List<Server> = change { it.renamed(origin, alias) }

    fun remove(origin: String): List<Server> = change { servers -> servers.filter { it.origin != origin } }

    /** Keeps `wake`, found on a computer paired before OFA gave it out. */
    fun waking(origin: String, wake: Wake): List<Server> = change { it.waking(origin, wake) }

    /** The server last opened, whose state colours the bubble's dot; alerts cover every computer. */
    fun last(): Server? {
        val origin = prefs.getString(LAST, null)
        val servers = load()
        return servers.firstOrNull { it.origin == origin } ?: servers.firstOrNull()
    }

    fun lastOrigin(): String? = prefs.getString(LAST, null)

    fun opened(server: Server) {
        prefs.edit { putString(LAST, server.origin) }
    }

    /** A loaded pairing and its entry on disk, whose stored token a save carries over. */
    private class Entry(val server: Server, val stored: StoredToken)

    private fun change(edit: (List<Server>) -> List<Server>): List<Server> = synchronized(LOCK) {
        val before = stored()
        save(edit(before.map { it.server }), before)
    }

    /** The pairings on disk, after sealing any token still in plain text; with `unseal` false, as [loadUnopened] says. */
    private fun stored(unseal: Boolean = true): List<Entry> {
        val array = runCatching { JSONArray(prefs.getString(KEY, "[]")) }.getOrElse { JSONArray() }
        val entries = List(array.length()) { array.optJSONObject(it) }.filterNotNull()
            .filter { parseTarget(it.optString("origin")) != null }
        val reads = entries.map { json ->
            val origin = json.optString("origin")
            if (unseal) readToken(json.storedToken(), { open(origin, it) }, { TokenVault.seal(origin, it) }) else readUnopened(json.storedToken())
        }
        val moves = entries.zip(reads).mapNotNull { (json, read) ->
            (read as? TokenRead.Ready)?.sealed?.let { json to migrationSteps(json.storedToken(), it) }
        }
        if (moves.isNotEmpty()) migrate(array, moves)
        return entries.zip(reads).mapNotNull { (json, read) ->
            val origin = json.optString("origin")
            val token = when (read) {
                is TokenRead.Ready -> read.token
                TokenRead.Lost -> LOST_TOKEN
                TokenRead.Unavailable -> UNAVAILABLE_TOKEN
                TokenRead.Missing -> return@mapNotNull null
            }
            val server = Server(json.optString("name").ifEmpty { origin }, origin, token, json.optString("alias").trim().ifEmpty { null }, json.optJSONObject("wake")?.toWake())
            Entry(server, json.storedToken())
        }
    }

    /** Writes each step of [migrationSteps] for every moved entry, committing one step before the next. */
    private fun migrate(array: JSONArray, moves: List<Pair<JSONObject, List<StoredToken>>>) {
        val steps = moves.maxOf { it.second.size }
        for (step in 0 until steps) {
            moves.forEach { (json, forms) -> forms.getOrNull(step)?.let { json.putStoredToken(it) } }
            if (!prefs.edit().putString(KEY, array.toString()).commit()) return
        }
    }

    private fun save(servers: List<Server>, before: List<Entry>): List<Server> {
        val array = JSONArray()
        servers.forEach { server ->
            val earlier = before.firstOrNull { it.server.origin == server.origin }?.let { it.server.token to it.stored }
            val entry = JSONObject().put("name", server.name).put("origin", server.origin)
            entry.putStoredToken(storedToken(server.token, earlier) { TokenVault.seal(server.origin, it) })
            server.alias?.let { alias -> entry.put("alias", alias) }
            server.wake?.let { wake -> entry.put("wake", wake.toJson()) }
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
        private const val TOKEN = "token"
        private const val SEALED = "sealed"
        private const val MAX_OPENED = 64
        private val LOCK = Any()

        /** Opened tokens by origin and sealed text, so each round's reads do not each ask Keystore; guarded by [LOCK]. */
        private val opened = HashMap<Pair<String, String>, String>()

        /** Only a token that opened is kept: a failure is asked again next time. */
        private fun open(origin: String, sealed: String): Opened {
            opened[origin to sealed]?.let { return Opened.Token(it) }
            val result = TokenVault.open(origin, sealed)
            if (result is Opened.Token) {
                if (opened.size >= MAX_OPENED) opened.clear()
                opened[origin to sealed] = result.value
            }
            return result
        }

        private fun JSONObject.storedToken() = StoredToken(text(TOKEN), text(SEALED))

        private fun JSONObject.putStoredToken(stored: StoredToken) {
            if (stored.plain != null) put(TOKEN, stored.plain) else remove(TOKEN)
            if (stored.sealed != null) put(SEALED, stored.sealed) else remove(SEALED)
        }
    }
}
