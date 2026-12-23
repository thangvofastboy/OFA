package io.github.thangvofastboy.ofa.remote

import java.net.InetAddress
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AddressPinTest {
    private val a = InetAddress.getByName("192.168.1.10")
    private val b = InetAddress.getByName("192.168.1.11")
    private val tailnet = InetAddress.getByName("100.64.0.5")
    private val ttl = 1_000L

    @Test
    fun aSlowLookupDoesNotHoldUpACallWithACachedAddress() {
        val entered = CountDownLatch(1)
        val release = CountDownLatch(1)
        val pin = AddressPin("pc", ttl) { proxied ->
            if (proxied) {
                entered.countDown()
                release.await(10, TimeUnit.SECONDS)
                listOf(tailnet)
            } else {
                listOf(a)
            }
        }
        assertEquals(a, pin.check(proxied = false, node = 0, now = 0))
        val pool = Executors.newSingleThreadExecutor()
        try {
            val slow = pool.submit<InetAddress> { pin.check(proxied = true, node = 0, now = 1) }
            assertTrue(entered.await(5, TimeUnit.SECONDS))
            // Under the old single lock this call waited for the lookup above.
            val fast = Executors.newSingleThreadExecutor()
            try {
                assertEquals(a, fast.submit<InetAddress> { pin.check(proxied = false, node = 0, now = 2) }.get(2, TimeUnit.SECONDS))
            } finally {
                fast.shutdownNow()
            }
            release.countDown()
            assertEquals(tailnet, slow.get(5, TimeUnit.SECONDS))
        } finally {
            release.countDown()
            pool.shutdownNow()
        }
    }

    @Test
    fun parallelColdCallsShareOneLookup() {
        val release = CountDownLatch(1)
        val lookups = AtomicInteger()
        val pin = AddressPin("pc", ttl) {
            lookups.incrementAndGet()
            release.await(10, TimeUnit.SECONDS)
            listOf(a)
        }
        val results = arrayOfNulls<InetAddress>(4)
        val threads = List(results.size) { i -> Thread { results[i] = pin.check(proxied = false, node = 0, now = 0) } }
        try {
            threads.forEach(Thread::start)
            // One call looks up; the others wait on the lookup lock instead of each starting their own.
            val deadline = System.nanoTime() + 5_000_000_000L
            while (threads.count { it.state == Thread.State.BLOCKED } < threads.size - 1) {
                assertTrue("the other calls never waited for the lookup", System.nanoTime() < deadline)
                Thread.yield()
            }
            release.countDown()
            threads.forEach { it.join(5_000) }
            assertEquals(1, lookups.get())
            assertTrue(results.all { it == a })
        } finally {
            release.countDown()
        }
    }

    @Test
    fun aLookupFromBeforeAFullRotationIsNotKept() {
        val entered = CountDownLatch(1)
        val release = CountDownLatch(1)
        val lookups = AtomicInteger()
        val pin = AddressPin("pc", ttl) {
            when (lookups.incrementAndGet()) {
                2 -> {
                    entered.countDown()
                    release.await(10, TimeUnit.SECONDS)
                    listOf(a, b)
                }
                3 -> listOf(b)
                else -> listOf(a, b)
            }
        }
        assertEquals(a, pin.check(proxied = false, node = 0, now = 0))
        val pool = Executors.newSingleThreadExecutor()
        try {
            // The pin expired and a lookup is out when calls in flight find both addresses dead.
            val late = pool.submit<InetAddress> { pin.check(proxied = false, node = 0, now = ttl) }
            assertTrue(entered.await(5, TimeUnit.SECONDS))
            pin.unreachable(a)
            pin.unreachable(b)
            release.countDown()
            assertEquals(a, late.get(5, TimeUnit.SECONDS))
            // Its older answer was not kept: the next call looks up again.
            assertEquals(b, pin.check(proxied = false, node = 0, now = ttl + 1))
            assertEquals(3, lookups.get())
        } finally {
            release.countDown()
            pool.shutdownNow()
        }
    }

    @Test
    fun anotherRunOfTheNodeLooksUpAgain() {
        val lookups = AtomicInteger()
        val pin = AddressPin("pc", ttl) { lookups.incrementAndGet(); listOf(if (lookups.get() == 1) tailnet else b) }
        assertEquals(tailnet, pin.check(proxied = true, node = 1, now = 0))
        assertEquals(tailnet, pin.check(proxied = true, node = 1, now = 1))
        // The node stopped, logged out or came up again (maybe on another tailnet): the old address is dropped.
        assertEquals(b, pin.check(proxied = true, node = 2, now = 2))
        assertEquals(2, lookups.get())
    }

    @Test
    fun rotatesThenLooksUpAgainAndExpires() {
        var lookups = 0
        val pin = AddressPin("pc", ttl) {
            lookups++
            listOf(a, b)
        }
        assertEquals(a, pin.check(false, 0, now = 0))
        pin.unreachable(b) // not the address in use: no step
        assertEquals(a, pin.check(false, 0, now = 1))
        pin.unreachable(a)
        assertEquals(b, pin.check(false, 0, now = 2))
        pin.unreachable(b)
        assertEquals(a, pin.check(false, 0, now = 3))
        assertEquals(2, lookups)
        assertEquals(a, pin.check(false, 0, now = 3 + ttl))
        assertEquals(3, lookups)
    }

    @Test
    fun anUnpermittedAddressIsRefusedAndNotCached() {
        var answer = listOf(a, InetAddress.getByName("8.8.8.8"))
        val pin = AddressPin("pc", ttl) { answer }
        assertTrue(runCatching { pin.check(false, 0, now = 0) }.exceptionOrNull() is NotPermitted)
        answer = listOf(b)
        assertEquals(b, pin.check(false, 0, now = 1))
    }
}
