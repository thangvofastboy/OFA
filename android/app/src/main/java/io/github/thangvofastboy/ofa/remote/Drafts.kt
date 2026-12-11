package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit

private const val PREFS = "drafts"
private const val KEY = "entries"
internal const val MAX_DRAFTS = 32
internal const val MAX_DRAFT_BYTES = 8 * 1024
internal const val DRAFT_TTL_MS = 7L * 24 * 60 * 60 * 1000

data class DraftEntry(
    val key: String,
    val text: String,
    val savedAtMs: Long,
)

fun draftKey(origin: String, paneId: String): String = "$origin|$paneId"

internal fun truncateUtf8(text: String, maxBytes: Int = MAX_DRAFT_BYTES): String {
    if (text.toByteArray(Charsets.UTF_8).size <= maxBytes) return text
    val out = StringBuilder()
    var used = 0
    var idx = 0
    while (idx < text.length) {
        val cp = text.codePointAt(idx)
        val count = Character.charCount(cp)
        val piece = text.substring(idx, idx + count)
        val bytes = piece.toByteArray(Charsets.UTF_8).size
        if (used + bytes > maxBytes) break
        out.append(piece)
        used += bytes
        idx += count
    }
    return out.toString()
}

/** Length-prefixed serialization (`savedAtMs keyChars textChars\n<key><text>\n`) so JVM unit tests need no org.json. */
internal fun encodeDrafts(entries: List<DraftEntry>): String {
    val sb = StringBuilder()
    for (entry in entries) {
        val text = truncateUtf8(entry.text)
        if (entry.key.isBlank() || text.isBlank()) continue
        sb.append(entry.savedAtMs).append(' ')
            .append(entry.key.length).append(' ')
            .append(text.length).append('\n')
            .append(entry.key).append(text).append('\n')
    }
    return sb.toString()
}

internal fun decodeDrafts(raw: String, nowMs: Long): List<DraftEntry> {
    if (raw.isEmpty()) return emptyList()
    val parsed = ArrayList<DraftEntry>()
    var idx = 0
    while (idx < raw.length) {
        val nl = raw.indexOf('\n', idx)
        if (nl < 0) break
        val header = raw.substring(idx, nl).split(' ')
        idx = nl + 1
        if (header.size != 3) break
        val savedAt = header[0].toLongOrNull() ?: break
        val keyLen = header[1].toIntOrNull() ?: break
        val textLen = header[2].toIntOrNull() ?: break
        if (keyLen <= 0 || textLen <= 0 || idx + keyLen + textLen > raw.length) break
        val key = raw.substring(idx, idx + keyLen)
        val text = raw.substring(idx + keyLen, idx + keyLen + textLen)
        idx += keyLen + textLen
        if (idx < raw.length && raw[idx] == '\n') idx++
        if (nowMs - savedAt > DRAFT_TTL_MS) continue
        parsed += DraftEntry(key, truncateUtf8(text), savedAt)
    }
    // Latest entry per key wins; cap to MAX_DRAFTS newest.
    val deduped = LinkedHashMap<String, DraftEntry>()
    for (entry in parsed) {
        deduped.remove(entry.key)
        deduped[entry.key] = entry
    }
    val values = deduped.values.toList()
    return if (values.size > MAX_DRAFTS) values.takeLast(MAX_DRAFTS) else values
}

object Drafts {
    private val lock = Any()
    private var entries: MutableList<DraftEntry> = mutableListOf()

    fun load(context: Context, nowMs: Long = System.currentTimeMillis()) {
        val raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null).orEmpty()
        synchronized(lock) {
            entries = decodeDrafts(raw, nowMs).toMutableList()
        }
    }

    fun get(origin: String, paneId: String, nowMs: Long = System.currentTimeMillis()): String {
        val key = draftKey(origin, paneId)
        synchronized(lock) {
            entries.removeAll { nowMs - it.savedAtMs > DRAFT_TTL_MS }
            return entries.firstOrNull { it.key == key }?.text.orEmpty()
        }
    }

    fun save(
        context: Context,
        origin: String,
        paneId: String,
        text: String,
        nowMs: Long = System.currentTimeMillis(),
    ) {
        val key = draftKey(origin, paneId)
        val trimmed = truncateUtf8(text)
        val encoded = synchronized(lock) {
            entries.removeAll { it.key == key || nowMs - it.savedAtMs > DRAFT_TTL_MS }
            if (trimmed.isNotBlank()) {
                entries += DraftEntry(key, trimmed, nowMs)
                if (entries.size > MAX_DRAFTS) {
                    entries = entries.takeLast(MAX_DRAFTS).toMutableList()
                }
            }
            encodeDrafts(entries)
        }
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putString(KEY, encoded) }
    }

    fun clear(context: Context, origin: String, paneId: String, nowMs: Long = System.currentTimeMillis()) {
        save(context, origin, paneId, "", nowMs)
    }

    fun forgetServer(context: Context, origin: String) {
        val prefix = "$origin|"
        val encoded = synchronized(lock) {
            val changed = entries.removeAll { it.key.startsWith(prefix) }
            if (!changed) return
            encodeDrafts(entries)
        }
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putString(KEY, encoded) }
    }

    internal fun resetForTest() {
        synchronized(lock) { entries = mutableListOf() }
    }
}
