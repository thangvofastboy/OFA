package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WideTabletTest {
    @Test
    fun aTabletSplitsOnceBothPanesFit() {
        assertFalse(isWide(widthDp = 600, smallestDp = 600))
        assertFalse(isWide(widthDp = 779, smallestDp = 600))
        assertTrue(isWide(widthDp = 780, smallestDp = 600))
        assertTrue(isWide(widthDp = 800, smallestDp = 800))
    }

    @Test
    fun aPhoneOnItsSideKeepsTheOldThreshold() {
        assertFalse(isWide(widthDp = 800, smallestDp = 411))
        assertFalse(isWide(widthDp = 839, smallestDp = 599))
        assertTrue(isWide(widthDp = 840, smallestDp = 411))
    }

    @Test
    fun aPhoneInPortraitNeverSplits() {
        assertFalse(isWide(widthDp = 411, smallestDp = 411))
        assertFalse(isWide(widthDp = 599, smallestDp = 599))
    }

    @Test
    fun theGutterCapsContentAt720AndIsNeverNegative() {
        assertEquals(0f, readableGutter(411f), 0f)
        assertEquals(0f, readableGutter(720f), 0f)
        assertEquals(40f, readableGutter(800f), 0f)
        assertEquals(280f, readableGutter(1280f), 0f)
        assertEquals(0f, readableGutter(0f), 0f)
    }
}
