package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit
import java.util.concurrent.Executors
import org.json.JSONObject

internal const val NOTICE_CONTENT_COOLDOWN_MS = 180_000L
internal const val MAX_RECENT_NOTICES = 128
internal const val RESTART_FRESH_WINDOW_SEC = 60L

private val WHITESPACE_RUN = Regex("\\s+")

internal fun normalizeNoticeText(raw: String?): String =
    raw?.trim()?.replace(WHITESPACE_RUN, " ")?.lowercase().orEmpty()

/**
 * Computes a normalized deduplication key for a [Notice].
 *
 * Intentionally omits [NoticeKind] when title or detail is visible so an identical alert emitted
 * via both `BLOCKED` polling and `EVENT` feed collapses to a single notification.
 */
internal fun noticeContentKey(notice: Notice): String {
    val normTitle = normalizeNoticeText(notice.title)
    val normDetail = normalizeNoticeText(notice.detail)
    if (normTitle.isEmpty() && normDetail.isEmpty()) {
        val item = notice.paneId ?: notice.proposalId?.toString() ?: notice.id.toString()
        return "${notice.origin}\u0000${notice.kind}\u0000$item"
    }
    return "${notice.origin}\u0000${notice.paneId.orEmpty()}\u0000$normTitle\u0000$normDetail"
}

/**
 * Advances the per-origin event high-water mark cleanly across normal polls, initial attach,
 * and PC daemon/app restarts where the monotonic event id resets below `lastSeenId`.
 */
internal fun advanceEventWatermark(
    lastSeenId: Long?,
    items: List<RemoteNotice>,
    nowEpochSec: Long = System.currentTimeMillis() / 1000L,
): Pair<Long, List<RemoteNotice>> {
    if (lastSeenId == null) {
        return (items.maxOfOrNull { it.id } ?: 0L) to emptyList()
    }
    if (items.isEmpty()) {
        return lastSeenId to emptyList()
    }
    val maxId = items.maxOf { it.id }
    if (maxId < lastSeenId) {
        val freshCutoff = nowEpochSec - RESTART_FRESH_WINDOW_SEC
        val freshAfterRestart = items.filter { it.createdEpoch > 0L && it.createdEpoch >= freshCutoff }
        return maxId to freshAfterRestart
    }
    val nextSeen = maxOf(lastSeenId, maxId)
    val fresh = items.filter { it.id > lastSeenId }
    return nextSeen to fresh
}

/**
 * Pure, framework-free anti-spam notification state shared between foreground [HomeScreen] and
 * background [BubbleService].
 */
internal class NoticeDedupeState(
    internal val lastEventIds: MutableMap<String, Long> = HashMap(),
    internal val blockedAlerted: MutableMap<Pair<String, String>, Long?> = HashMap(),
    internal val recentContent: LinkedHashMap<String, Long> = LinkedHashMap(),
) {
    fun lastEventId(origin: String): Long? = lastEventIds[origin]

    /** Updates the watermark; returns `true` when it changed so disk writes happen only on change. */
    fun setLastEventId(origin: String, id: Long): Boolean {
        val prev = lastEventIds[origin]
        if (prev == id) return false
        lastEventIds[origin] = id
        return true
    }

    /**
     * Records a notification about to be posted unless an identical message for the same host/pane
     * was already posted within [NOTICE_CONTENT_COOLDOWN_MS].
     */
    fun tryRecordPost(notice: Notice, nowMs: Long): Boolean {
        pruneRecent(nowMs)
        val key = noticeContentKey(notice)
        val prev = recentContent[key]
        if (prev != null && nowMs - prev < NOTICE_CONTENT_COOLDOWN_MS) {
            return false
        }
        recentContent.remove(key)
        recentContent[key] = nowMs
        while (recentContent.size > MAX_RECENT_NOTICES) {
            val eldest = recentContent.keys.firstOrNull() ?: break
            recentContent.remove(eldest)
        }
        return true
    }

    /**
     * Claims `(origin, paneId, stateSeq)` so the same blocked state is not notified twice across
     * foreground and background paths.
     */
    fun tryClaimBlocked(origin: String, paneId: String, stateSeq: Long?): Boolean {
        val key = origin to paneId
        if (key in blockedAlerted && blockedAlerted[key] == stateSeq) {
            return false
        }
        blockedAlerted[key] = stateSeq
        return true
    }

    /** Seeds already-blocked panes on initial foreground attach without emitting alerts. */
    fun seedBlocked(origin: String, activeBlocked: Set<Pair<String, Long?>>) {
        activeBlocked.forEach { (paneId, seq) ->
            val key = origin to paneId
            if (key !in blockedAlerted || blockedAlerted[key] != seq) {
                blockedAlerted[key] = seq
            }
        }
    }

    /** Drops claims for panes that resumed or disappeared so future blocks notify freshly. */
    fun reconcileBlocked(origin: String, activeBlocked: Set<Pair<String, Long?>>) {
        val activeMap = activeBlocked.toMap()
        val iter = blockedAlerted.entries.iterator()
        while (iter.hasNext()) {
            val entry = iter.next()
            if (entry.key.first != origin) continue
            val paneId = entry.key.second
            if (paneId !in activeMap || activeMap[paneId] != entry.value) {
                iter.remove()
            }
        }
    }

    /** Drops state for unpaired computers. Returns `true` if persisted state changed. */
    fun retainOrigins(origins: Set<String>, nowMs: Long): Boolean {
        var changed = false
        val evIter = lastEventIds.keys.iterator()
        while (evIter.hasNext()) {
            if (evIter.next() !in origins) {
                evIter.remove()
                changed = true
            }
        }
        blockedAlerted.keys.removeAll { it.first !in origins }
        val contentIter = recentContent.entries.iterator()
        while (contentIter.hasNext()) {
            val entry = contentIter.next()
            val entryOrigin = entry.key.substringBefore('\u0000')
            if (entryOrigin !in origins || nowMs - entry.value >= NOTICE_CONTENT_COOLDOWN_MS) {
                contentIter.remove()
                changed = true
            }
        }
        return changed
    }

    fun pruneRecent(nowMs: Long) {
        val iter = recentContent.entries.iterator()
        while (iter.hasNext()) {
            val at = iter.next().value
            if (nowMs - at >= NOTICE_CONTENT_COOLDOWN_MS || at > nowMs + NOTICE_CONTENT_COOLDOWN_MS) {
                iter.remove()
            }
        }
    }

    fun encode(nowMs: Long): String {
        pruneRecent(nowMs)
        val evJson = JSONObject()
        lastEventIds.forEach { (origin, id) -> evJson.put(origin, id) }
        val recentJson = JSONObject()
        recentContent.forEach { (key, ts) -> recentJson.put(key, ts) }
        return JSONObject()
            .put("events", evJson)
            .put("recent", recentJson)
            .toString()
    }

    companion object {
        fun decode(raw: String?, nowMs: Long): NoticeDedupeState {
            val state = NoticeDedupeState()
            if (raw.isNullOrBlank()) return state
            val root = runCatching { JSONObject(raw) }.getOrNull() ?: return state
            root.optJSONObject("events")?.let { ev ->
                val keys = ev.keys()
                while (keys.hasNext()) {
                    val origin = keys.next()
                    val id = ev.optLong(origin, -1L)
                    if (origin.isNotEmpty() && id >= 0L) {
                        state.lastEventIds[origin] = id
                    }
                }
            }
            root.optJSONObject("recent")?.let { rec ->
                val entries = mutableListOf<Pair<String, Long>>()
                val keys = rec.keys()
                while (keys.hasNext()) {
                    val k = keys.next()
                    val ts = rec.optLong(k, -1L)
                    if (ts > 0L && nowMs - ts < NOTICE_CONTENT_COOLDOWN_MS && ts <= nowMs + NOTICE_CONTENT_COOLDOWN_MS) {
                        entries.add(k to ts)
                    }
                }
                entries.sortedBy { it.second }.takeLast(MAX_RECENT_NOTICES).forEach { (k, ts) ->
                    state.recentContent[k] = ts
                }
            }
            return state
        }
    }
}

