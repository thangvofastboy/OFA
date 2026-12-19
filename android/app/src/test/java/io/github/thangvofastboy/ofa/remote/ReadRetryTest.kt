package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException
import java.net.SocketTimeoutException

class ReadRetryTest {
    @Test
    fun aPooledSocketOfaClosedIsAlwaysAskedAgain() {
        assertTrue(retriesRead(IOException("unexpected end of stream"), 10_000))
        assertTrue(retriesRead(IOException("unexpected end of stream"), 50_000))
    }

    @Test
    fun onlyAShortReadIsAskedAgainAfterATimeout() {
        // A silent pooled socket after the phone's network moved: a fresh one may answer.
        assertTrue(retriesRead(SocketTimeoutException("Read timed out"), 10_000))
        // A check's log that timed out would only wait, and read GitHub, as long again.
        assertFalse(retriesRead(SocketTimeoutException("Read timed out"), 50_000))
    }
}
