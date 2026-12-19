package io.github.thangvofastboy.ofa.remote

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/**
 * Draggable vertical scrollbar for the mobile terminal.
 *
 * Works in two modes seamlessly:
 * - When rows overflow the viewport (`maxValue > 0`), dragging/tapping seeks through
 *   on-screen rows, and continuing past the top or bottom edge scrubs desktop history.
 * - When rows fit inside the viewport (`maxValue == 0`), acts as a scrollback history
 *   scrubber sitting at the bottom at live output and scrolling up into history on drag.
 */
@Composable
internal fun TermVerticalScrollbar(
    scrollState: ScrollState,
    historyOffset: Int,
    onScrollViewport: (Int) -> Unit,
    onScrollHistory: (Int) -> Unit,
    onDragStateChanged: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    var dragging by remember { mutableStateOf(false) }
    var revealed by remember { mutableStateOf(false) }
    val density = LocalDensity.current
    val minThumbPx = with(density) { 36.dp.toPx() }
    val historyPxPerLine = with(density) { 10.dp.toPx() }
    val revealThresholdPx = with(density) { SCROLLBAR_SHOW_VIEWPORT_DP.dp.roundToPx() }

    val currentState by rememberUpdatedState(scrollState)
    val currentHistoryOffset by rememberUpdatedState(historyOffset)
    val scrollViewport by rememberUpdatedState(onScrollViewport)
    val scrollHistory by rememberUpdatedState(onScrollHistory)
    val notifyDragging by rememberUpdatedState(onDragStateChanged)

    val atBottom by remember(scrollState, historyOffset) {
        derivedStateOf { isAtVerticalBottom(historyOffset, scrollState.value, scrollState.maxValue) }
    }
    val shouldReveal by remember(scrollState, historyOffset, revealThresholdPx, dragging) {
        derivedStateOf {
            val viewportUpPx = (scrollState.maxValue - scrollState.value).coerceAtLeast(0)
            shouldRevealVerticalScrollbar(historyOffset, viewportUpPx, revealThresholdPx, dragging)
        }
    }
    LaunchedEffect(shouldReveal, atBottom, dragging, scrollState.isScrollInProgress) {
        if (shouldReveal) {
            revealed = true
        } else if (revealed && atBottom && !dragging && !scrollState.isScrollInProgress) {
            delay(SCROLLBAR_IDLE_HIDE_MS)
            revealed = false
        }
    }

    val active = dragging || scrollState.isScrollInProgress || historyOffset > 0
    val thumbAlpha by animateFloatAsState(
        when {
            !revealed -> 0f
            dragging || scrollState.isScrollInProgress -> 0.92f
            !atBottom -> 0.65f
            else -> 0.55f
        },
        label = "vscroll_alpha",
    )
    val railAlpha by animateFloatAsState(
        when {
            !revealed -> 0f
            dragging -> 0.36f
            else -> 0.16f
        },
        label = "vrail_alpha",
    )
    val thumbColor = if (dragging || historyOffset > 0) Palette.accent else Palette.muted
    val railColor = Palette.line

    Box(
        modifier = modifier
            .width(26.dp)
            .fillMaxHeight()
            .then(
                if (revealed || dragging) {
                    Modifier
                        .pointerInput(Unit) {
                            detectTapGestures { offset ->
                                val max = currentState.maxValue
                                if (max > 0) {
                                    val trackPx = size.height.toFloat()
                                    val geom = thumbGeometry(currentState.value, max, trackPx, trackPx, minThumbPx)
                                    scrollViewport(positionToScrollValue(offset.y, trackPx, geom.lengthPx, max))
                                }
                            }
                        }
                        .pointerInput(Unit) {
                            var carried = 0f
                            detectVerticalDragGestures(
                                onDragStart = {
                                    carried = 0f
                                    dragging = true
                                    notifyDragging(true)
                                },
                                onDragEnd = {
                                    dragging = false
                                    notifyDragging(false)
                                },
                                onDragCancel = {
                                    dragging = false
                                    notifyDragging(false)
                                },
                                onVerticalDrag = { change, dragAmount ->
                                    change.consume()
                                    val trackPx = size.height.toFloat()
                                    val max = currentState.maxValue
                                    if (max > 0) {
                                        val atTop = currentState.value <= 0 && dragAmount < 0f
                                        val atBottomNow = currentState.value >= max && dragAmount > 0f && currentHistoryOffset > 0
                                        if (atTop || atBottomNow) {
                                            val (lines, nextCarried) = dragDeltaToHistoryLines(dragAmount, historyPxPerLine, carried)
                                            carried = nextCarried
                                            if (lines != 0) scrollHistory(lines)
                                        } else {
                                            val geom = thumbGeometry(currentState.value, max, trackPx, trackPx, minThumbPx)
                                            val target = positionToScrollValue(change.position.y, trackPx, geom.lengthPx, max)
                                            scrollViewport(target)
                                        }
                                    } else {
                                        val (lines, nextCarried) = dragDeltaToHistoryLines(dragAmount, historyPxPerLine, carried)
                                        carried = nextCarried
                                        if (lines != 0) scrollHistory(lines)
                                    }
                                },
                            )
                        }
                } else {
                    Modifier
                },
            ),
        contentAlignment = Alignment.CenterEnd,
    ) {
        if (thumbAlpha <= 0.01f && railAlpha <= 0.01f) return@Box
        Canvas(
            Modifier
                .fillMaxHeight()
                .padding(end = 3.dp, top = 2.dp, bottom = 2.dp)
                .width(if (dragging) 5.dp else 3.5.dp),
        ) {
            val w = size.width
            val h = size.height
            if (h <= 0f) return@Canvas
            val radius = CornerRadius(w / 2f, w / 2f)
            drawRoundRect(
                color = railColor.copy(alpha = railAlpha),
                topLeft = Offset.Zero,
                size = Size(w, h),
                cornerRadius = radius,
            )
            val max = scrollState.maxValue
            val (topPx, thumbLen) = if (max > 0) {
                val geom = thumbGeometry(scrollState.value, max, h, h, minThumbPx)
                geom.offsetPx to geom.lengthPx
            } else {
                val len = minThumbPx.coerceAtMost(h)
                historyThumbOffset(historyOffset, h, len) to len
            }
            drawRoundRect(
                color = thumbColor.copy(alpha = thumbAlpha),
                topLeft = Offset(0f, topPx),
                size = Size(w, thumbLen),
                cornerRadius = radius,
            )
        }
    }
}

