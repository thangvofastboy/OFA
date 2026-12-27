package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Test
import java.io.IOException
import java.net.ServerSocket
import kotlinx.coroutines.Dispatchers
import java.util.Base64

class TailnetRouteTest {
    @Test
    fun routeIsDirectWhenTheModeIsOffOrTheHostIsNotOnTheTailnet() {
        for (phase in TailnetPhase.entries) {
            assertEquals(TailnetRoute.Direct, tailnetRoute(active = false, phase = phase, tailnetHost = true))
            assertEquals(TailnetRoute.Direct, tailnetRoute(active = true, phase = phase, tailnetHost = false))
        }
    }

    @Test
    fun routeGoesThroughTheNodeOnlyWhenItRuns() {
        assertEquals(TailnetRoute.Proxy, tailnetRoute(active = true, phase = TailnetPhase.Running, tailnetHost = true))
        for (phase in listOf(TailnetPhase.Stopped, TailnetPhase.Starting, TailnetPhase.NeedsLogin)) {
            assertEquals(TailnetRoute.NotReady, tailnetRoute(active = true, phase = phase, tailnetHost = true))
        }
    }

    @Test
    fun aRequestWaitsOnlyWhileTheNodeComesUp() {
        assertTrue(worthWaiting(TailnetStatus(phase = TailnetPhase.Starting)))
        assertFalse(worthWaiting(TailnetStatus(phase = TailnetPhase.NeedsLogin)))
        assertFalse(worthWaiting(TailnetStatus(phase = TailnetPhase.Stopped)))
        assertFalse(worthWaiting(TailnetStatus(phase = TailnetPhase.Running)))
        // A login only the user can do, or a node that did not start, fails at once.
        assertFalse(worthWaiting(TailnetStatus(phase = TailnetPhase.NeedsLogin, loginUrl = "https://login.tailscale.com/a/1")))
        assertFalse(worthWaiting(TailnetStatus(phase = TailnetPhase.Stopped, failure = "dlopen failed")))
    }

    @Test
    fun phasesReadTheNodesStateNames() {
        assertEquals(TailnetPhase.Running, phaseOf("Running"))
        assertEquals(TailnetPhase.NeedsLogin, phaseOf("NeedsLogin"))
        assertEquals(TailnetPhase.NeedsLogin, phaseOf("NeedsMachineAuth"))
        assertEquals(TailnetPhase.Stopped, phaseOf("Stopped"))
        assertEquals(TailnetPhase.Starting, phaseOf("Starting"))
        assertEquals(TailnetPhase.Starting, phaseOf("NoState"))
    }

    @Test
    fun tailnetHostsAreTailscaleAddressesAndNames() {
        assertTrue(onTailnet("100.101.102.103"))
        assertTrue(onTailnet("fd7a:115c:a1e0::1"))
        assertTrue(onTailnet("may-ban.tail1234.ts.net"))
        assertFalse(onTailnet("192.168.1.5"))
        assertFalse(onTailnet("10.0.0.2"))
        assertFalse(onTailnet("desktop.local"))
        assertTrue(ipLiteral("192.168.1.5"))
        assertTrue(ipLiteral("fe80::1"))
        assertFalse(ipLiteral("may-ban"))
    }

    @Test
    fun anUnattachedNodeLeavesEveryHostDirect() {
        // Unit tests, and any code before OfaApp ran, have no context: the system network as before.
        assertEquals(TailnetRoute.Direct, Tailnet.route("100.101.102.103"))
        assertNull(Tailnet.proxyFor("100.101.102.103"))
    }

    @Test
    fun theHostnameIsADnsLabel() {
        assertEquals("ofa-pixel-8-pro", nodeHostname("Pixel 8 Pro"))
        assertEquals("ofa-sm-s918b", nodeHostname("SM-S918B"))
        assertEquals("ofa-phone", nodeHostname("  ***  "))
        val long = nodeHostname("x".repeat(100))
        assertTrue(long.length <= 63 && !long.endsWith("-"))
    }

    @Test
    fun theProxyAddressAndCredentialsParse() {
        assertEquals("127.0.0.1" to 41234, parseProxyAddr("127.0.0.1:41234"))
        assertNull(parseProxyAddr(""))
        assertNull(parseProxyAddr("127.0.0.1"))
        assertNull(parseProxyAddr("127.0.0.1:0"))
        val proxy = TailnetProxy("127.0.0.1", 41234, "ofa", "pw", "realm")
        val decoded = String(Base64.getDecoder().decode(proxy.authorization.removePrefix("Basic ")))
        assertEquals("ofa:pw", decoded)
    }

