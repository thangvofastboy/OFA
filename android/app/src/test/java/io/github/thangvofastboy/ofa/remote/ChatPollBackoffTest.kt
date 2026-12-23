package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatPollBackoffTest {
    @Test
    fun noFailureKeepsTheUsualCadence() {
        assertEquals(CHAT_ACTIVE_POLL_MS, chatPollDelayMs("working", false, ChatPollMode.Normal, failures = 0))
        assertEquals(CHAT_UNAVAILABLE_POLL_MS, chatPollDelayMs(null, true, ChatPollMode.Normal, failures = 0))
    }

    @Test
    fun aFailureNeverPollsFasterThanUsual() {
        // The feed's first reconnect is 400 ms: the chat must not speed up on an error.
        for (failures in 1..3) {
            assertTrue(chatPollDelayMs("working", false, ChatPollMode.Normal, failures) >= CHAT_ACTIVE_POLL_MS)
        }
    }

    @Test
    fun repeatedFailuresBackOffUpToTheFeedsCeiling() {
        val delays = (1..8).map { chatPollDelayMs("working", false, ChatPollMode.Normal, it) }
        assertEquals(delays.sorted(), delays)
        assertEquals(sseReconnectDelayMs(99), delays.last())
        assertTrue(delays.last() > CHAT_ACTIVE_POLL_MS)
    }
}
