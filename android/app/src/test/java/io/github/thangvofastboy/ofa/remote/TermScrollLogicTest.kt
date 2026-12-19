package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TermScrollLogicTest {
    @Test
    fun thumbGeometryComputesProportionAndClampsMinimum() {
        assertEquals(ThumbGeometry(0f, 0f), thumbGeometry(0, 100, 100f, 0f, 36f))
        assertEquals(ThumbGeometry(0f, 200f), thumbGeometry(0, 0, 200f, 200f, 36f))

        val mid = thumbGeometry(value = 500, maxValue = 1000, viewportPx = 200f, trackPx = 200f, minThumbPx = 36f)
        // rawLen = 200 * (200 / 1200) = 33.33 -> clamped to 36f; travel = 164f -> mid = 82f
        assertEquals(36f, mid.lengthPx, 0.01f)
        assertEquals(82f, mid.offsetPx, 0.01f)

        val end = thumbGeometry(value = 1000, maxValue = 1000, viewportPx = 200f, trackPx = 200f, minThumbPx = 36f)
        assertEquals(164f, end.offsetPx, 0.01f)
    }

    @Test
    fun positionToScrollValueCentersThumbAndClampsBounds() {
        assertEquals(0, positionToScrollValue(touchY = 0f, trackPx = 200f, thumbPx = 40f, maxValue = 1000))
        assertEquals(500, positionToScrollValue(touchY = 100f, trackPx = 200f, thumbPx = 40f, maxValue = 1000))
        assertEquals(1000, positionToScrollValue(touchY = 200f, trackPx = 200f, thumbPx = 40f, maxValue = 1000))
        assertEquals(0, positionToScrollValue(touchY = 50f, trackPx = 100f, thumbPx = 100f, maxValue = 500))
    }

    @Test
    fun dragDeltaToHistoryLinesAccumulatesSubLineRemainders() {
        // Dragging UP (negative deltaY) yields positive lines (up into history)
        val (l1, c1) = dragDeltaToHistoryLines(deltaY = -6f, pxPerLine = 10f, carriedPx = 0f)
        assertEquals(0, l1)
        assertEquals(6f, c1, 0.01f)

        val (l2, c2) = dragDeltaToHistoryLines(deltaY = -8f, pxPerLine = 10f, carriedPx = c1)
        assertEquals(1, l2)
        assertEquals(4f, c2, 0.01f)

        // Dragging DOWN (positive deltaY) yields negative lines (down toward live output)
        val (l3, _) = dragDeltaToHistoryLines(deltaY = 25f, pxPerLine = 10f, carriedPx = 0f)
        assertEquals(-2, l3)

        assertEquals(0 to 0f, dragDeltaToHistoryLines(-10f, 0f, 5f))
    }

    @Test
    fun historyOffsetClampingAndScrubberThumbPosition() {
        assertEquals(0, clampHistoryOffset(10, -50))
        assertEquals(25, clampHistoryOffset(10, 15))
        assertEquals(5_000, clampHistoryOffset(4_990, 50))

        // At live output (0), thumb rests at bottom (trackPx - thumbPx = 160f)
        assertEquals(160f, historyThumbOffset(0, trackPx = 200f, thumbPx = 40f, historyScaleLines = 400), 0.01f)
        assertEquals(80f, historyThumbOffset(200, trackPx = 200f, thumbPx = 40f, historyScaleLines = 400), 0.01f)
        assertEquals(0f, historyThumbOffset(600, trackPx = 200f, thumbPx = 40f, historyScaleLines = 400), 0.01f)
    }

    @Test
    fun verticalScrollbarStaysHiddenAtBottomAndRevealsPastThreshold() {
        assertFalse(shouldRevealVerticalScrollbar(historyOffset = 0, viewportUpPx = 0, revealThresholdPx = 48, dragging = false))
        assertFalse(shouldRevealVerticalScrollbar(historyOffset = 2, viewportUpPx = 16, revealThresholdPx = 48, dragging = false))
        assertTrue(shouldRevealVerticalScrollbar(historyOffset = 3, viewportUpPx = 0, revealThresholdPx = 48, dragging = false))
        assertTrue(shouldRevealVerticalScrollbar(historyOffset = 0, viewportUpPx = 48, revealThresholdPx = 48, dragging = false))
        assertTrue(shouldRevealVerticalScrollbar(historyOffset = 0, viewportUpPx = 0, revealThresholdPx = 48, dragging = true))

        assertTrue(isAtVerticalBottom(historyOffset = 0, scrollValue = 200, maxScrollValue = 200))
        assertTrue(isAtVerticalBottom(historyOffset = 0, scrollValue = 195, maxScrollValue = 200))
        assertFalse(isAtVerticalBottom(historyOffset = 1, scrollValue = 200, maxScrollValue = 200))
        assertFalse(isAtVerticalBottom(historyOffset = 0, scrollValue = 150, maxScrollValue = 200))
    }

    @Test
    fun horizontalScrollbarRevealsOnScrollOrPastThreshold() {
        assertFalse(shouldRevealHorizontalScrollbar(scrollValue = 0, isScrolling = false, revealThresholdPx = 48))
        assertFalse(shouldRevealHorizontalScrollbar(scrollValue = 20, isScrolling = false, revealThresholdPx = 48))
        assertTrue(shouldRevealHorizontalScrollbar(scrollValue = 48, isScrolling = false, revealThresholdPx = 48))
        assertTrue(shouldRevealHorizontalScrollbar(scrollValue = 0, isScrolling = true, revealThresholdPx = 48))
    }
}