/**
 * Draggable vertical scrollbar tailored for virtualized `LazyColumn` terminal output:
 * reads scroll offsets inside `derivedStateOf` to avoid recomposing the terminal on scroll,
 * auto-hides when resting at live bottom, and scrubs seamlessly through cached + remote history.
 */
@Composable
internal fun TermLazyVerticalScrollbar(
    listState: LazyListState,
    totalItems: Int,
    historyOffset: Int,
    onScrollViewportItem: (Int) -> Unit,
    onScrollHistory: (Int) -> Unit,
    onDragStateChanged: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    var dragging by remember { mutableStateOf(false) }
    var revealed by remember { mutableStateOf(false) }
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val minThumbPx = with(density) { 36.dp.toPx() }
    val historyPxPerLine = with(density) { 10.dp.toPx() }

    val currentHistoryOffset by rememberUpdatedState(historyOffset)
    val currentTotal by rememberUpdatedState(totalItems)
    val scrollItem by rememberUpdatedState(onScrollViewportItem)
    val scrollHistory by rememberUpdatedState(onScrollHistory)
    val notifyDragging by rememberUpdatedState(onDragStateChanged)

    val visibleCount by remember { derivedStateOf { listState.layoutInfo.visibleItemsInfo.size.coerceAtLeast(1) } }
    val maxIndex by remember(totalItems) { derivedStateOf { (totalItems - visibleCount).coerceAtLeast(0) } }
    val firstIndex by remember { derivedStateOf { listState.firstVisibleItemIndex } }
    val atBottom by remember(historyOffset) {
        derivedStateOf { historyOffset <= 0 && !listState.canScrollForward }
    }
    val scrolledUpItems by remember(totalItems) {
        derivedStateOf { (maxIndex - firstIndex).coerceAtLeast(0) }
    }
    val shouldReveal by remember {
        derivedStateOf {
            dragging ||
                historyOffset >= SCROLLBAR_SHOW_HISTORY_LINES ||
                scrolledUpItems >= 2 ||
                (listState.isScrollInProgress && !atBottom)
        }
    }

    LaunchedEffect(shouldReveal, atBottom, dragging, listState.isScrollInProgress) {
        if (shouldReveal) {
            revealed = true
        } else if (revealed && atBottom && !dragging && !listState.isScrollInProgress) {
            delay(SCROLLBAR_IDLE_HIDE_MS)
            revealed = false
        }
    }

    val thumbAlpha by animateFloatAsState(
        when {
            !revealed -> 0f
            dragging || listState.isScrollInProgress -> 0.92f
            !atBottom -> 0.68f
            else -> 0.55f
        },
        label = "lazy_vscroll_alpha",
    )
    val railAlpha by animateFloatAsState(
        when {
            !revealed -> 0f
            dragging -> 0.36f
            else -> 0.16f
        },
        label = "lazy_vrail_alpha",
    )
    val thumbColor = if (dragging || historyOffset > 0) Palette.accent else Palette.muted
    val railColor = Palette.line

    Box(
        modifier = modifier
            .width(26.dp)
            .fillMaxHeight()
            .then(
                if (revealed || dragging) {
                    Modifier
                        .pointerInput(Unit) {
                            detectTapGestures { offset ->
                                val max = (currentTotal - listState.layoutInfo.visibleItemsInfo.size.coerceAtLeast(1)).coerceAtLeast(0)
                                if (max > 0) {
                                    val trackPx = size.height.toFloat()
                                    val vis = listState.layoutInfo.visibleItemsInfo.size.coerceAtLeast(1).toFloat()
                                    val geom = thumbGeometry(listState.firstVisibleItemIndex, max, vis, trackPx, minThumbPx)
                                    val target = positionToScrollValue(offset.y, trackPx, geom.lengthPx, max)
                                    scrollItem(target)
                                    scope.launch { listState.scrollToItem(target) }
                                }
                            }
                        }
                        .pointerInput(Unit) {
                            var carried = 0f
                            detectVerticalDragGestures(
                                onDragStart = {
                                    carried = 0f
                                    dragging = true
                                    notifyDragging(true)
                                },
                                onDragEnd = {
                                    dragging = false
                                    notifyDragging(false)
                                },
                                onDragCancel = {
                                    dragging = false
                                    notifyDragging(false)
                                },
                                onVerticalDrag = { change, dragAmount ->
                                    change.consume()
                                    val trackPx = size.height.toFloat()
                                    val vis = listState.layoutInfo.visibleItemsInfo.size.coerceAtLeast(1)
                                    val max = (currentTotal - vis).coerceAtLeast(0)
                                    if (max > 0) {
                                        val atTop = listState.firstVisibleItemIndex <= 0 &&
                                            listState.firstVisibleItemScrollOffset <= 0 &&
                                            dragAmount < 0f
                                        val atBottomNow = !listState.canScrollForward && dragAmount > 0f && currentHistoryOffset > 0
                                        if (atTop || atBottomNow) {
                                            val (lines, nextCarried) = dragDeltaToHistoryLines(dragAmount, historyPxPerLine, carried)
                                            carried = nextCarried
                                            if (lines != 0) scrollHistory(lines)
                                        } else {
                                            val geom = thumbGeometry(listState.firstVisibleItemIndex, max, vis.toFloat(), trackPx, minThumbPx)
                                            val target = positionToScrollValue(change.position.y, trackPx, geom.lengthPx, max)
                                            scrollItem(target)
                                            scope.launch { listState.scrollToItem(target) }
                                        }
                                    } else {
                                        val (lines, nextCarried) = dragDeltaToHistoryLines(dragAmount, historyPxPerLine, carried)
                                        carried = nextCarried
                                        if (lines != 0) scrollHistory(lines)
                                    }
                                },
                            )
                        }
                } else {
                    Modifier
                },
            ),
        contentAlignment = Alignment.CenterEnd,
    ) {
        if (thumbAlpha <= 0.01f && railAlpha <= 0.01f) return@Box
        Canvas(
            Modifier
                .fillMaxHeight()
                .padding(end = 3.dp, top = 2.dp, bottom = 2.dp)
                .width(if (dragging) 5.dp else 3.5.dp),
        ) {
            val w = size.width
            val h = size.height
            if (h <= 0f) return@Canvas
            val radius = CornerRadius(w / 2f, w / 2f)
            drawRoundRect(
                color = railColor.copy(alpha = railAlpha),
                topLeft = Offset.Zero,
                size = Size(w, h),
                cornerRadius = radius,
            )
            val (topPx, thumbLen) = if (maxIndex > 0) {
                val geom = thumbGeometry(firstIndex, maxIndex, visibleCount.toFloat(), h, minThumbPx)
                geom.offsetPx to geom.lengthPx
            } else {
                val len = minThumbPx.coerceAtMost(h)
                historyThumbOffset(historyOffset, h, len) to len
            }
            drawRoundRect(
                color = thumbColor.copy(alpha = thumbAlpha),
                topLeft = Offset(0f, topPx),
                size = Size(w, thumbLen),
                cornerRadius = radius,
            )
        }
    }
}

