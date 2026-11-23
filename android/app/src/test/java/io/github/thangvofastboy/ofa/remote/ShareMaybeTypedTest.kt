package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.IOException
import java.net.SocketTimeoutException

class ShareMaybeTypedTest {
    private val chunks = List(4) { Input.Text("p$it") }

    /** Types until piece `failAt`, which fails with `failure` after (or instead of) reaching the pane. */
    private fun sender(typed: MutableList<String>, failAt: Int?, failure: () -> Exception): suspend (Input) -> Unit = {
        if (typed.size == failAt) throw failure()
        typed += (it as Input.Text).text
    }

    @Test
    fun aPieceThatMayHaveLeftCountsAsDeliveredAndIsNeverTypedAgain() = runBlocking {
        val typed = mutableListOf<String>()
        var delivered = 0
        var uncertain = false
        try {
            typeChunks(chunks, delivered, sender(typed, 2) { SocketTimeoutException("no reply") }, uncertain = { uncertain = true }) { delivered = it }
            fail("the failure was swallowed")
        } catch (failure: MaybeTyped) {
            assertTrue(failure.cause is SocketTimeoutException)
        }
        assertEquals(3, delivered)
        assertTrue(uncertain)
        typeChunks(chunks, delivered, sender(typed, null) { IOException() }) { delivered = it }
        assertEquals(listOf("p0", "p1", "p3"), typed)
    }

    @Test
    fun aFailureThatTypedNothingKeepsTheCount() = runBlocking {
        for (failure in listOf(
            NotSent(IOException("no route")),
            ApiError(503, VAULT_UNAVAILABLE, "locked"),
            ApiError(401, TOKEN_LOST, "pair again"),
            ApiError(403, "terminal_secret", "secret"),
        )) {
            var delivered = 0
            var uncertain = false
            try {
                typeChunks(chunks, 0, sender(mutableListOf(), 1) { failure }, uncertain = { uncertain = true }) { delivered = it }
                fail("the failure was swallowed")
            } catch (thrown: Exception) {
                assertFalse(thrown is MaybeTyped)
            }
            assertEquals(failure.toString(), 1, delivered)
            assertFalse(failure.toString(), uncertain)
        }
    }

    @Test
    fun aCheckBeforeThePieceTypesNothing() = runBlocking {
        var delivered = 0
        var checks = 0
        try {
            typeChunks(chunks, 0, { }, check = { if (++checks == 2) throw IOException("agents lost") }) { delivered = it }
            fail("the failure was swallowed")
        } catch (_: IOException) {
            // A MaybeTyped is no IOException, so it would escape this and fail the test.
        }
        assertEquals(1, delivered)
    }

    @Test
    fun aPieceCancelledInFlightCountsAsDeliveredAndIsFlagged() = runBlocking {
        var delivered = 0
        var uncertain = false
        try {
            typeChunks(chunks, 0, sender(mutableListOf(), 1) { CancellationException("back") }, uncertain = { uncertain = true }) { delivered = it }
            fail("the cancellation was swallowed")
        } catch (_: CancellationException) {
        }
        assertEquals(2, delivered)
        assertTrue(uncertain)
    }

    @Test
    fun onlyAFailureThatNeverLeftOrWasRefusedTypedNothing() {
        assertFalse(mayHaveTyped(NotSent(IOException())))
        assertFalse(mayHaveTyped(ApiError(503, VAULT_UNAVAILABLE, "")))
        assertFalse(mayHaveTyped(ApiError(409, "conflict", "")))
        assertTrue(mayHaveTyped(ApiError(500, "internal", "")))
        assertTrue(mayHaveTyped(SocketTimeoutException()))
        assertTrue(mayHaveTyped(IOException("reset")))
    }
}
