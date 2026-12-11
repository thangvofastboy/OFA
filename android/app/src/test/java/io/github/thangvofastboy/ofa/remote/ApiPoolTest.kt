package io.github.thangvofastboy.ofa.remote

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class ApiPoolTest {
    @After
    fun tearDown() {
        ApiPool.clear()
    }

    @Test
    fun apiPoolReusesSamePairingAndForgetsOnRemoval() {
        val s1 = Server("pc1", "http://100.64.0.10:7878", "tok1")
        val s1NewToken = Server("pc1", "http://100.64.0.10:7878", "tok2")

        val a1 = ApiPool.get(s1)
        val a1Again = ApiPool.get(s1.copy(alias = "Renamed"))
        assertSame(a1, a1Again)

        val a2 = ApiPool.get(s1NewToken)
        assertNotSame(a1, a2)

        val procList = ProcessList(total = 12, memoryTotal = 16L shl 30, processes = listOf(ProcessInfo(42, "rustc", 75.0, 512L shl 20)))
        ApiPool.update(
            origin = s1.origin,
            health = Health(35.0, 4, 16, 50.0),
            processes = procList,
            rttMs = 12L,
        )
        val cached = ApiPool.cached(s1.origin)
        assertEquals(35.0, cached?.health?.cpu!!, 0.01)
        assertEquals(12, cached.processes?.total)
        assertEquals(12L, cached.rttMs)
        assertEquals(listOf(35f), cached.cpuHistory.samples())
        assertEquals(listOf(25f), cached.ramHistory.samples())

        ApiPool.forget(s1.origin)
        assertNull(ApiPool.cached(s1.origin))
        assertNotSame(a1, ApiPool.get(s1))
    }
}