/** Smooth horizontal scrollbar shown along the terminal bottom while panning wide lines. */
@Composable
internal fun TermHorizontalScrollbar(
    scrollState: ScrollState,
    modifier: Modifier = Modifier,
) {
    if (scrollState.maxValue <= 0) return
    val density = LocalDensity.current
    val minThumbPx = with(density) { 28.dp.toPx() }
    val revealThresholdPx = with(density) { SCROLLBAR_SHOW_VIEWPORT_DP.dp.roundToPx() }
    var revealed by remember { mutableStateOf(false) }
    val shouldReveal by remember(scrollState, revealThresholdPx) {
        derivedStateOf { shouldRevealHorizontalScrollbar(scrollState.value, scrollState.isScrollInProgress, revealThresholdPx) }
    }
    val atStart by remember(scrollState) {
        derivedStateOf { scrollState.value <= 0 }
    }
    LaunchedEffect(shouldReveal, atStart, scrollState.isScrollInProgress) {
        if (shouldReveal) {
            revealed = true
        } else if (revealed && atStart && !scrollState.isScrollInProgress) {
            delay(SCROLLBAR_IDLE_HIDE_MS)
            revealed = false
        }
    }
    val alpha by animateFloatAsState(
        when {
            !revealed -> 0f
            scrollState.isScrollInProgress -> 0.88f
            else -> 0.48f
        },
        label = "hscroll_alpha",
    )
    val trackAlpha by animateFloatAsState(if (revealed) 0.22f else 0f, label = "htrack_alpha")
    if (alpha <= 0.01f && trackAlpha <= 0.01f) return
    val barColor = Palette.accent
    val trackColor = Palette.line

    Canvas(modifier.height(3.dp)) {
        val w = size.width
        val h = size.height
        if (w <= 0f) return@Canvas
        val radius = CornerRadius(h / 2f, h / 2f)
        drawRoundRect(
            color = trackColor.copy(alpha = trackAlpha),
            topLeft = Offset.Zero,
            size = Size(w, h),
            cornerRadius = radius,
        )
        val geom = thumbGeometry(scrollState.value, scrollState.maxValue, w, w, minThumbPx)
        drawRoundRect(
            color = barColor.copy(alpha = alpha),
            topLeft = Offset(geom.offsetPx, 0f),
            size = Size(geom.lengthPx, h),
            cornerRadius = radius,
        )
    }
}

/** Floating button to jump straight back down to live terminal output. */
@Composable
internal fun TermJumpBottomButton(
    visible: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn() + scaleIn(),
        exit = fadeOut() + scaleOut(),
        modifier = modifier,
    ) {
        Box(
            Modifier
                .size(36.dp)
                .clip(CircleShape)
                .background(Palette.surfaceContainerHigh.copy(alpha = 0.92f))
                .border(HudBorder, CircleShape)
                .clickable(role = Role.Button, onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                Icons.Rounded.KeyboardArrowDown,
                contentDescription = stringResource(R.string.terminal_scroll_bottom),
                tint = Palette.accent,
                modifier = Modifier.size(22.dp),
            )
        }
    }
}
