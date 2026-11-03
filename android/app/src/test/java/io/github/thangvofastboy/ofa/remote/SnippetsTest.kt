package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class SnippetsTest {
    @Test
    fun keepingPutsTheTextFirstWithoutRepeatingIt() {
        assertEquals(listOf("b", "a"), listOf("a").keeping(" b "))
        assertEquals(listOf("a", "b"), listOf("b", "a").keeping("a"))
        assertEquals(listOf("a"), listOf("a").keeping("   "))
    }

    @Test
    fun keepingIsBounded() {
        val full = List(MAX_SNIPPETS) { "$it" }
        assertEquals(MAX_SNIPPETS, full.keeping("new").size)
        assertEquals("new", full.keeping("new").first())
        assertEquals(MAX_SNIPPET, emptyList<String>().keeping("x".repeat(MAX_SNIPPET + 5)).first().length)
    }
}
