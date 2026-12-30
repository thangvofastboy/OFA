package io.github.thangvofastboy.ofa.remote

import android.app.NotificationManager
import android.content.Context
import androidx.core.content.edit
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * SharedPreferences file the notice state is saved in. Its own file, kept out of the files the
 * watcher listens to: a save after each round must not wake the loop again.
 */
internal const val NOTICE_PREFS = "fleet_notices"
private const val NOTICE_KEY = "state"

/** At most this many panes' questions are saved; the live cache in memory keeps more. */
internal const val MAX_SAVED_QUESTIONS = 16
private const val MAX_NOTICE_STATE_CHARS = 64 * 1024

/** A pane's question as saved: its stateSeq and a [questionHash], never the question's text. */
data class SavedQuestion(val stateSeq: Long?, val hash: Int)

/**
 * What a round of notices leaves for the next one, saved so a new process (or a background job)
 * can carry on: the notices on screen ([kept]), the "N more" counts, the abilities and app lock
 * they were drawn with, and each blocked pane's last question as `(origin, pane)` keys.
 */
data class NoticeState(
    val kept: Set<NoticeKey> = emptySet(),
    val shownMore: Map<String, Int> = emptyMap(),
    val shownAbilities: Map<String, Abilities> = emptyMap(),
    val shownLocked: Boolean? = null,
    val questions: Map<Pair<String, String>, SavedQuestion> = emptyMap(),
)

/**
 * Hashes exactly what [sameQuestion] compares (the lines and the choices), so a highlight move or
 * a countdown tick is no change. List and data-class hashes depend only on the values, so the
 * same question hashes the same in another process.
 */
internal fun questionHash(question: AgentQuestion): Int = 31 * question.question.hashCode() + question.choices.hashCode()

/**
 * The state with only the notices still on screen (`activeIds`, the posted notification ids): a
 * reboot, a force stop or an update clears the screen but not the saved file, and a notice kept
 * that is not there would never be posted again while taking a slot.
 */
fun NoticeState.onScreen(activeIds: Set<Int>): NoticeState =
    copy(kept = kept.filterTo(LinkedHashSet()) { noticeId(it) in activeIds }, shownMore = shownMore.filterKeys { moreId(it) in activeIds })

/** The saved state as far as it is still on screen; for a new owner of the notices. */
internal fun loadShownNoticeState(context: Context): NoticeState {
    val active = runCatching { context.getSystemService(NotificationManager::class.java).activeNotifications }.getOrDefault(emptyArray())
    return loadNoticeState(context).onScreen(active.mapTo(HashSet()) { it.id })
}

/** The caps hold here, so a saved file is bounded whatever state was handed in. */
fun NoticeState.encode(): String {
    val keptJson = JSONArray()
    kept.take(MAX_NOTICES_ON_SCREEN).forEach { keptJson.put(JSONObject().put("k", it.kind.name).put("o", it.origin).put("i", it.item)) }
    val moreJson = JSONObject()
    shownMore.entries.take(MAX_SNAPSHOT_COMPUTERS).forEach { (origin, count) -> moreJson.put(origin, count) }
    val abilitiesJson = JSONObject()
    shownAbilities.entries.take(MAX_SNAPSHOT_COMPUTERS).forEach { (origin, it) ->
        abilitiesJson.put(origin, JSONObject().put("a", it.approve ?: JSONObject.NULL).put("s", it.secretRefused))
    }
    val questionsJson = JSONArray()
    questions.entries.take(MAX_SAVED_QUESTIONS).forEach { (key, saved) ->
        questionsJson.put(
            JSONObject().put("o", key.first).put("p", key.second).put("s", saved.stateSeq ?: JSONObject.NULL).put("h", saved.hash),
        )
    }
    return JSONObject()
        .put("kept", keptJson)
        .put("more", moreJson)
        .put("abilities", abilitiesJson)
        .put("locked", shownLocked ?: JSONObject.NULL)
        .put("q", questionsJson)
        .toString()
}

/** The state `text` holds; nothing saved, garbage or an oversized file is the empty state, and broken entries are skipped. */
fun decodeNoticeState(text: String?): NoticeState {
    if (text == null || text.length > MAX_NOTICE_STATE_CHARS) return NoticeState()
    val root = try {
        JSONObject(text)
    } catch (_: JSONException) {
        return NoticeState()
    }
    return NoticeState(
        kept = root.objects("kept").mapNotNull { item ->
            val kind = NoticeKind.entries.firstOrNull { it.name == item.optString("k") } ?: return@mapNotNull null
            val origin = item.text("o") ?: return@mapNotNull null
            val id = item.text("i") ?: return@mapNotNull null
            NoticeKey(kind, origin, id)
        }.take(MAX_NOTICES_ON_SCREEN).toSet(),
        shownMore = root.optJSONObject("more").entries().mapNotNull { (origin, value) ->
            (value as? Int)?.let { origin to it }
        }.take(MAX_SNAPSHOT_COMPUTERS).toMap(),
        shownAbilities = root.optJSONObject("abilities").entries().mapNotNull { (origin, value) ->
            val item = value as? JSONObject ?: return@mapNotNull null
            origin to Abilities(item.opt("a") as? Boolean, item.optBoolean("s"))
        }.take(MAX_SNAPSHOT_COMPUTERS).toMap(),
        shownLocked = root.opt("locked") as? Boolean,
        questions = root.objects("q").mapNotNull { item ->
            val origin = item.text("o") ?: return@mapNotNull null
            val pane = item.text("p") ?: return@mapNotNull null
            val hash = item.opt("h") as? Int ?: return@mapNotNull null
            (origin to pane) to SavedQuestion(item.long("s"), hash)
        }.take(MAX_SAVED_QUESTIONS).toMap(),
    )
}

/** A value of another type (a tampered file) reads as nothing saved. */
internal fun loadNoticeState(context: Context): NoticeState {
    val prefs = context.getSharedPreferences(NOTICE_PREFS, Context.MODE_PRIVATE)
    return decodeNoticeState(try { prefs.getString(NOTICE_KEY, null) } catch (_: ClassCastException) { null })
}

internal fun saveNoticeState(context: Context, state: NoticeState) = saveEncodedNoticeState(context, state.encode())

/** As [saveNoticeState], for a caller that encoded off the main thread. */
internal fun saveEncodedNoticeState(context: Context, text: String) {
    context.getSharedPreferences(NOTICE_PREFS, Context.MODE_PRIVATE).edit { putString(NOTICE_KEY, text) }
}

private fun JSONObject?.entries(): List<Pair<String, Any?>> =
    this?.keys()?.asSequence()?.map { it to opt(it) }?.toList().orEmpty()
