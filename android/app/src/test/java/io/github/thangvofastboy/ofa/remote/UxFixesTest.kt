package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UxFixesTest {
    @Test
    fun clearingOneQueuedPromptAsksNothingButManyAsk() {
        assertFalse(clearNeedsConfirm(1))
        assertTrue(clearNeedsConfirm(2))
        assertTrue(clearNeedsConfirm(5))
    }

    @Test
    fun aStoppedSendKeepsWhatWasTypedAndResumesFromIt() = runBlocking {
        val chunks = List(5) { Input.Text("p$it") }
        val typed = mutableListOf<String>()
        var delivered = 0
        var stopAfter = 2
        val finished = typeChunks(chunks, delivered, { typed += (it as Input.Text).text }, { delivered >= stopAfter }) { delivered = it }
        assertFalse(finished)
        assertEquals(2, delivered)
        stopAfter = Int.MAX_VALUE
        assertTrue(typeChunks(chunks, delivered, { typed += (it as Input.Text).text }, { false }) { delivered = it })
        assertEquals(listOf("p0", "p1", "p2", "p3", "p4"), typed)
    }

    @Test
    fun onlyNonOkHealthLevelsCarryAMark() {
        assertEquals("", levelMark(Level.Ok))
        assertTrue(levelMark(Level.Warn).isNotBlank())
        assertTrue(levelMark(Level.Bad).isNotBlank())
        assertTrue(levelMark(Level.Warn) != levelMark(Level.Bad))
    }
}