    @Test
    fun aNodeNotReadyBeforeSendingCountsAsNotSent() {
        val failure = runCatching { beforeSend { throw TailnetNotReady("Built-in Tailscale is not ready yet.") } }.exceptionOrNull()
        assertTrue(failure is NotSent)
        assertTrue(failure!!.cause is TailnetNotReady)
        // The Outbox keeps the prompt for later, and nothing was typed.
        assertTrue(mayQueue(failure))
        assertFalse(mayHaveTyped(failure))
    }

    @Test
    fun onlyTheProxysOwn502CountsAsNotSent() {
        assertTrue(tailnetNotSent(viaProxy = true, status = 502, header = "1"))
        assertFalse(tailnetNotSent(viaProxy = false, status = 502, header = "1"))
        assertFalse(tailnetNotSent(viaProxy = true, status = 200, header = "1"))
        assertFalse(tailnetNotSent(viaProxy = true, status = 502, header = null))
    }

    private val sec = 1_000_000_000L

    private val running = TailnetStatus(TailnetPhase.Running)

    @Test
    fun idleStopOnlyInSaverWhileHiddenAndQuiet() {
        val last = 100 * sec
        val due = last + IDLE_STOP_NS
        assertTrue(idleStopDue(RunMode.Saver, visible = false, status = running, loginSinceNs = 0, inFlight = 0, lastUseNs = last, keepAliveUntilNs = 0, nowNs = due))
        assertFalse("not before the idle delay", idleStopDue(RunMode.Saver, false, running, 0, 0, last, 0, due - 1))
        assertFalse("the app open keeps it", idleStopDue(RunMode.Saver, true, running, 0, 0, last, 0, due))
        for (mode in listOf(RunMode.Balanced, RunMode.Performance)) {
            assertFalse("$mode keeps the node", idleStopDue(mode, false, running, 0, 0, last, 0, due + 1_000 * sec))
        }
    }

    @Test
    fun idleStopNeverFiresWhileARequestIsInFlight() {
        assertFalse(idleStopDue(RunMode.Saver, false, running, loginSinceNs = 0, inFlight = 1, lastUseNs = 0, keepAliveUntilNs = 0, nowNs = 1_000 * sec))
    }

    @Test
    fun anOpenLoginHoldsTheIdleStopForTenMinutes() {
        val opened = 100 * sec
        val held = opened + LOGIN_HOLD_NS - 1
        val over = opened + LOGIN_HOLD_NS
        // The login page opens in the phone's browser, so OFA counts as hidden meanwhile.
        for (status in listOf(
            TailnetStatus(TailnetPhase.NeedsLogin),
            TailnetStatus(TailnetPhase.NeedsLogin, loginUrl = "https://login"),
            TailnetStatus(TailnetPhase.Starting, loginUrl = "https://login"),
        )) {
            assertFalse(idleStopDue(RunMode.Saver, false, status, opened, 0, 0, 0, held))
            assertTrue("a login nobody completes lets the node stop", idleStopDue(RunMode.Saver, false, status, opened, 0, 0, 0, over))
        }
        assertTrue("no login open, no hold", idleStopDue(RunMode.Saver, false, running, opened, 0, 0, 0, held))
        assertEquals(over, idleCheckAt(0, 0, loginHeldUntilNs = over))
    }

    @Test
    fun aRememberedNameIsNeverRefused() {
        assertEquals(TailnetRoute.Direct, knownPeerRoute(TailnetRoute.NotReady))
        assertEquals(TailnetRoute.Proxy, knownPeerRoute(TailnetRoute.Proxy))
        assertEquals(TailnetRoute.Direct, knownPeerRoute(TailnetRoute.Direct))
    }

    @Test
    fun keepAliveHoldsTheNodeUntilItEnds() {
        val last = 100 * sec
        val until = last + 600 * sec
        assertFalse(idleStopDue(RunMode.Saver, false, running, 0, 0, last, until, until))
        assertTrue(idleStopDue(RunMode.Saver, false, running, 0, 0, last, until, until + 1))
    }

