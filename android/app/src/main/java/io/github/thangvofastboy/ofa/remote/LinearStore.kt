package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit
import org.json.JSONArray

private const val MAX_LINEAR_KEY = 256

/**
 * Validates a Linear API key or OAuth token: trimmed, 1..256 chars of visible ASCII
 * so it can safely travel in an HTTP Authorization header.
 */
fun validLinearKey(raw: String): String? {
    val trimmed = raw.trim()
    if (trimmed.isEmpty() || trimmed.length > MAX_LINEAR_KEY) return null
    return trimmed.takeIf { s -> s.all { ch -> ch.code in 0x21..0x7e } }
}

/** OAuth tokens use `Bearer <token>`; personal `lin_api_...` keys are sent verbatim. */
fun linearAuthHeader(key: String): String =
    if (key.startsWith("lin_oauth_")) "Bearer $key" else key

/** Encodes a set of Linear team IDs into a deterministic JSON array string. */
fun encodeLinearTeamIds(ids: Set<String>): String = JSONArray().apply {
    ids.asSequence().map { it.trim() }.filter { it.isNotEmpty() }.distinct().sorted().forEach(::put)
}.toString()

/** Decodes a JSON array string of Linear team IDs, ignoring malformed or blank entries. */
fun decodeLinearTeamIds(raw: String?): Set<String> {
    if (raw.isNullOrBlank()) return emptySet()
    val array = runCatching { JSONArray(raw) }.getOrNull() ?: return emptySet()
    val result = LinkedHashSet<String>()
    for (i in 0 until array.length()) {
        val value = array.optString(i).trim()
        if (value.isNotEmpty()) result.add(value)
    }
    return result
}

/** Keeps saved IDs present in [availableTeams], falling back to the first team if none remain valid. */
fun resolveLinearTeamSelection(savedIds: Set<String>, availableTeams: List<LinearTeam>): Set<String> {
    if (availableTeams.isEmpty()) return emptySet()
    val validIds = availableTeams.mapTo(HashSet()) { it.id }
    val kept = savedIds.filterTo(LinkedHashSet()) { it in validIds }
    return if (kept.isNotEmpty()) kept else setOf(availableTeams.first().id)
}

/** Toggles [teamId] in [current], refusing to remove the last remaining selected team. */
fun toggleLinearTeamSelection(current: Set<String>, teamId: String): Set<String> {
    if (teamId !in current) return current + teamId
    return if (current.size > 1) current - teamId else current
}

/**
 * Keeps the user's Linear API key sealed in [TokenVault] (app-private SharedPreferences,
 * excluded from cloud backups by AndroidManifest).
 */
class LinearStore(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun loadKey(): String? {
        val sealed = prefs.getString(KEY_SEALED, null)
        if (sealed != null) {
            when (val opened = TokenVault.open(AAD_KEY, sealed)) {
                is Opened.Token -> return validLinearKey(opened.value)
                Opened.Lost, Opened.Unavailable -> {}
            }
        }
        return prefs.getString(KEY_PLAIN, null)?.let(::validLinearKey)
    }

    fun saveKey(raw: String): Boolean {
        val key = validLinearKey(raw) ?: return false
        val sealed = TokenVault.seal(AAD_KEY, key)
        prefs.edit {
            if (sealed != null) {
                putString(KEY_SEALED, sealed)
                remove(KEY_PLAIN)
            } else {
                putString(KEY_PLAIN, key)
                remove(KEY_SEALED)
            }
        }
        return true
    }

    fun clearKey() {
        prefs.edit {
            remove(KEY_SEALED)
            remove(KEY_PLAIN)
            remove(KEY_TEAM_ID)
            remove(KEY_TEAM_IDS)
            remove(KEY_TEAM_IDS_JSON)
            remove(KEY_VIEW_MODE)
        }
    }

    fun hasKey(): Boolean = loadKey() != null

    fun selectedTeamId(): String? = prefs.getString(KEY_TEAM_ID, null)?.takeIf { it.isNotEmpty() }

    fun setSelectedTeamId(teamId: String?) {
        prefs.edit {
            if (teamId.isNullOrEmpty()) remove(KEY_TEAM_ID) else putString(KEY_TEAM_ID, teamId)
        }
    }

    fun selectedTeamIds(): Set<String> {
        val fromJson = decodeLinearTeamIds(prefs.getString(KEY_TEAM_IDS_JSON, null))
        if (fromJson.isNotEmpty()) return fromJson
        val multi = prefs.getStringSet(KEY_TEAM_IDS, null)?.filterTo(LinkedHashSet()) { it.isNotEmpty() }
        if (!multi.isNullOrEmpty()) return multi
        return selectedTeamId()?.let { setOf(it) }.orEmpty()
    }

    fun setSelectedTeamIds(ids: Set<String>) {
        val clean = ids.map { it.trim() }.filterTo(LinkedHashSet()) { it.isNotEmpty() }
        prefs.edit(commit = true) {
            putString(KEY_TEAM_IDS_JSON, encodeLinearTeamIds(clean))
            putStringSet(KEY_TEAM_IDS, HashSet(clean))
            if (clean.size == 1) putString(KEY_TEAM_ID, clean.first()) else remove(KEY_TEAM_ID)
        }
    }

    fun viewMode(): String = prefs.getString(KEY_VIEW_MODE, "issues") ?: "issues"

    fun setViewMode(mode: String) {
        prefs.edit { putString(KEY_VIEW_MODE, mode) }
    }

    companion object {
        private const val PREFS = "linear"
        private const val AAD_KEY = "linear-api-key"
        private const val KEY_SEALED = "api_key_sealed"
        private const val KEY_PLAIN = "api_key_plain"
        private const val KEY_TEAM_ID = "selected_team_id"
        private const val KEY_TEAM_IDS = "selected_team_ids"
        private const val KEY_TEAM_IDS_JSON = "selected_team_ids_json"
        private const val KEY_VIEW_MODE = "view_mode"
    }
}
