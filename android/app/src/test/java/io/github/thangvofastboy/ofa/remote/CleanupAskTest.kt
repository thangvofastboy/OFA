package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.IOException

class CleanupAskTest {
    @Test
    fun aQueuedAskIsSent() {
        assertEquals(CleanupState.Sent, cleanupOutcome(null))
    }

    @Test
    fun theComputersRefusalsEachHaveTheirOwnWords() {
        assertEquals(CleanupState.Off, cleanupOutcome(ApiError(403, "cleanup_disabled", "off")))
        assertEquals(CleanupState.Refused, cleanupOutcome(ApiError(409, "refused", "not local")))
        assertEquals(CleanupState.Already, cleanupOutcome(ApiError(429, "too_soon", "wait")))
        assertEquals(CleanupState.Missing, cleanupOutcome(ApiError(404, "not_found", "no route")))
    }

    @Test
    fun anyOtherFailureIsAFailure() {
        assertEquals(CleanupState.Failed, cleanupOutcome(IOException("timeout")))
        assertEquals(CleanupState.Failed, cleanupOutcome(ApiError(503, "busy", "busy")))
        assertEquals(CleanupState.Failed, cleanupOutcome(ApiError(403, "terminal_disabled", "other 403")))
    }
}
