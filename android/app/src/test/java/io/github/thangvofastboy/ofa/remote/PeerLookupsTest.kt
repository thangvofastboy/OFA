package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.net.InetAddress

class PeerLookupsTest {
    private val peer = InetAddress.getByName("100.64.0.5")

    @Test
    fun keepsHitsAndMissesForTheirTtl() {
        val peers = PeerLookups(hitTtlNs = 100, missTtlNs = 10)
        var asked = 0
        val hit = { asked++; peer }
        val miss = { asked++; null }
        assertEquals(peer, peers.get("pc", now = 0, lookup = hit))
        assertEquals(peer, peers.get("pc", now = 99, lookup = hit))
        assertNull(peers.get("nas", now = 0, lookup = miss))
        assertNull(peers.get("nas", now = 9, lookup = miss))
        assertEquals(2, asked)
        assertNull(peers.get("nas", now = 10, lookup = miss))
        assertEquals(peer, peers.get("pc", now = 100, lookup = hit))
        assertEquals(4, asked)
    }

    @Test
    fun aFreshLookupAlwaysAsksAndIsKept() {
        val peers = PeerLookups(hitTtlNs = 100, missTtlNs = 100)
        assertNull(peers.get("pc", now = 0) { null })
        assertEquals(peer, peers.get("pc", now = 1, fresh = true) { peer })
        assertEquals(peer, peers.get("pc", now = 2) { error("kept") })
    }

    @Test
    fun clearDropsAnswersAndALookupThatWasOut() {
        val peers = PeerLookups(hitTtlNs = 100, missTtlNs = 100)
        peers.get("pc", now = 0) { peer }
        // A node that stops while a lookup is out: the old node's answer is not kept for the new one.
        assertEquals(peer, peers.get("nas", now = 0) { peers.clear(); peer })
        assertNull(peers.get("pc", now = 1) { null })
        assertNull(peers.get("nas", now = 1) { null })
    }
}
