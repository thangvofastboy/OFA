package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.IOException
import java.io.StringReader

class LineReaderTest {
    private fun all(text: String, max: Int = 100): List<String> {
        val lines = LineReader(StringReader(text), max)
        return generateSequence { lines.line() }.toList()
    }

    @Test
    fun splitsOnNewlinesAndDropsCarriageReturns() {
        assertEquals(listOf("event: a", "data: 1", ""), all("event: a\r\ndata: 1\n\n"))
        assertEquals(listOf("tail"), all("tail"))
        assertNull(LineReader(StringReader(""), 10).line())
    }

    @Test
    fun aLineLongerThanOneChunkStaysWhole() {
        val long = "x".repeat(20_000)
        assertEquals(listOf(long, "next"), all("$long\nnext\n", max = 30_000))
    }

    @Test
    fun aLinePastTheCapIsRefused() {
        assertThrows(IOException::class.java) { all("y".repeat(50), max = 10) }
    }
}
