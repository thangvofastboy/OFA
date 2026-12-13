package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TabCreateTest {
    @Test
    fun blankAndWhitespaceGiveValidNullName() {
        assertEquals(OptionalTabName.Valid(null), optionalTabName(""))
        assertEquals(OptionalTabName.Valid(null), optionalTabName("   \t "))
    }

    @Test
    fun nonBlankNameIsTrimmedAndValidated() {
        assertEquals(OptionalTabName.Valid("Build"), optionalTabName("  Build \n"))
        val max = "đ".repeat(MAX_TAB_NAME)
        assertEquals(OptionalTabName.Valid(max), optionalTabName(max))
    }

    @Test
    fun controlCharsAndOverlongNamesAreInvalid() {
        assertEquals(OptionalTabName.Invalid, optionalTabName("a\nb"))
        assertEquals(OptionalTabName.Invalid, optionalTabName("a\u001b[31mb"))
        assertEquals(OptionalTabName.Invalid, optionalTabName("x".repeat(MAX_TAB_NAME + 1)))
    }

    @Test
    fun createTabBodyIncludesNameOnlyWhenProvided() {
        val unnamed = createTabBody(null)
        assertEquals("tab", unnamed.getString("command"))
        assertFalse(unnamed.has("name"))

        val named = createTabBody("API tests")
        assertEquals("tab", named.getString("command"))
        assertTrue(named.has("name"))
        assertEquals("API tests", named.getString("name"))
    }
}
