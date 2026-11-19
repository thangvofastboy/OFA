package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class StoreTest {
    private val a = Server("10.0.0.1", "http://10.0.0.1:8787", "ta")
    private val b = Server("10.0.0.2", "http://10.0.0.2:8787", "tb")

    @Test
    fun renamedSetsTrimmedAliasOnlyOnThatComputer() {
        val out = listOf(a, b).renamed(a.origin, "  Office  ")
        assertEquals("Office", out[0].alias)
        assertEquals("Office", out[0].label)
        assertEquals(a.token, out[0].token)
        assertEquals(b, out[1])
    }

    @Test
    fun renamedBlankClearsAlias() {
        val out = listOf(a.copy(alias = "Office")).renamed(a.origin, "   ")
        assertNull(out[0].alias)
        assertEquals(a.name, out[0].label)
    }

    @Test
    fun renamedIsBounded() {
        assertEquals(MAX_ALIAS, listOf(a).renamed(a.origin, "x".repeat(MAX_ALIAS + 9))[0].alias?.length)
    }

    @Test
    fun renamedNeverSplitsAnEmoji() {
        val alias = "x".repeat(MAX_ALIAS - 1) + "\uD83D\uDE00"
        assertEquals("x".repeat(MAX_ALIAS - 1), listOf(a).renamed(a.origin, alias)[0].alias)
    }

    @Test
    fun puttingKeepsAliasWhenPairedAgain() {
        val out = listOf(a.copy(alias = "Office"), b).putting(a.copy(token = "new"))
        assertEquals(listOf(b.origin, a.origin), out.map { it.origin })
        assertEquals("Office", out[1].alias)
        assertEquals("new", out[1].token)
    }

    @Test
    fun puttingPrefersNewAliasAndAddsNewComputers() {
        assertEquals("Home", listOf(a.copy(alias = "Office")).putting(a.copy(alias = "Home")).single().alias)
        assertEquals(listOf(a, b), listOf(a).putting(b))
    }
}