    @Test
    fun peerNamesAreRememberedNewestFirstAndBounded() {
        assertEquals(listOf("mypc"), rememberPeer(emptyList(), "mypc", peer = true))
        assertEquals(listOf("b", "a"), rememberPeer(listOf("a", "b"), "b", peer = true))
        assertEquals("a name the node no longer knows is forgotten", listOf("a"), rememberPeer(listOf("a", "b"), "b", peer = false))
        assertEquals(emptyList<String>(), rememberPeer(emptyList(), "lan-box", peer = false))
        val full = (1..MAX_PEER_NAMES).map { "n$it" }
        val next = rememberPeer(full, "new", peer = true)
        assertEquals(MAX_PEER_NAMES, next.size)
        assertEquals("new", next.first())
        assertFalse("the oldest falls off", "n$MAX_PEER_NAMES" in next)
    }

    @Test
    fun aHoldCountsUntilItsFirstRelease() {
        val before = Tailnet.inFlight
        val release = Tailnet.hold()
        assertEquals(before + 1, Tailnet.inFlight)
        release()
        release()
        assertEquals(before, Tailnet.inFlight)
    }

    @Test
    fun anUnattachedNodeNeedsNothingForAShortName() {
        assertFalse(Tailnet.needsNode("mypc"))
        assertTrue(Tailnet.needsNode("100.101.102.103"))
    }

    @Test
    fun theNextCheckWaitsForTheLaterOfIdleAndKeepAlive() {
        val last = 100 * sec
        assertEquals(last + IDLE_STOP_NS, idleCheckAt(last, keepAliveUntilNs = 0))
        assertEquals(last + 600 * sec + 1, idleCheckAt(last, keepAliveUntilNs = last + 600 * sec))
    }

    @Test
    fun aFailedRequestLowersTheInFlightCount() {
        var now = 5 * sec
        val use = NodeUse { now }
        try {
            use.use<Unit> {
                assertEquals(1, use.inFlight)
                now = 9 * sec
                throw IOException("refused")
            }
        } catch (_: IOException) {
        }
        assertEquals(0, use.inFlight)
        assertEquals("the end of a request counts as its last use", 9 * sec, use.lastUseNs)
        assertEquals("a result passes through", 7, use.use { 7 })
        assertEquals(0, use.inFlight)
    }

    @Test
    fun theTailnetWrapperLowersItsCountAfterAFailure() {
        val before = Tailnet.inFlight
        runCatching { Tailnet.use<Unit> { throw IOException("refused") } }
        assertEquals(before, Tailnet.inFlight)
    }

    @Test
    fun keepAliveOnlyMovesLater() {
        var now = 10 * sec
        val use = NodeUse { now }
        use.keepAlive(600_000)
        assertEquals(610 * sec, use.keepAliveUntilNs)
        now = 20 * sec
        use.keepAlive(1_000)
        assertEquals(610 * sec, use.keepAliveUntilNs)
    }

    @Test
    fun aLanRequestWakesTheNodeExceptInSaverWhileHidden() {
        assertFalse(lanWakes(RunMode.Saver, visible = false))
        assertTrue(lanWakes(RunMode.Saver, visible = true))
        for (mode in listOf(RunMode.Balanced, RunMode.Performance)) for (visible in listOf(false, true)) {
            assertTrue(lanWakes(mode, visible))
        }
    }

    @Test
    fun awaitRunningReturnsOnceTheNodeRuns() = runBlocking {
        val states = MutableStateFlow(TailnetStatus(TailnetPhase.Starting))
        val waiting = async { awaitPhase(states, 15_000) }
        yield()
        states.value = TailnetStatus(TailnetPhase.Running)
        assertTrue(waiting.await())
    }

    @Test
    fun awaitRunningGivesUpOnALoginAFailureOrTheTimeout() = runBlocking {
        assertFalse(awaitPhase(MutableStateFlow(TailnetStatus(TailnetPhase.NeedsLogin)), 15_000))
        assertFalse(awaitPhase(MutableStateFlow(TailnetStatus(TailnetPhase.Stopped, failure = "no lib")), 15_000))
        assertFalse(awaitPhase(MutableStateFlow(TailnetStatus(TailnetPhase.Starting)), 50))
        assertTrue(awaitPhase(MutableStateFlow(TailnetStatus(TailnetPhase.Running)), 50))
    }

    @Test
    fun anUnattachedNodeIsNeverAwaited() = runBlocking {
        assertFalse(Tailnet.awaitRunning(15_000))
    }

