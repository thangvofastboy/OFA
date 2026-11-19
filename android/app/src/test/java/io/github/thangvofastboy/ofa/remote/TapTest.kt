package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class TapTest {
    @Test
    fun keptRowsSkipTheHiddenInputBoxAndKeepFrameIndices() {
        assertEquals(listOf(0, 1, 2, 3), keptRows(4, null))
        assertEquals(listOf(0, 4, 5), keptRows(6, 1..3))
        assertEquals(listOf(0, 1), keptRows(4, 2..3))
        assertEquals(emptyList<Int>(), keptRows(0, null))
    }

    @Test
    fun eachRefusalReasonIsReadAndAnUnknownOneStaysSilent() {
        assertEquals(ClickRefusal.NoMouse, clickRefusal("no_mouse"))
        assertEquals(ClickRefusal.Changed, clickRefusal("changed"))
        assertEquals(ClickRefusal.Popup, clickRefusal("popup"))
        assertEquals(ClickRefusal.Outside, clickRefusal("outside"))
        assertEquals(ClickRefusal.Outside, clickRefusal("something_new"))
        assertEquals(ClickRefusal.Outside, clickRefusal(null))
    }
}
