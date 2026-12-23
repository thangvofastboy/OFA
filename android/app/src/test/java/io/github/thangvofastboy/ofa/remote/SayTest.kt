package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class SayTest {
    private fun more(n: Int) = "+$n more"

    @Test
    fun messagesUpToTheLimitAreAllShown() {
        assertEquals("a\nb", joinSaid(listOf("a", "b"), max = 3, more = ::more))
        assertEquals("a\nb\nc", joinSaid(listOf("a", "b", "c"), max = 3, more = ::more))
    }

    @Test
    fun messagesPastTheLimitAreCountedNotDropped() {
        assertEquals("a\nb\nc\n+2 more", joinSaid(listOf("a", "b", "c", "d", "e"), max = 3, more = ::more))
    }
}
