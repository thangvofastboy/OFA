package io.github.thangvofastboy.ofa.remote

// Pure scrollbar geometry and history-scrubbing math for the mobile terminal.
// Kept free of android.* and org.json.* so fast JVM unit tests cover every edge case.

/** Vertical or horizontal scrollbar thumb position and length in pixels. */
data class ThumbGeometry(val offsetPx: Float, val lengthPx: Float)

/** Computes thumb size and offset along a track of [trackPx] pixels. */
fun thumbGeometry(
    value: Int,
    maxValue: Int,
    viewportPx: Float,
    trackPx: Float,
    minThumbPx: Float,
): ThumbGeometry {
    if (trackPx <= 0f || !trackPx.isFinite()) return ThumbGeometry(0f, 0f)
    if (maxValue <= 0 || viewportPx <= 0f || !viewportPx.isFinite()) {
        return ThumbGeometry(0f, trackPx)
    }
    val totalContent = viewportPx + maxValue.toFloat()
    val rawLen = trackPx * (viewportPx / totalContent)
    val minClamped = minThumbPx.coerceAtLeast(0f).coerceAtMost(trackPx)
    val length = rawLen.coerceIn(minClamped, trackPx)
    val travel = (trackPx - length).coerceAtLeast(0f)
    val ratio = (value.coerceIn(0, maxValue).toFloat() / maxValue.toFloat()).coerceIn(0f, 1f)
    return ThumbGeometry(offsetPx = travel * ratio, lengthPx = length)
}

/** Maps a pointer Y coordinate along the rail to a `ScrollState` target in `0..maxValue`. */
fun positionToScrollValue(
    touchY: Float,
    trackPx: Float,
    thumbPx: Float,
    maxValue: Int,
): Int {
    if (maxValue <= 0 || trackPx <= thumbPx) return 0
    val travel = (trackPx - thumbPx).coerceAtLeast(1f)
    val centered = (touchY - thumbPx / 2f).coerceIn(0f, travel)
    return ((centered / travel) * maxValue.toFloat()).toInt().coerceIn(0, maxValue)
}

/**
 * Converts vertical scrollbar thumb drag [deltaY] (negative = dragging UP) into
 * terminal scrollback history line increments (positive = scroll UP into history),
 * preserving sub-line remainders in the returned pair.
 */
fun dragDeltaToHistoryLines(
    deltaY: Float,
    pxPerLine: Float,
    carriedPx: Float,
): Pair<Int, Float> {
    if (pxPerLine <= 0f || !pxPerLine.isFinite() || !deltaY.isFinite()) return 0 to 0f
    val accumulated = carriedPx + (-deltaY)
    val lines = (accumulated / pxPerLine).toInt()
    val remainder = accumulated - lines * pxPerLine
    return lines to remainder
}

/** Tracks approximate scrollback lines above live output, clamped to `0..maxHistory`. */
fun clampHistoryOffset(current: Int, deltaLines: Int, maxHistory: Int = 5_000): Int =
    (current + deltaLines).coerceIn(0, maxHistory.coerceAtLeast(0))

/**
 * Computes thumb Y offset when the whole pane fits in the viewport (`maxValue == 0`),
 * resting at the bottom (`trackPx - thumbPx`) at live output and sliding upward
 * as [historyOffset] climbs into scrollback history.
 */
fun historyThumbOffset(
    historyOffset: Int,
    trackPx: Float,
    thumbPx: Float,
    historyScaleLines: Int = 400,
): Float {
    val travel = (trackPx - thumbPx).coerceAtLeast(0f)
    if (travel <= 0f || historyScaleLines <= 0) return 0f
    val fraction = (historyOffset.coerceIn(0, historyScaleLines).toFloat() / historyScaleLines.toFloat())
        .coerceIn(0f, 1f)
    return travel * (1f - fraction)
}

internal const val SCROLLBAR_SHOW_HISTORY_LINES = 3
internal const val SCROLLBAR_SHOW_VIEWPORT_DP = 24
internal const val SCROLLBAR_IDLE_HIDE_MS = 1_500L

/** True when the user has scrolled up far enough (or is dragging) to show the vertical scrollbar. */
fun shouldRevealVerticalScrollbar(
    historyOffset: Int,
    viewportUpPx: Int,
    revealThresholdPx: Int,
    dragging: Boolean,
): Boolean = dragging ||
    historyOffset >= SCROLLBAR_SHOW_HISTORY_LINES ||
    viewportUpPx >= revealThresholdPx.coerceAtLeast(1)

/** True when both scrollback history and the viewport scroll position sit at live bottom. */
fun isAtVerticalBottom(
    historyOffset: Int,
    scrollValue: Int,
    maxScrollValue: Int,
    slackPx: Int = 8,
): Boolean = historyOffset <= 0 && scrollValue >= (maxScrollValue - slackPx).coerceAtLeast(0)

/** True when horizontal scrolling or offset past [revealThresholdPx] warrants showing the horizontal bar. */
fun shouldRevealHorizontalScrollbar(
    scrollValue: Int,
    isScrolling: Boolean,
    revealThresholdPx: Int,
): Boolean = isScrolling || scrollValue >= revealThresholdPx.coerceAtLeast(1)

/**
 * True only when lines are allowed to pan sideways: never in Wrap mode, and never when
 * Fit mode already shrinks lines cleanly inside the viewport width.
 */
fun shouldPanHorizontally(
    wrap: Boolean,
    fit: Boolean,
    sizeSp: Float,
    fittedSp: Float,
): Boolean = !wrap && (!fit || sizeSp > fittedSp + 0.01f)

/** Items to move a scrolled-up view by when the history changes from `before` to `after`. */
internal fun historyAnchorShift(before: PaneHistoryState, after: PaneHistoryState): Int =
    (before.rowBase - after.rowBase).toInt()

/** Terminal row keys once the scrollback is full: the row's number among all this pane captured. */
internal fun termRowKey(rowBase: Long, index: Int): Long = rowBase + index

/** LazyList looks for a moved key only near its old place; a trim this small is always found. */
private const val LAZY_KEY_REACH = 100

/** Whether LazyList already kept the view in place through this change, by the rows' keys. */
internal fun lazyKeysFollow(before: PaneHistoryState, after: PaneHistoryState): Boolean =
    before.historyRows.size >= MAX_CACHED_HISTORY_ROWS &&
        after.historyRows.size >= MAX_CACHED_HISTORY_ROWS &&
        historyAnchorShift(before, after) in -LAZY_KEY_REACH..-1
