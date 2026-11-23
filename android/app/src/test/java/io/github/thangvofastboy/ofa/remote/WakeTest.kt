package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.IOException

class WakeTest {
    private val mac = byteArrayOf(0x3c, 0x52, 0x82.toByte(), 0x0a, 0xb1.toByte(), 0xc2.toByte())
    private val wake = Wake("3c:52:82:0a:b1:c2", "192.168.1.255")

    @Test
    fun aMacIsSixHexPairsWithEitherSeparatorInAnyCase() {
        assertArrayEquals(mac, parseMac("3c:52:82:0a:b1:c2"))
        assertArrayEquals(mac, parseMac("3C-52-82-0A-B1-C2"))
        assertArrayEquals(mac, parseMac("  3c:52:82:0a:b1:c2\n"))
    }

    @Test
    fun anythingElseIsNotAMac() {
        for (bad in listOf(
            "", "3c:52:82:0a:b1", "3c:52:82:0a:b1:c2:d3", "3c:52:82:0a:b1:zz", "3c:52:82:0a:b1:c",
            "3c5282:0ab1c2", "3c:52:82:0a:b1:+2", "00:00:00:00:00:00",
            // A group address: the low bit of the first byte.
            "01:00:5e:00:00:01", "ff:ff:ff:ff:ff:ff",
        )) assertNull(bad, parseMac(bad))
    }

    @Test
    fun theMagicPacketIsSixFFThenTheMacSixteenTimes() {
        val packet = magicPacket(mac)
        assertEquals(102, packet.size)
        assertEquals(MAGIC_SIZE, packet.size)
        assertTrue(packet.take(6).all { it == 0xFF.toByte() })
        for (copy in 1..16) assertArrayEquals("copy $copy", mac, packet.copyOfRange(copy * 6, copy * 6 + 6))
    }

    @Test
    fun aMacOfTheWrongLengthIsRefusedBeforeAPacketIsBuilt() {
        try {
            magicPacket(ByteArray(5))
            fail("a five byte address was accepted")
        } catch (_: IllegalArgumentException) {
        }
    }

    @Test
    fun aBroadcastIsAPrivateIpv4LiteralAndNothingIsLookedUp() {
        assertEquals("192.168.1.255", parseBroadcast("192.168.1.255")?.hostAddress)
        assertEquals("10.255.255.255", parseBroadcast("10.255.255.255")?.hostAddress)
        assertEquals("172.31.255.255", parseBroadcast(" 172.31.255.255 ")?.hostAddress)
        for (bad in listOf(
            "", "wake.example.com", "localhost", "192.168.1", "192.168.1.1.1", "192.168.1.256", "192.168..1",
            "192.168.1.-1", "0x7f.0.0.1", "8.8.8.8", "100.101.102.103", "127.0.0.1", "172.32.0.1", "169.254.1.1",
            "::1", "192.168.1.1/24",
        )) assertNull(bad, parseBroadcast(bad))
    }

    @Test
    fun theTargetNeedsBothPartsToPass() {
        assertNotNull(wake.target())
        assertNull(wake.copy(mac = "nope").target())
        assertNull(wake.copy(broadcast = "8.8.8.8").target())
    }

    @Test
    fun aWakeButtonNeedsDetailsAndAComputerOnTheLan() {
        val lan = Server("pc", "http://192.168.1.20:7878", "t", wake = wake)
        assertTrue(canWake(lan))
        assertFalse(canWake(lan.copy(wake = null)))
        assertFalse(canWake(lan.copy(wake = wake.copy(mac = "00:00:00:00:00:00"))))
        // Tailscale is not the LAN: a broadcast on the phone's own network never crosses it.
        assertFalse(canWake(Server("pc", "http://100.101.102.103:7878", "t", wake = wake)))
        assertFalse(canWake(Server("pc", "http://mac.tail1234.ts.net:7878", "t", wake = wake)))
        assertFalse(canWake(Server("pc", "not an origin", "t", wake = wake)))
    }

    @Test
    fun aWakeFoundLaterIsKeptOnThatComputerOnly() {
        val a = Server("a", "http://192.168.1.20:7878", "ta")
        val b = Server("b", "http://192.168.1.21:7878", "tb")
        val out = listOf(a, b).waking(a.origin, wake)
        assertEquals(wake, out[0].wake)
        assertNull(out[1].wake)
        assertEquals(a.copy(wake = wake), out[0])
    }

    @Test
    fun aComputerIsDownOnlyWhenItIsSilent() = runBlocking {
        assertTrue(reach { wake } is Reach.Up)
        assertEquals(wake, (reach { wake } as Reach.Up).wake)
        // Any answer from the computer, a missing route included, means it is on; a 401 is its own answer.
        assertEquals(Reach.Refused, reach { throw ApiError(401, "unauthorized", "no") })
        assertTrue(reach { throw ApiError(404, "not_found", "no") } is Reach.Up)
        assertTrue(reach { throw IOException("timeout") } is Reach.Down)
        try {
            reach { throw CancellationException("stop") }
            fail("a cancellation was swallowed")
        } catch (_: CancellationException) {
        }
    }

    /** A clock that moves only when the wait pauses. */
    private class Time {
        var now = 0L
        var probes = 0
    }

    @Test
    fun theWaitReturnsAsSoonAsTheComputerAnswers() = runBlocking {
        val time = Time()
        val up = waitUntilUp(
            up = { time.probes++; time.probes == 3 },
            clock = { time.now },
            pause = { time.now += it },
        )
        assertTrue(up)
        assertEquals(3, time.probes)
        assertEquals(2 * WAKE_STEP_MS, time.now)
    }

    @Test
    fun theWaitGivesUpAtAMinuteAndNotLater() = runBlocking {
        val time = Time()
        val up = waitUntilUp(up = { time.probes++; false }, clock = { time.now }, pause = { time.now += it })
        assertFalse(up)
        assertEquals(WAKE_WAIT_MS, time.now)
        assertEquals((WAKE_WAIT_MS / WAKE_STEP_MS + 1).toInt(), time.probes)
    }

    @Test
    fun aSlowProbeCountsAgainstTheMinute() = runBlocking {
        val time = Time()
        // Each ask takes five seconds to fail, as a connect timeout does.
        val up = waitUntilUp(up = { time.probes++; time.now += 5_000; false }, clock = { time.now }, pause = { time.now += it })
        assertFalse(up)
        assertTrue(time.now <= WAKE_WAIT_MS + 5_000)
    }

    @Test
    fun aProbeStillRunningAtAMinuteIsCutNotAwaited() = runBlocking {
        val began = System.nanoTime()
        val up = waitUntilUp(up = { kotlinx.coroutines.delay(10_000); true }, within = 200)
        assertFalse(up)
        assertTrue((System.nanoTime() - began) / 1_000_000 < 5_000)
    }

    @Test
    fun aSendFailsOnlyWhenEveryAddressFails() {
        val sent = mutableListOf<Int>()
        // The subnet send fails, the limited broadcast goes: the packet was sent.
        sendToAny(listOf(1, 2)) { if (it == 1) throw IOException("unreachable") else sent += it }
        assertEquals(listOf(2), sent)
        sendToAny(listOf(1, 2)) { sent += it }
        try {
            sendToAny(listOf(1, 2)) { throw IOException("down $it") }
            fail("no send reached the network")
        } catch (error: IOException) {
            assertEquals("down 2", error.message)
        }
    }
}
