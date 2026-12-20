package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class DispatchMergeTest {
    private fun record(id: Long) = DispatchRecord(id, "http://a", "A", "t$id", "claude", null, emptySet(), id)

    @Test
    fun addsMadeBeforeLoadSitOnTopOfStoredHistoryNewestFirst() {
        val stored = listOf(record(2), record(1))
        val pending = listOf(record(4), record(3))
        assertEquals(listOf(4L, 3L, 2L, 1L), mergeLoadedRecords(stored, pending).map { it.id })
    }

    @Test
    fun noPendingKeepsStoredUnchanged() {
        val stored = listOf(record(2), record(1))
        assertEquals(stored, mergeLoadedRecords(stored, emptyList()))
    }

    @Test
    fun mergeStaysBounded() {
        val stored = (1L..MAX_DISPATCH_RECORDS.toLong()).map(::record).reversed()
        val merged = mergeLoadedRecords(stored, listOf(record(100)))
        assertEquals(MAX_DISPATCH_RECORDS, merged.size)
        assertEquals(100L, merged.first().id)
    }
}
