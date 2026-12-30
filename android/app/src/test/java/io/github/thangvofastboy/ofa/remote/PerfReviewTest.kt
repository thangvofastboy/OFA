package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PerfReviewTest {
    @Test
    fun pollBacksOffNeverBelowItsUsualCadence() {
        assertEquals(700L, backoffDelayMs(700, 0))
        assertEquals(700L, backoffDelayMs(700, 1))
        assertEquals(1_200L, backoffDelayMs(700, 2))
        assertEquals(8_000L, backoffDelayMs(700, 9))
        assertEquals(4_000L, backoffDelayMs(4_000, 3))
    }

    @Test
    fun legacyListsKeepTheirOwnCadence() {
        assertTrue(legacyListsDue(null, 0, 4_000))
        assertFalse(legacyListsDue(1_000, 4_999, 4_000))
        assertTrue(legacyListsDue(1_000, 5_000, 4_000))
    }

    @Test
    fun agentTasksPollSlowlyWhenIdleAndBackOffOnErrors() {
        assertEquals(30_000L, agentTasksDelayMs(emptyList(), 0))
        assertEquals(30_000L, agentTasksDelayMs(listOf(AgentTaskState.DONE, AgentTaskState.AWAITING_APPROVAL), 0))
        assertEquals(5_000L, agentTasksDelayMs(listOf(AgentTaskState.DONE, AgentTaskState.RUNNING), 0))
        assertEquals(5_000L, agentTasksDelayMs(emptyList(), 1))
        assertEquals(10_000L, agentTasksDelayMs(emptyList(), 2))
        assertEquals(30_000L, agentTasksDelayMs(listOf(AgentTaskState.RUNNING), 50))
    }

    private fun frame(revision: Int, vararg lines: String) =
        Frame(lines.map(::AnnotatedString), 80, Color.Black, Color.White, "$revision")

    private fun keys(state: PaneHistoryState) =
        state.historyRows.indices.associate { state.historyRows[it].text to termRowKey(state.rowBase, it) }

    @Test
    fun aHistoryRowKeepsItsKeyThroughAppendAndTrim() {
        val cache = TermScrollCache(maxRows = 2)
        cache.recordLiveFrame("p", frame(1, "a", "b", "c", "d", "e"))
        cache.recordLiveFrame("p", frame(2, "b", "c", "d", "e", "f"))
        val before = cache.recordLiveFrame("p", frame(3, "c", "d", "e", "f", "g"))
        val after = cache.recordLiveFrame("p", frame(4, "d", "e", "f", "g", "h"))
        assertEquals(listOf("b", "c"), after.historyRows.map { it.text })
        assertEquals(keys(before)["b"], keys(after)["b"])
    }

    @Test
    fun lazyListFollowsOnlyASmallTrimOfAFullHistory() {
        val full = List(MAX_CACHED_HISTORY_ROWS) { AnnotatedString("x") }
        val before = PaneHistoryState(historyRows = full, rowBase = 500)
        assertTrue(lazyKeysFollow(before, before.copy(rowBase = 503)))
        assertFalse(lazyKeysFollow(before, before.copy(rowBase = 800)))
        assertFalse(lazyKeysFollow(before, before.copy(rowBase = 250)))
        assertFalse(lazyKeysFollow(before.copy(historyRows = full.drop(1)), before.copy(rowBase = 503)))
    }

    @Test
    fun diffWidthCountsWideCharactersAndTabs() {
        assertEquals(0, diffCells(emptyList()))
        assertEquals(5, diffCells(listOf(DiffRow('+', "abc"), DiffRow(' ', ""))))
        assertEquals(12, diffCells(listOf(DiffRow('+', "\t漢"))))
    }
}
