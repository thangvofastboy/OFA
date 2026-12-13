package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TermScrollCacheTest {

    private fun styledRows(vararg lines: String): List<AnnotatedString> =
        lines.map { line ->
            buildAnnotatedString {
                withStyle(SpanStyle(color = Color.Green)) { append(line) }
            }
        }

    @Test
    fun detectScrolledOffRowsPreservesStyledLinesAcrossShifts() {
        val prev = styledRows("line-0", "line-1", "line-2", "line-3", "line-4", "line-5", "line-6", "line-7", "line-8")
        val prevTexts = prev.map { it.text }

        // Identical live view -> no rows scrolled off.
        assertTrue(detectScrolledOffRows(prevTexts, prev, prevTexts).isEmpty())

        // Shifted by 3 lines.
        val next3 = listOf("line-3", "line-4", "line-5", "line-6", "line-7", "line-8", "line-9", "line-10", "line-11")
        val off3 = detectScrolledOffRows(prevTexts, prev, next3)
        assertEquals(listOf("line-0", "line-1", "line-2"), off3.map { it.text })
        assertTrue(off3.first().spanStyles.isNotEmpty())

        // Unrelated screen (e.g., full clear) -> nothing captured.
        val cleared = List(9) { "other-$it" }
        assertTrue(detectScrolledOffRows(prevTexts, prev, cleared).isEmpty())
    }

    @Test
    fun termScrollCachePrependsWithoutOverlapAndEnforcesCaps() {
        val cache = TermScrollCache(maxPanes = 2, maxRows = 10)
        val liveRows = styledRows("L5", "L6", "L7", "L8", "L9", "L10")
        cache.recordLiveFrame("%1", Frame(liveRows, cols = 80, background = Color.Black, foreground = Color.White, revision = "r1"))
        val shifted = styledRows("L7", "L8", "L9", "L10", "L11", "L12")
        cache.recordLiveFrame("%1", Frame(shifted, cols = 80, background = Color.Black, foreground = Color.White, revision = "r2"))
        assertEquals(listOf("L5", "L6"), cache.stateOf("%1").historyRows.map { it.text })

        // Prefetch with overlap (ending in L5, L6) only prepends L1..L4 cleanly.
        val chunk1 = ScrollbackChunk(
            supported = true,
            paneId = "%1",
            startRow = 10,
            endRow = 16,
            hasMore = true,
            lines = listOf("L1", "L2", "L3", "L4", "L5", "L6"),
        )
        val added1 = cache.mergePrefetched("%1", chunk1, Color.White)
        assertEquals(4, added1)
        assertEquals(listOf("L1", "L2", "L3", "L4", "L5", "L6"), cache.stateOf("%1").historyRows.map { it.text })
        assertEquals(10, cache.stateOf("%1").earliestRow)
        assertTrue(cache.stateOf("%1").hasMoreRemote)

        // Paginating older rows respects maxRows = 10 cap.
        val chunk2 = ScrollbackChunk(
            supported = true,
            paneId = "%1",
            startRow = 2,
            endRow = 10,
            hasMore = false,
            lines = (1..8).map { "OLD-$it" },
        )
        val added2 = cache.mergePrefetched("%1", chunk2, Color.White)
        assertEquals(4, added2)
        assertEquals(10, cache.stateOf("%1").historyRows.size)
        assertFalse(cache.stateOf("%1").hasMoreRemote)

        // LRU eviction past maxPanes = 2.
        cache.recordLiveFrame("%2", Frame(liveRows, 80, Color.Black, Color.White, "r1"))
        cache.recordLiveFrame("%3", Frame(liveRows, 80, Color.Black, Color.White, "r1"))
        assertTrue(cache.stateOf("%1").historyRows.isEmpty())
    }

    @Test
    fun ansiRowCacheReusesInstancesAndRespectsCap() {
        val cache = AnsiRowCache(maxEntries = 2)
        var builds = 0
        val a1 = cache.getOrPut(1, "hello") { builds++; AnnotatedString("hello") }
        val a2 = cache.getOrPut(1, "hello") { builds++; AnnotatedString("hello2") }
        assertEquals(1, builds)
        assertEquals("hello", a1.text)
        assertEquals(a1, a2)

        cache.getOrPut(1, "b") { AnnotatedString("b") }
        cache.getOrPut(1, "c") { AnnotatedString("c") }
        assertEquals(2, cache.size())
    }

    @Test
    fun shouldPanHorizontallyDisabledInWrapMode() {
        assertFalse(shouldPanHorizontally(wrap = true, fit = false, sizeSp = 24f, fittedSp = 8f))
        assertFalse(shouldPanHorizontally(wrap = true, fit = true, sizeSp = 24f, fittedSp = 8f))
        assertFalse(shouldPanHorizontally(wrap = false, fit = true, sizeSp = 8f, fittedSp = 8f))
        assertTrue(shouldPanHorizontally(wrap = false, fit = true, sizeSp = 12f, fittedSp = 8f))
        assertTrue(shouldPanHorizontally(wrap = false, fit = false, sizeSp = 12f, fittedSp = 12f))
    }
}
