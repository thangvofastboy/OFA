package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit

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
        }
    }

    fun hasKey(): Boolean = loadKey() != null

    fun selectedTeamId(): String? = prefs.getString(KEY_TEAM_ID, null)?.takeIf { it.isNotEmpty() }

    fun setSelectedTeamId(teamId: String?) {
        prefs.edit {
            if (teamId.isNullOrEmpty()) remove(KEY_TEAM_ID) else putString(KEY_TEAM_ID, teamId)
        }
    }

    companion object {
        private const val PREFS = "linear"
        private const val AAD_KEY = "linear-api-key"
        private const val KEY_SEALED = "api_key_sealed"
        private const val KEY_PLAIN = "api_key_plain"
        private const val KEY_TEAM_ID = "selected_team_id"
    }
}
