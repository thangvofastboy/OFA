package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class RenameHintTest {
    @Test fun showsOnlyWhenUnseenAndATabExists() {
        assertEquals(true, showRenameHint(seen = false, tabCount = 1))
        assertEquals(false, showRenameHint(seen = false, tabCount = 0))
        assertEquals(false, showRenameHint(seen = true, tabCount = 3))
    }
}
