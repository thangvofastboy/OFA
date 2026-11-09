package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class ClaudeLineTest {
    @Test
    fun splitsTheStatusLineIntoItsParts() {
        assertEquals(
            ClaudeLine("Opus 5.5", "medium", "Fable", "515k"),
            claudeLine("Opus 5.5 · medium · advisor Fable · ctx 515k"),
        )
    }

    @Test
    fun leavesMissingPartsEmpty() {
        assertEquals(ClaudeLine("Sonnet 5.5", null, null, null), claudeLine("Sonnet 5.5"))
    }
}
