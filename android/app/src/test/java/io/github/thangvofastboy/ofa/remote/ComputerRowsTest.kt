package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class ComputerRowsTest {
    private val a = Server("a-host", "http://a:1", "t", alias = "Alpha")
    private val b = Server("b-host", "http://b:1", "t")

    @Test
    fun keepsOrderAndMarksTheCurrentOneByOrigin() {
        val rows = computerRows(listOf(a, b), b.origin, "Company B")
        assertEquals(listOf(a.origin, b.origin), rows.map { it.origin })
        assertEquals(listOf(false, true), rows.map { it.current })
    }

    @Test
    fun currentRowUsesTheHeaderTitleAndOthersTheirLabel() {
        val rows = computerRows(listOf(a, b), b.origin, "Company B")
        assertEquals(listOf("Alpha", "Company B"), rows.map { it.label })
    }
}
