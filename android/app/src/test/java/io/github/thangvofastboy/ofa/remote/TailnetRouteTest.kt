package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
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
}