/**
 * Process-wide persisted deduplication ledger shared by [BubbleService] and [HomeScreen].
 */
internal object NoticeLedger {
    private const val PREFS = "notice_ledger"
    private const val KEY = "state_v1"

    private val lock = Any()
    private var state: NoticeDedupeState? = null

    private fun ensureLoaded(context: Context, nowMs: Long): NoticeDedupeState {
        state?.let { return it }
        val prefs = context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val raw = runCatching { prefs.getString(KEY, null) }.getOrNull()
        return NoticeDedupeState.decode(raw, nowMs).also { state = it }
    }

    // Encodes off the caller's thread (often Main); one thread keeps the writes in order.
    private val writer = Executors.newSingleThreadExecutor()
    private var writePending = false

    /** Called under [lock]: changes before the writer runs share one write. */
    private fun persist(context: Context) {
        if (writePending) return
        writePending = true
        val app = context.applicationContext
        writer.execute {
            val text = synchronized(lock) {
                writePending = false
                state?.encode(System.currentTimeMillis())
            } ?: return@execute
            app.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putString(KEY, text) }
        }
    }

    fun lastEventId(context: Context, origin: String): Long? = synchronized(lock) {
        ensureLoaded(context, System.currentTimeMillis()).lastEventId(origin)
    }

    fun setLastEventId(context: Context, origin: String, id: Long) {
        val nowMs = System.currentTimeMillis()
        synchronized(lock) {
            val current = ensureLoaded(context, nowMs)
            if (current.setLastEventId(origin, id)) {
                persist(context)
            }
        }
    }

    fun tryRecordPost(context: Context, notice: Notice, nowMs: Long = System.currentTimeMillis()): Boolean =
        synchronized(lock) {
            val current = ensureLoaded(context, nowMs)
            val accepted = current.tryRecordPost(notice, nowMs)
            if (accepted) persist(context)
            accepted
        }

    fun tryClaimBlocked(context: Context, origin: String, paneId: String, stateSeq: Long?): Boolean =
        synchronized(lock) {
            ensureLoaded(context, System.currentTimeMillis()).tryClaimBlocked(origin, paneId, stateSeq)
        }

    fun seedBlocked(context: Context, origin: String, activeBlocked: Set<Pair<String, Long?>>) {
        synchronized(lock) {
            ensureLoaded(context, System.currentTimeMillis()).seedBlocked(origin, activeBlocked)
        }
    }

    fun reconcileBlocked(context: Context, origin: String, activeBlocked: Set<Pair<String, Long?>>) {
        synchronized(lock) {
            ensureLoaded(context, System.currentTimeMillis()).reconcileBlocked(origin, activeBlocked)
        }
    }

    fun retainOrigins(context: Context, origins: Set<String>) {
        val nowMs = System.currentTimeMillis()
        synchronized(lock) {
            val current = ensureLoaded(context, nowMs)
            if (current.retainOrigins(origins, nowMs)) {
                persist(context)
            }
        }
    }
}
