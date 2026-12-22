package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BrowserLoopbackTest {
    @Test
    fun loopbackHostsAreRefused() {
        listOf("localhost", "LOCALHOST.", "app.localhost", "127.0.0.1", "127.8.9.10", "[::1]", "::1", "0.0.0.0", "::ffff:127.0.0.1")
            .forEach { assertTrue(it, isLoopbackHost(it)) }
    }

    @Test
    fun otherHostsPass() {
        listOf(null, "", "100.101.102.103", "fd7a:115c:a1e0::1", "192.168.1.5", "127.example.com", "1270.0.0.1", "localhostx")
            .forEach { assertFalse(it.toString(), isLoopbackHost(it)) }
    }
}
