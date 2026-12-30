package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * A view scrolled up while output arrives keeps the same row on top. The list is history rows then
 * live rows, keyed by position below the cap, so LazyList itself never moves the view there; only
 * [historyAnchorShift] does. At the cap rows are keyed by number and [lazyKeysFollow] trims are LazyList's.
 */
class TermScrollAnchorTest {
    private val pane = "%1"
    private val rows = 10

    private fun frame(first: Int, revision: String) =
        List(rows) { "line-${first + it}" }.let { texts ->
            Frame(texts.map { AnnotatedString(it) }, 80, Color.Black, Color.White, revision)
        }

    private fun screen(state: PaneHistoryState, live: Frame) = state.historyRows.map { it.text } + live.lines

    private fun assertTopKept(before: PaneHistoryState, beforeLive: Frame, after: PaneHistoryState, afterLive: Frame, first: Int) {
        val top = screen(before, beforeLive)[first]
        val moved = first + historyAnchorShift(before, after)
        assertEquals(top, screen(after, afterLive)[moved])
    }

    /** A cache holding `line-0 .. line-(history-1)` in history and the next rows live. */
    private fun filled(cache: TermScrollCache, history: Int): Pair<PaneHistoryState, Frame> {
        var live = frame(0, "r0")
        cache.recordLiveFrame(pane, live)
        var state = cache.stateOf(pane)
        for (step in 1..history) {
            live = frame(step, "r$step")
            state = cache.recordLiveFrame(pane, live)
        }
        return state to live
    }

    @Test
    fun appendIntoHistoryKeepsAHistoryRowOnTop() {
        val cache = TermScrollCache(maxRows = 50)
        val (before, live) = filled(cache, 10)
        val next = frame(12, "next")
        val after = cache.recordLiveFrame(pane, next)
        assertEquals(12, after.historyRows.size)
        assertTopKept(before, live, after, next, first = 3)
    }

    @Test
    fun appendIntoHistoryKeepsALiveRowOnTop() {
        val cache = TermScrollCache(maxRows = 50)
        val (before, live) = filled(cache, 10)
        val next = frame(12, "next")
        val after = cache.recordLiveFrame(pane, next)
        assertTopKept(before, live, after, next, first = 12)
    }

    @Test
    fun trimAtTheCapKeepsTheTopRow() {
        val cache = TermScrollCache(maxRows = 10)
        val (before, live) = filled(cache, 10)
        val next = frame(13, "next")
        val after = cache.recordLiveFrame(pane, next)
        assertEquals(10, after.historyRows.size)
        assertTopKept(before, live, after, next, first = 5)
    }

    @Test
    fun prefetchPrependKeepsTheTopRow() {
        val cache = TermScrollCache(maxRows = 50)
        val (before, live) = filled(cache, 10)
        // The daemon's rows 0..9 are already local; it sends the 5 before them as older scrollback.
        cache.mergePrefetched(pane, ScrollbackChunk(supported = true, paneId = pane, startRow = 0, endRow = 5, hasMore = false, lines = List(5) { "old-$it" }), Color.White)
        val after = cache.stateOf(pane)
        assertEquals(15, after.historyRows.size)
        assertTopKept(before, live, after, live, first = 3)
    }

    @Test
    fun aShiftCancelledByAGestureCarriesIntoTheNextOne() {
        val cache = TermScrollCache(maxRows = 50)
        val (before, live) = filled(cache, 10)
        // A prefetch whose jump was cancelled, then output that trims nothing: the jump from `before` still holds.
        cache.mergePrefetched(pane, ScrollbackChunk(supported = true, paneId = pane, startRow = 0, endRow = 5, hasMore = false, lines = List(5) { "old-$it" }), Color.White)
        val next = frame(12, "next")
        val after = cache.recordLiveFrame(pane, next)
        assertTopKept(before, live, after, next, first = 3)

        val capped = TermScrollCache(maxRows = 10)
        val (start, startLive) = filled(capped, 10)
        capped.recordLiveFrame(pane, frame(13, "a"))
        val end = frame(15, "b")
        assertTopKept(start, startLive, capped.recordLiveFrame(pane, end), end, first = 6)
    }
}
