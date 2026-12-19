package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TermScrollCacheBoundsTest {
    private fun chunk(start: Int, end: Int, pane: String = "%1") = ScrollbackChunk(
        supported = true, paneId = pane, startRow = start, endRow = end,
        hasMore = true, lines = (start until end).map { "line-$it" },
    )

    private fun frame(start: Int, revision: String, offset: Int = 0) = Frame(
        rows = (start until start + 6).map { AnnotatedString("line-$it") },
        cols = 80, background = Color.Black, foreground = Color.White,
        revision = revision, scrollOffset = offset,
    )

    @Test
    fun fullCacheStopsPaginationAndCursorNamesFirstRetainedRow() {
        val cache = TermScrollCache(maxRows = 5)
        cache.mergePrefetched("%1", chunk(10, 13), Color.White)
        assertEquals(2, cache.mergePrefetched("%1", chunk(5, 10), Color.White))
        val state = cache.stateOf("%1")
        assertEquals(listOf("line-8", "line-9", "line-10", "line-11", "line-12"), state.historyRows.map { it.text })
        assertEquals(8, state.earliestRow)
        assertFalse(state.hasMoreRemote)
    }

    @Test
    fun oversizedInitialPageStopsAtCapacityWithAccurateCursor() {
        val cache = TermScrollCache(maxRows = 3)
        assertEquals(3, cache.mergePrefetched("%1", chunk(5, 10), Color.White))
        val state = cache.stateOf("%1")
        assertEquals(7, state.earliestRow)
        assertFalse(state.hasMoreRemote)
    }

    @Test
    fun chunkForAnotherPaneDoesNotContaminateHistory() {
        val cache = TermScrollCache()
        assertEquals(0, cache.mergePrefetched("%1", chunk(5, 10, "%2"), Color.White))
        assertEquals(PaneHistoryState(), cache.stateOf("%1"))
    }

    @Test
    fun historicalFramesDoNotBecomeTheLiveScrollBaseline() {
        val cache = TermScrollCache()
        cache.recordLiveFrame("%1", frame(5, "r1"))
        cache.recordLiveFrame("%1", frame(0, "history", offset = 5))
        cache.recordLiveFrame("%1", frame(7, "r2"))
        assertEquals(listOf("line-5", "line-6"), cache.stateOf("%1").historyRows.map { it.text })
    }

    @Test
    fun initialPageDeduplicatesEvenWhenLiveHistoryIsLonger() {
        val cache = TermScrollCache()
        cache.recordLiveFrame("%1", frame(5, "r1"))
        cache.recordLiveFrame("%1", frame(7, "r2"))
        cache.recordLiveFrame("%1", frame(9, "r3"))
        assertEquals(1, cache.mergePrefetched("%1", chunk(4, 7), Color.White))
        assertEquals((4..8).map { "line-$it" }, cache.stateOf("%1").historyRows.map { it.text })
        assertTrue(cache.stateOf("%1").hasMoreRemote)
    }
}
