package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit

const val DRAFTS_MAX_ITEMS = 32
const val DRAFTS_MAX_BYTES = 8 * 1024
const val DRAFTS_MAX_AGE_MS = 7 * 24 * 60 * 60 * 1000L

/** How long the prompt line waits after the last keystroke before its draft is saved. */
const val DRAFT_SAVE_DELAY_MS = 400L

/** A line typed for an agent and not sent yet, and when it was last saved. */
data class Draft(val text: String, val savedAt: Long)

/** One entry per agent: a pane id is only unique within one computer. */
fun draftKey(origin: String, paneId: String): String = "$origin|$paneId"

/** The time saved, a space, then the text as typed (it may hold spaces and new lines). */
fun encodeDraft(draft: Draft): String = "${draft.savedAt} ${draft.text}"

/**
 * The draft in a stored value, or null when it is corrupt, blank, over [DRAFTS_MAX_BYTES] (UTF-8, which is
 * what Vietnamese costs) or older than 7 days at `now`. A clock set back leaves a draft in place.
 */
fun decodeDraft(stored: Any?, now: Long): Draft? {
    val encoded = stored as? String ?: return null
    val at = encoded.substringBefore(' ').toLongOrNull() ?: return null
    val text = encoded.substringAfter(' ', "")
    if (text.isBlank() || text.toByteArray(Charsets.UTF_8).size > DRAFTS_MAX_BYTES) return null
    return Draft(text, at).takeIf { now - at <= DRAFTS_MAX_AGE_MS }
}

/** The keys of `stored` to remove at `now`: every value that is not a live draft, then all but the newest [DRAFTS_MAX_ITEMS]. */
fun evictedDrafts(stored: Map<String, *>, now: Long): Set<String> {
    val drafts = stored.mapValues { decodeDraft(it.value, now) }
    val live = drafts.filterValues { it != null }.keys.sortedByDescending { drafts[it]?.savedAt }
    return drafts.filterValues { it == null }.keys + live.drop(DRAFTS_MAX_ITEMS)
}

/**
 * The unsent prompt lines of one computer's agents, kept across restarts in the SharedPreferences file
 * `drafts` (never `settings`, which the bubble watches; off cloud backup, as the app allows none). It
 * holds what the user typed, which may be a secret: it is never logged. Used on the main thread.
 */
class Drafts internal constructor(
    private val origin: String,
    private val stored: () -> Map<String, *>,
    /** Writes each value, removing the keys mapped to null. */
    private val write: (Map<String, String?>) -> Unit,
) {
    // The keys of the lines being sent, once per send: their drafts stay until the line is typed.
    private val sending = mutableListOf<String>()

    fun load(paneId: String, now: Long = System.currentTimeMillis()): String =
        decodeDraft(stored()[draftKey(origin, paneId)], now)?.text.orEmpty()

    /**
     * Keeps `text` as the agent's draft, or forgets it when blank. A blank line while its send is out
     * leaves the draft, so a send that fails keeps it. A line over the limit is not kept; the older
     * draft stays, rather than losing both.
     */
    fun save(paneId: String, text: String, now: Long = System.currentTimeMillis()) {
        val key = draftKey(origin, paneId)
        if (text.isBlank() && key in sending) return
        val value = encodeDraft(Draft(text, now)).takeIf { decodeDraft(it, now) != null }
        if (value == null && text.isNotBlank()) return
        write(mapOf(key to value) + evictedDrafts(stored() + (key to value), now).associateWith { null })
    }

    /**
     * Types `text`, the agent's line, through `type`. The draft goes once that returns; when it throws,
     * the draft stays. A draft saved meanwhile with other text is the user's next line and stays too.
     */
    suspend fun send(paneId: String?, text: String, type: suspend () -> Unit) {
        if (paneId == null) return type()
        val key = draftKey(origin, paneId)
        sending += key
        try {
            type()
        } finally {
            sending -= key
        }
        if (load(paneId) == text) save(paneId, "")
    }
}

fun Drafts(context: Context, origin: String): Drafts {
    val prefs = context.getSharedPreferences("drafts", Context.MODE_PRIVATE)
    return Drafts(origin, { prefs.all }) { changes ->
        prefs.edit { changes.forEach { (key, value) -> if (value == null) remove(key) else putString(key, value) } }
    }
}
