package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenHelpersTest {
    @Test
    fun repeatedRowsGetDistinctKeys() {
        val keyed = withUniqueKeys(listOf("a", "a", "1:a", "b")) { it }
        assertEquals(keyed.size, keyed.map { it.first }.toSet().size)
        assertEquals(listOf("a", "a", "1:a", "b"), keyed.map { it.second })
    }

    @Test
    fun paneSelectionStaysUntilThePaneGoes() {
        assertEquals("p2", keepPaneSelection("p2", listOf("p1", "p2")))
        assertEquals("p1", keepPaneSelection("p2", listOf("p1")))
        assertEquals("", keepPaneSelection("p2", emptyList()))
    }

    @Test
    fun noteIsBoundedByUtf8Bytes() {
        assertTrue(noteFits("a".repeat(16 * 1024)))
        assertFalse(noteFits("é".repeat(9 * 1024)))
        assertNull(noteSetArgs("w1", "é".repeat(9 * 1024)))
    }
}
