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
            } else if (shift == 0) {
                // Allow tiny live updates only when shift > 0 is tested separately; shift 0 requires clean prefix.
                mismatch = true
                break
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

    @Synchronized
    fun recordLiveFrame(paneId: String?, frame: Frame): PaneHistoryState {
        if (paneId.isNullOrEmpty()) return PaneHistoryState()
        val prev = panes[paneId] ?: PaneHistoryState()
        if (frame.revision == prev.lastRevision) {
            return prev
        }
        val nextTexts = frame.lines
        val appended = if (frame.scrollOffset == 0 && prev.lastLiveTexts.isNotEmpty()) {
            detectScrolledOffRows(prev.lastLiveTexts, prev.lastLiveRows, nextTexts)
        } else {
            emptyList()
        }
        val combined = if (appended.isEmpty()) {
            prev.historyRows
        } else {
            trimBottom(prev.historyRows + appended, maxRows)
        }
        val updated = prev.copy(
            historyRows = combined,
            lastRevision = frame.revision,
            lastLiveTexts = nextTexts,
            lastLiveRows = frame.rows,
        )
        panes[paneId] = updated
        return updated
    }

    @Synchronized
    fun mergePrefetched(paneId: String, chunk: ScrollbackChunk, fgColor: Color): Int {
        if (paneId.isEmpty()) return 0
        val prev = panes[paneId] ?: PaneHistoryState()
        if (!chunk.supported) {
            panes[paneId] = prev.copy(supported = false, hasMoreRemote = false, prefetched = true)
            return 0
        }
        if (chunk.lines.isEmpty()) {
            val earliest = prev.earliestRow ?: chunk.startRow
            panes[paneId] = prev.copy(earliestRow = earliest, hasMoreRemote = chunk.hasMore, prefetched = true)
            return 0
        }
        val styled = chunk.lines.map { line ->
            buildAnnotatedString {
                withStyle(SpanStyle(color = fgColor)) { append(line) }
            }
        }
        val merged: List<AnnotatedString>
        val prepended: Int
        if (prev.earliestRow == null) {
            // Initial prefetch sits directly above the live viewport; trim overlapping live-captured suffix if any.
            val prevTexts = prev.historyRows.map { it.text.trimEnd() }
            val overlap = if (prevTexts.isNotEmpty() && styled.size >= prevTexts.size) {
                var k = 0
                val maxOverlap = minOf(styled.size, prevTexts.size)
                for (len in maxOverlap downTo 1) {
                    val tail = styled.subList(styled.size - len, styled.size).map { it.text.trimEnd() }
                    val head = prevTexts.subList(0, len)
                    if (tail == head) {
                        k = len
                        break
                    }
                }
                k
            } else {
                0
            }
            val headPart = styled.subList(0, styled.size - overlap)
            merged = trimBottom(headPart + prev.historyRows, maxRows)
            prepended = headPart.size
        } else if (chunk.endRow <= prev.earliestRow) {
            val room = (maxRows - prev.historyRows.size).coerceAtLeast(0)
            val added = if (styled.size > room) styled.subList(styled.size - room, styled.size) else styled
            merged = added + prev.historyRows
            prepended = added.size
        } else {
            merged = prev.historyRows
            prepended = 0
        }
        panes[paneId] = prev.copy(
            historyRows = merged,
            earliestRow = minOf(prev.earliestRow ?: chunk.startRow, chunk.startRow),
            hasMoreRemote = chunk.hasMore,
            supported = true,
            prefetched = true,
        )
        return prepended
    }

    private fun trimBottom(rows: List<AnnotatedString>, cap: Int): List<AnnotatedString> =
        if (rows.size <= cap) rows else rows.subList(rows.size - cap, rows.size).toList()
}
