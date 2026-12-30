package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle

internal const val MAX_CACHED_HISTORY_ROWS = 2_000
internal const val MAX_CACHED_PANES = 6
internal const val MAX_ANSI_ROW_CACHE = 1_024
internal const val SCROLLBACK_PREFETCH_LINES = 250

private data class AnsiRowKey(val colorsHash: Int, val rawRow: String)

/** Bounded LRU cache mapping raw terminal row slices + theme hash to Compose `AnnotatedString`s. */
internal class AnsiRowCache(private val maxEntries: Int = MAX_ANSI_ROW_CACHE) {
    private val map = object : LinkedHashMap<AnsiRowKey, AnnotatedString>(maxEntries + 1, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<AnsiRowKey, AnnotatedString>?): Boolean =
            size > maxEntries
    }

    @Synchronized
    fun getOrPut(colorsHash: Int, rawRow: String, build: () -> AnnotatedString): AnnotatedString {
        val key = AnsiRowKey(colorsHash, rawRow)
        return map[key] ?: build().also { map[key] = it }
    }

    @Synchronized
    fun size(): Int = map.size
}

/**
 * Compares consecutive live frames (`scrollOffset == 0`) to recover rows that just scrolled off
 * the top edge of the viewport, preserving their ANSI styling.
 */
internal fun detectScrolledOffRows(
    prevTexts: List<String>,
    prevRows: List<AnnotatedString>,
    nextTexts: List<String>,
): List<AnnotatedString> {
    if (prevTexts.isEmpty() || nextTexts.isEmpty() || prevTexts.size != prevRows.size) return emptyList()
    val lastContent = prevTexts.indexOfLast { it.isNotBlank() }
    if (lastContent <= 0) return emptyList()

    val maxShift = lastContent.coerceAtMost(prevTexts.size - 1)
    for (shift in 0..maxShift) {
        val available = (lastContent + 1 - shift).coerceAtMost(nextTexts.size)
        if (available < 3 && shift > 0) continue
        var matched = 0
        var nonBlankMatched = 0
        var mismatch = false
        val window = minOf(available, 8)
        for (i in 0 until window) {
            val prevLine = prevTexts[shift + i].trimEnd()
            val nextLine = nextTexts[i].trimEnd()
            if (prevLine == nextLine) {
                matched++
                if (prevLine.isNotEmpty()) nonBlankMatched++
            } else {
                mismatch = true
                break
            }
        }
        if (!mismatch && nonBlankMatched >= 1 && matched == window) {
            return if (shift == 0) emptyList() else prevRows.subList(0, shift).toList()
        }
    }
    return emptyList()
}

internal data class PaneHistoryState(
    val historyRows: List<AnnotatedString> = emptyList(),
    val earliestRow: Int? = null,
    val hasMoreRemote: Boolean = false,
    val supported: Boolean = true,
    val prefetched: Boolean = false,
    val lastRevision: String? = null,
    val lastLiveTexts: List<String> = emptyList(),
    val lastLiveRows: List<AnnotatedString> = emptyList(),
    /** Position of `historyRows[0]` among every row this pane captured: down on a prepend, up on a trim. */
    val rowBase: Long = 0,
)

/**
 * Per-pane LRU scrollback store combining:
 * 1) pre-fetched older scrollback lines read from the daemon (`POST /api/terminal/scrollback`), and
 * 2) styled live rows incrementally captured as terminal output scrolls upward.
 */
internal class TermScrollCache(
    private val maxPanes: Int = MAX_CACHED_PANES,
    private val maxRows: Int = MAX_CACHED_HISTORY_ROWS,
) {
    private val panes = object : LinkedHashMap<String, PaneHistoryState>(maxPanes + 1, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, PaneHistoryState>?): Boolean =
            size > maxPanes
    }

    @Synchronized
    fun stateOf(paneId: String?): PaneHistoryState =
        if (paneId.isNullOrEmpty()) PaneHistoryState() else panes[paneId] ?: PaneHistoryState()

    /** [recordLiveFrame], with the state it replaced, read under the same lock. */
    @Synchronized
    fun recordLiveFrameFrom(paneId: String?, frame: Frame): Pair<PaneHistoryState, PaneHistoryState> =
        stateOf(paneId) to recordLiveFrame(paneId, frame)

    @Synchronized
    fun recordLiveFrame(paneId: String?, frame: Frame): PaneHistoryState {
        if (paneId.isNullOrEmpty()) return PaneHistoryState()
        val prev = panes[paneId] ?: PaneHistoryState()
        if (frame.scrollOffset != 0 || frame.revision == prev.lastRevision) {
            return prev
        }
        val nextTexts = frame.lines
        val appended = detectScrolledOffRows(prev.lastLiveTexts, prev.lastLiveRows, nextTexts)
        val combined = if (appended.isEmpty()) {
            prev.historyRows
        } else {
            trimBottom(prev.historyRows + appended, maxRows)
        }
        val dropped = prev.historyRows.size + appended.size - combined.size
        val updated = prev.copy(
            historyRows = combined,
            earliestRow = prev.earliestRow?.plus(dropped),
            rowBase = prev.rowBase + dropped,
            hasMoreRemote = prev.hasMoreRemote && combined.size < maxRows,
            lastRevision = frame.revision,
            lastLiveTexts = nextTexts,
            lastLiveRows = frame.rows,
        )
        panes[paneId] = updated
        return updated
    }

    @Synchronized
    fun mergePrefetched(paneId: String, chunk: ScrollbackChunk, fgColor: Color): Int {
        if (paneId.isEmpty() || chunk.paneId != paneId) return 0
        val prev = panes[paneId] ?: PaneHistoryState()
        if (!chunk.supported) {
            panes[paneId] = prev.copy(supported = false, hasMoreRemote = false, prefetched = true)
            return 0
        }
        if (chunk.lines.isEmpty()) {
            val earliest = prev.earliestRow ?: chunk.startRow
            panes[paneId] = prev.copy(earliestRow = earliest, hasMoreRemote = false, prefetched = true)
            return 0
        }
        val earliest = prev.earliestRow
        if (earliest != null && chunk.endRow > earliest) return 0
        val overlap = if (earliest == null && prev.historyRows.isNotEmpty()) {
            val remote = chunk.lines.map { it.trimEnd() }
            val local = prev.historyRows.take(remote.size).map { it.text.trimEnd() }
            (local.size downTo 1).firstOrNull { len ->
                remote.subList(remote.size - len, remote.size) == local.subList(0, len)
            } ?: 0
        } else {
            0
        }
        val room = (maxRows - prev.historyRows.size).coerceAtLeast(0)
        val end = chunk.lines.size - overlap
        val start = (end - room).coerceAtLeast(0)
        val added = chunk.lines.subList(start, end).map { line ->
            buildAnnotatedString {
                withStyle(SpanStyle(color = fgColor)) { append(line) }
            }
        }
        panes[paneId] = prev.copy(
            historyRows = if (added.isEmpty()) prev.historyRows else added + prev.historyRows,
            earliestRow = if (room > 0) chunk.startRow + start else earliest,
            hasMoreRemote = chunk.hasMore && added.size < room,
            rowBase = prev.rowBase - added.size,
            supported = true,
            prefetched = true,
        )
        return added.size
    }

    private fun trimBottom(rows: List<AnnotatedString>, cap: Int): List<AnnotatedString> =
        if (rows.size <= cap) rows else rows.subList(rows.size - cap, rows.size).toList()
}