    @Test
    fun anApiRequestCountsWhileItRunsAndNotAfterItFails() = runBlocking {
        val before = Tailnet.inFlight
        // Accepts into the backlog and never answers: the request stays in flight until its read times out.
        ServerSocket(0).use { silent ->
            val api = Api("http://127.0.0.1:${silent.localPort}", "token")
            val call = async(Dispatchers.IO) { runCatching { api.agents() } }
            val deadline = System.nanoTime() + 5 * sec
            while (Tailnet.inFlight == before && System.nanoTime() < deadline) Thread.sleep(5)
            assertEquals("one request, counted once", before + 1, Tailnet.inFlight)
            call.cancel()
            silent.close()
            call.join()
        }
        val closed = ServerSocket(0).use { it.localPort }
        assertTrue(runCatching { Api("http://127.0.0.1:$closed", "token").agents() }.isFailure)
        assertEquals(before, Tailnet.inFlight)
    }

    @Test
    fun balancedStopsOnlyWithTheScreenOffAndNothingCheckingThen() {
        assertTrue(idleStops(RunMode.Balanced, visible = false, screenOn = false, screenOffPolls = false))
        assertFalse(idleStops(RunMode.Balanced, visible = false, screenOn = true, screenOffPolls = false))
        assertFalse(idleStops(RunMode.Balanced, visible = false, screenOn = false, screenOffPolls = true))
        assertFalse(idleStops(RunMode.Balanced, visible = true, screenOn = false, screenOffPolls = false))
        for (screenOn in listOf(true, false)) {
            for (polls in listOf(true, false)) {
                assertFalse(idleStops(RunMode.Performance, false, screenOn, polls))
                assertTrue(idleStops(RunMode.Saver, false, screenOn, polls))
                assertFalse(idleStops(RunMode.Saver, true, screenOn, polls))
            }
        }
        assertFalse("a LAN request does not restart it", lanWakes(RunMode.Balanced, false, screenOn = false, screenOffPolls = false))
        assertTrue(lanWakes(RunMode.Balanced, false, screenOn = false, screenOffPolls = true))
    }

    @Test
    fun balancedCountsTheIdleDelayFromTheScreenGoingOff() {
        val running = TailnetStatus(TailnetPhase.Running)
        val off = 500_000_000_000L
        fun due(mode: RunMode, now: Long) = idleStopDue(
            mode, false, running, 0, 0, lastUseNs = 1, keepAliveUntilNs = 0, nowNs = now,
            screenOn = false, screenOffPolls = false, screenOffSinceNs = off,
        )
        assertFalse(due(RunMode.Balanced, off + IDLE_STOP_NS - 1))
        assertTrue(due(RunMode.Balanced, off + IDLE_STOP_NS))
        assertFalse("Performance keeps the node", due(RunMode.Performance, off + 1_000 * IDLE_STOP_NS))
        assertTrue("Saver counts from the last request", due(RunMode.Saver, off))
        assertEquals(off, idleSince(RunMode.Balanced, lastUseNs = 1, screenOffSinceNs = off))
        assertEquals(1L, idleSince(RunMode.Saver, lastUseNs = 1, screenOffSinceNs = off))
    }

    @Test
    fun aRememberedPeerWaitsOnlyWhereTheNodeIsLeftCold() {
        assertFalse(waitsAsKnownPeer(RunMode.Balanced, tailnetHost = false, lanWakes = true, idleStopped = false) { true })
        assertTrue(waitsAsKnownPeer(RunMode.Balanced, tailnetHost = false, lanWakes = false, idleStopped = false) { true })
        assertTrue("after a Balanced stop", waitsAsKnownPeer(RunMode.Balanced, tailnetHost = false, lanWakes = true, idleStopped = true) { true })
        assertFalse(waitsAsKnownPeer(RunMode.Balanced, tailnetHost = false, lanWakes = false, idleStopped = true) { false })
        assertFalse(waitsAsKnownPeer(RunMode.Balanced, tailnetHost = true, lanWakes = false, idleStopped = true) { true })
        assertFalse("a Balanced stop does not count in Saver", waitsAsKnownPeer(RunMode.Saver, tailnetHost = false, lanWakes = true, idleStopped = true) { true })
        assertFalse("a Balanced stop does not count in Performance", waitsAsKnownPeer(RunMode.Performance, tailnetHost = false, lanWakes = true, idleStopped = true) { true })
    }
}
