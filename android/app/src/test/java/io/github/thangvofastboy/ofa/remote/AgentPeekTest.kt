package io.github.thangvofastboy.ofa.remote

import java.io.IOException
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentPeekTest {
    private fun agent(pane: String, status: String = "working", seq: Long? = 1, host: String? = null) =
        Agent(pane, "w1", pane, null, status, focused = false, stateSeq = seq, hostId = host)

    private val busy = PEEK_BUSY_MS

    @Test
    fun repliesParseByPositionWithStringRevPastLong() {
        val asked = listOf(
            PeekAsk(null, "w1:p1", null),
            PeekAsk("h2", "w1:p1", "7"),
            PeekAsk(null, "w1:p2", null),
            PeekAsk(null, "w1:p3", null),
            PeekAsk(null, "w1:p4", null),
        )
        val reply = JSONObject(
            """{"panes":[
              {"pane_id":"w1:p1","rev":"18446744073709551615","rows":["a","b"]},
              {"pane_id":"w1:p1","host_id":"h2","rev":"7","unchanged":true},
              {"pane_id":"w1:p2","deferred":true},
              {"pane_id":"w1:p3","unavailable":"remote_host"},
              {"pane_id":"w1:p4","unavailable":"some_future_reason"}
            ]}""",
        )
        assertEquals(
            listOf(
                PeekPane.Rows("18446744073709551615", listOf("a", "b")),
                PeekPane.Unchanged("7"),
                PeekPane.Deferred,
                PeekPane.Unavailable(PEEK_REMOTE_HOST),
                PeekPane.Unavailable("some_future_reason"),
            ),
            reply.toPeekPanes(asked),
        )
    }

    @Test
    fun unreadablePanesAreNoPreviewOrAskedAgain() {
        val asked = listOf(PeekAsk(null, "w1:p1", null), PeekAsk(null, "w1:p2", null), PeekAsk(null, "w1:p3", null))
        val reply = JSONObject("""{"panes":[{"pane_id":"w1:p1","rev":5,"rows":["x"]},{"pane_id":"w9:p9","rev":"1","rows":[]}]}""")
        assertEquals(
            listOf(PeekPane.Unavailable(PEEK_FAILED), PeekPane.Deferred, PeekPane.Deferred),
            reply.toPeekPanes(asked),
        )
        assertEquals(PeekPane.Unavailable(PEEK_FAILED), JSONObject("""{"pane_id":"w1:p1","rev":"1"}""").toPeekPane())
    }

    @Test
    fun bodySendsHostAndKnownOnlyWhenSet() {
        val body = peekBody(listOf(PeekAsk(null, "w1:p1", null), PeekAsk("h", "w1:p2", "18446744073709551615")))
        val panes = body.getJSONArray("panes")
        assertFalse(panes.getJSONObject(0).has("host_id"))
        assertFalse(panes.getJSONObject(0).has("known"))
        assertEquals("h", panes.getJSONObject(1).getString("host_id"))
        // A string, never a number: the computer refuses a number.
        assertEquals("18446744073709551615", panes.getJSONObject(1).get("known"))
    }

    @Test
    fun failuresStopOnlyForOldOrRefused() {
        assertEquals(PeekResult.Old, peekFailure(ApiError(404, "not_found", "x")))
        assertEquals(PeekResult.Old, peekFailure(ApiError(400, "bad_request", "x")))
        assertEquals(PeekResult.Denied("terminal_secret", "Enter"), peekFailure(ApiError(403, "terminal_secret", "Enter")))
        assertEquals(PeekResult.Denied(null, "pair"), peekFailure(ApiError(401, null, "pair")))
        assertEquals(PeekResult.Gated("The terminal is off"), peekFailure(ApiError(403, "terminal_disabled", "The terminal is off")))
        assertEquals(PeekResult.Gated("needs secret"), peekFailure(ApiError(403, "terminal_network", "needs secret")))
        assertEquals(PeekResult.Later, peekFailure(ApiError(504, "unavailable", "x")))
        assertEquals(PeekResult.Later, peekFailure(IOException("down")))
        assertTrue(peekRefused(ApiError(403, "terminal_secret", "x")))
        assertTrue(peekRefused(ApiError(401, null, "x")))
        assertFalse(peekRefused(ApiError(403, "terminal_disabled", "x")))
        assertFalse(peekRefused(ApiError(404, null, "x")))
    }

    @Test
    fun duePolicyBusyIdleAndSettle() {
        val working = agent("p", "working", seq = 1)
        assertTrue(peekDue(working, null, 0, busy))
        val read = applyPeek(null, working, PeekPane.Rows("1", listOf("x")), 100, busy)
        assertFalse(peekDue(working, read, 100 + busy - 1, busy))
        assertTrue(peekDue(working, read, 100 + busy, busy))

        // Going idle is a change: read now, then once more after the settle time, then not again.
        val idle = agent("p", "idle", seq = 2)
        assertTrue(peekDue(idle, read, 200, busy))
        val changed = applyPeek(read, idle, PeekPane.Rows("2", listOf("y")), 200, busy)
        assertFalse(peekDue(idle, changed, 200 + PEEK_SETTLE_MS - 1, busy))
        assertTrue(peekDue(idle, changed, 200 + PEEK_SETTLE_MS, busy))
        val settled = applyPeek(changed, idle, PeekPane.Unchanged("2"), 200 + PEEK_SETTLE_MS, busy)
        assertNull(settled.retryAt)
        assertFalse(peekDue(idle, settled, 1_000_000, busy))
        assertEquals(listOf("y"), settled.rows)

        // First sight of an idle agent: one read, no settle read.
        val fresh = applyPeek(null, idle, PeekPane.Rows("3", listOf("z")), 0, busy)
        assertNull(fresh.retryAt)
        assertFalse(peekDue(idle, fresh, 1_000_000, busy))
    }

    @Test
    fun deferredAndFailedStayDuePermanentReasonsWaitForAChange() {
        val working = agent("p")
        val shown = applyPeek(null, working, PeekPane.Rows("1", listOf("x")), 0, busy)
        val deferred = applyPeek(shown, working, PeekPane.Deferred, 10, busy)
        assertEquals(listOf("x"), deferred.rows)
        assertFalse(peekDue(working, deferred, 10 + peekDeferMs(busy) - 1, busy))
        assertTrue(peekDue(working, deferred, 10 + peekDeferMs(busy), busy))

        val failed = applyPeek(shown, working, PeekPane.Unavailable(PEEK_FAILED), 10, busy)
        assertEquals(listOf("x"), failed.rows)
        assertFalse(peekDue(working, failed, 10 + busy - 1, busy))
        assertTrue(peekDue(working, failed, 10 + busy, busy))

        PEEK_LASTING.forEach { reason ->
            val lasting = applyPeek(shown, working, PeekPane.Unavailable(reason), 10, busy)
            assertTrue(lasting.rows.isEmpty())
            assertFalse(reason, peekDue(working, lasting, 1_000_000, busy))
            assertTrue(peekDue(agent("p", "blocked", seq = 2), lasting, 11, busy))
        }
        // `gone` and values this app does not know are retried like `failed`.
        listOf("gone", "some_future_reason").forEach { reason ->
            val retried = applyPeek(shown, working, PeekPane.Unavailable(reason), 10, busy)
            assertFalse(reason, peekDue(working, retried, 10 + busy - 1, busy))
            assertTrue(reason, peekDue(working, retried, 10 + busy, busy))
        }
    }

    @Test
    fun asksOnlyDueVisibleLocalTilesAtMostTwelveWithKnown() {
        val hosts = listOf(HostInfo("local", "pc", remote = false, selected = true), HostInfo("ssh", "box", remote = true, selected = false))
        val many = (1..15).map { agent("w1:p$it", host = "local") }
        val remote = agent("w1:p99", host = "ssh")
        val shown = applyPeek(null, many[0], PeekPane.Rows("42", listOf("x")), 0, busy)
        val unchangedNoRows = applyPeek(null, many[1], PeekPane.Unchanged("43"), 0, busy)
        val tiles = mapOf(many[0].peekKey to shown, many[1].peekKey to unchangedNoRows)

        val asks = peekAsks(listOf(remote) + many + many[0], tiles, hosts, busy, busy)
        assertEquals(PEEK_MAX_PANES, asks.size)
        assertTrue(asks.none { it.paneId == "w1:p99" })
        assertEquals(asks.size, asks.map { peekKey(it.hostId, it.paneId) }.toSet().size)
        assertEquals("42", asks.first { it.paneId == "w1:p1" }.known)
        assertNull(asks.first { it.paneId == "w1:p2" }.known)
        assertEquals("local", asks.first().hostId)

        // The ones asked are not due again yet, so the leftovers come first next time.
        val after = tiles + asks.associate { ask ->
            val a = many.first { it.paneId == ask.paneId }
            a.peekKey to applyPeek(tiles[a.peekKey], a, PeekPane.Rows("1", listOf("r")), busy, busy)
        }
        val next = peekAsks(many, after, hosts, busy + 1, busy)
        assertEquals(many.drop(PEEK_MAX_PANES).map { it.paneId }, next.map { it.paneId })
    }

    @Test
    fun busyTilesNearlyDueRideAlongOnlyWhenSomethingIsDue() {
        val a = agent("w1:p1")
        val b = agent("w1:p2")
        val idle = agent("w1:p3", "idle")
        val tiles = mapOf(
            a.peekKey to applyPeek(null, a, PeekPane.Rows("1", listOf("x")), 0, busy),
            b.peekKey to applyPeek(null, b, PeekPane.Rows("1", listOf("x")), busy / 2 - 100, busy),
            idle.peekKey to applyPeek(null, idle, PeekPane.Rows("1", listOf("x")), 0, busy),
        )
        // Nothing due: nothing asked, not even nearly-due ones.
        assertTrue(peekAsks(listOf(a, b, idle), tiles, emptyList(), busy - 1, busy).isEmpty())
        // a is due; b is due within half an interval and rides along; idle never does.
        assertEquals(listOf("w1:p1", "w1:p2"), peekAsks(listOf(a, b, idle), tiles, emptyList(), busy, busy).map { it.paneId })
    }

    @Test
    fun requestsKeepAMinimumGapAndChecksStayShort() {
        assertEquals(0, peekGapLeft(null, 5))
        assertEquals(PEEK_MIN_GAP_MS - 200, peekGapLeft(1_000, 1_200))
        assertEquals(0, peekGapLeft(1_000, 1_000 + PEEK_MIN_GAP_MS))
        // The rest of a gap, however short.
        assertEquals(200, peekWaitMs(200, 0, 0))
        assertEquals(PEEK_MIN_GAP_MS, peekWaitMs(PEEK_MIN_GAP_MS, null, 0))
        // Otherwise until the next due time, floored and capped.
        assertEquals(PEEK_CHECK_MS, peekWaitMs(0, 100, 0))
        assertEquals(3_000, peekWaitMs(0, 3_000, 0))
        assertEquals(PEEK_IDLE_WAIT_MS, peekWaitMs(0, null, 0))
        assertEquals(PEEK_IDLE_WAIT_MS, peekWaitMs(0, 10 * PEEK_IDLE_WAIT_MS, 0))
        assertTrue(PEEK_CHECK_MS < PEEK_SETTLE_MS)
    }

    @Test
    fun peekStopsNeverResendARefusedSecretButRetryOtherRefusals() = runBlocking {
        val server = "https://peek-stops-${System.nanoTime()}"
        var calls = 0
        val refused = runCatching { PeekStops.guarded(server, "t", "bad") { calls++; throw ApiError(403, "terminal_secret", "Enter") } }
        assertTrue(refused.exceptionOrNull() is ApiError)
        assertNull(PeekStops.guarded(server, "t", "bad") { calls++; listOf<PeekPane>() })
        assertEquals(1, calls)
        // A new secret is tried again.
        assertEquals(emptyList<PeekPane>(), PeekStops.guarded(server, "t", "good") { calls++; listOf<PeekPane>() })
        // The terminal being off is no refusal of the secret: the next poll still asks.
        runCatching { PeekStops.guarded(server, "t", "off") { throw ApiError(403, "terminal_disabled", "off") } }
        assertEquals(emptyList<PeekPane>(), PeekStops.guarded(server, "t", "off") { listOf<PeekPane>() })
        // The reason is kept per secret.
        val denied = PeekResult.Denied("terminal_secret", "Enter")
        PeekStops.deny(server, "t", "bad", denied)
        assertEquals(denied, PeekStops.denial(server, "t", "bad"))
        assertNull(PeekStops.denial(server, "t", "good"))
    }

    @Test
    fun oldComputersStayStopped() {
        val server = "https://peek-old-${System.nanoTime()}"
        assertFalse(PeekStops.old(server))
        PeekStops.markOld(server)
        assertTrue(PeekStops.old(server))
        assertFalse(PeekStops.old("$server/other"))
    }

    @Test
    fun repeatedDeferredNeverComesDueSoonerThanTheGap() {
        val working = agent("p")
        var tile: TilePeek? = null
        var now = 0L
        repeat(20) {
            tile = applyPeek(tile, working, PeekPane.Deferred, now, busy)
            assertFalse(peekDue(working, tile, now + 2 * PEEK_MIN_GAP_MS - 1, busy))
            now = tile!!.retryAt!!
            assertTrue(peekDue(working, tile, now, busy))
        }
        assertTrue(peekDeferMs(PEEK_BUSY_MS) >= 2 * PEEK_MIN_GAP_MS)
        assertTrue(peekDeferMs(1) >= 2 * PEEK_MIN_GAP_MS)
    }

    @Test
    fun nextDueIsTheEarliestOwnDueTimeOfTilesInView() {
        val hosts = listOf(HostInfo("ssh", "box", remote = true, selected = false))
        val busyA = agent("a")
        val idle = agent("b", "idle")
        val remote = agent("c", host = "ssh")
        val tiles = mapOf(
            busyA.peekKey to applyPeek(null, busyA, PeekPane.Rows("1", listOf("x")), 100, busy),
            idle.peekKey to applyPeek(null, idle, PeekPane.Rows("1", listOf("x")), 0, busy),
        )
        assertEquals(100 + busy, peekNextDue(listOf(busyA, idle, remote), tiles, hosts, 200, busy))
        assertNull(peekNextDue(listOf(idle, remote), tiles, hosts, 200, busy))
        assertEquals(200L, peekNextDue(listOf(agent("new"), busyA), tiles, hosts, 200, busy))
        assertEquals(200L, peekNextDue(listOf(agent("b", "working", seq = 9)), tiles, hosts, 200, busy))
    }

    @Test
    fun orderStaysWhileShownNewAppendedGoneDropped() {
        val first = stableOrder(emptyList(), listOf(agent("a"), agent("b"), agent("c")))
        assertEquals(listOf("a", "b", "c"), first.map { it.paneId })
        val keys = first.map { it.peekKey }
        val next = stableOrder(keys, listOf(agent("d"), agent("c", "blocked"), agent("a")))
        assertEquals(listOf("a", "c", "d"), next.map { it.paneId })
        assertEquals("blocked", next[1].status)
        // The same pane id on two hosts is two tiles.
        val twoHosts = stableOrder(emptyList(), listOf(agent("a", host = "h1"), agent("a", host = "h2"), agent("a", host = "h1")))
        assertEquals(2, twoHosts.map { it.peekKey }.toSet().size)
        assertEquals(twoHosts.size, twoHosts.map { it.peekKey }.toSet().size)
    }

    @Test
    fun intervalNeverUnderFourSecondsAndLongerOnBattery() {
        ChatPollMode.entries.forEach { assertTrue(peekInterval(it) >= PEEK_BUSY_MS) }
        assertTrue(peekInterval(ChatPollMode.Battery) > peekInterval(ChatPollMode.Normal))
    }

    @Test
    fun backReturnsToGridOnlyAfterAGridTapAndNotOverZenOrSideBySide() {
        assertTrue(gridOpened(fromGrid = true, wide = false))
        assertFalse(gridOpened(fromGrid = true, wide = true))
        assertFalse(gridOpened(fromGrid = false, wide = false))

        assertTrue(gridKeepsReturn(true, TERMINAL_TAB))
        assertFalse(gridKeepsReturn(true, AGENTS_TAB))
        assertFalse(gridKeepsReturn(false, TERMINAL_TAB))

        assertTrue(gridBackEnabled(opened = true, zen = false, wide = false, tab = TERMINAL_TAB))
        assertFalse(gridBackEnabled(opened = true, zen = true, wide = false, tab = TERMINAL_TAB))
        assertFalse(gridBackEnabled(opened = true, zen = false, wide = true, tab = TERMINAL_TAB))
        assertFalse(gridBackEnabled(opened = true, zen = false, wide = false, tab = CHAT_TAB))
        assertFalse(gridBackEnabled(opened = false, zen = false, wide = false, tab = TERMINAL_TAB))
    }

    @Test
    fun viewPreferenceDefaultsToListAndStoresOnlyGrid() {
        assertEquals(AgentView.List, agentViewOf(null))
        assertEquals(AgentView.List, agentViewOf("Mosaic"))
        assertEquals(AgentView.Grid, agentViewOf("Grid"))
        assertNull(AgentView.List.stored())
        assertEquals(AgentView.Grid, agentViewOf(AgentView.Grid.stored()))
    }

    @Test
    fun drawerOffersTheGridInWorkOnlyWithTheAgentsTab() {
        fun groups(agentsGrid: Boolean) = drawerGroups(DrawerAvailability(emptySet(), false, false, false, false, agentsGrid))
        assertTrue(DrawerEntry.AgentsGrid in groups(true).first { it.kind == DrawerGroupKind.Work }.entries)
        assertTrue(groups(false).none { DrawerEntry.AgentsGrid in it.entries })
    }
}
