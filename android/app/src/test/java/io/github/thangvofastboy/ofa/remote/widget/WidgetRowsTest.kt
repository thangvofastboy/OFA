package io.github.thangvofastboy.ofa.remote.widget

import io.github.thangvofastboy.ofa.remote.ComputerSnapshot
import io.github.thangvofastboy.ofa.remote.FleetSnapshot
import io.github.thangvofastboy.ofa.remote.Server
import io.github.thangvofastboy.ofa.remote.refusalKey
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZoneOffset

class WidgetRowsTest {
    private val office = Server("office.ts.net", "http://10.0.0.1:8787", "token-office", alias = "Office")
    private val home = Server("home.ts.net", "http://10.0.0.2:8787", "token-home")
    private val gone = Server("gone.ts.net", "http://10.0.0.3:8787", "token-gone")

    private fun computer(server: Server, at: Long? = 60_000, working: Int = 3, blocked: Int = 1, done: Int = 2) =
        ComputerSnapshot(server.origin, server.alias, working, blocked, done, queue = 0, at = at)

    @Test
    fun rowShowsCountsAndTimeOfTheLastGoodPoll() {
        val rows = widgetRows(FleetSnapshot(listOf(computer(office)), savedAt = 1), listOf(office))
        assertEquals(
            listOf(WidgetRow(office.origin, "Office", RowState.Counts(working = 3, waiting = 1, done = 2, at = 60_000))),
            rows,
        )
    }

    @Test
    fun removedComputerNeverShowsAndPairedOrderIsKept() {
        val snapshot = FleetSnapshot(listOf(computer(gone), computer(home), computer(office)), savedAt = 1)
        assertEquals(listOf(home.origin, office.origin), widgetRows(snapshot, listOf(home, office)).map { it.origin })
        assertTrue(widgetRows(snapshot, emptyList()).isEmpty())
    }

    @Test
    fun labelFollowsThePairedServerNotTheSavedAlias() {
        val snapshot = FleetSnapshot(listOf(computer(office).copy(alias = "Old name"), computer(home)), savedAt = 1)
        val renamed = office.copy(alias = "Desk")
        assertEquals(listOf("Desk", "home"), widgetRows(snapshot, listOf(renamed, home)).map { it.label })
    }

    @Test
    fun pairedComputerWithoutAGoodPollHasNoData() {
        val snapshot = FleetSnapshot(listOf(computer(home, at = null)), savedAt = 1)
        assertEquals(
            listOf(RowState.NoData, RowState.NoData),
            widgetRows(snapshot, listOf(office, home)).map { it.state },
        )
    }

    @Test
    fun refusedTokenShowsPairAgainWhateverItsOldCounts() {
        val snapshot = FleetSnapshot(listOf(computer(office)), refused = listOf(office.refusalKey()), savedAt = 1)
        assertEquals(RowState.Refused, widgetRows(snapshot, listOf(office)).single().state)
    }

    @Test
    fun pairingAgainWithANewTokenIsNoLongerRefused() {
        val snapshot = FleetSnapshot(listOf(computer(office)), refused = listOf(office.refusalKey()), savedAt = 1)
        val again = office.copy(token = "new-token")
        assertTrue(widgetRows(snapshot, listOf(again)).single().state is RowState.Counts)
    }

    @Test
    fun emptySnapshotAndNoPairingsGiveNoRows() {
        assertTrue(widgetRows(FleetSnapshot(), emptyList()).isEmpty())
        assertEquals(listOf(RowState.NoData), widgetRows(FleetSnapshot(), listOf(office)).map { it.state })
    }

    @Test
    fun sameDayFollowsTheZone() {
        val utc = ZoneOffset.UTC
        val noon = 12 * 3_600_000L
        assertTrue(sameDay(noon, noon + 3_600_000L, utc))
        assertFalse(sameDay(noon, noon + 24 * 3_600_000L, utc))
        assertFalse(sameDay(23 * 3_600_000L + 30 * 60_000, 24 * 3_600_000L + 30 * 60_000, utc))
        // 23:30 and 00:30 UTC are 01:30 and 02:30 the same day at UTC+2.
        assertTrue(sameDay(23 * 3_600_000L + 30 * 60_000, 24 * 3_600_000L + 30 * 60_000, ZoneOffset.ofHours(2)))
    }

    @Test
    fun hostWithoutAliasShowsOnlyItsFirstLabel() {
        assertEquals("home", shortHost("home.tail1234.ts.net"))
        assertEquals("office", shortHost("office"))
        assertEquals("100.64.0.1", shortHost("100.64.0.1"))
        assertEquals("fd7a:115c::1", shortHost("fd7a:115c::1"))
        assertEquals(".ts.net", shortHost(".ts.net"))
    }
}
