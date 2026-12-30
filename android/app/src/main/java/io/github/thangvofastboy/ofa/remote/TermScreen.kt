package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.text.selection.SelectionState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import kotlinx.coroutines.launch

// A monospace cell is about 0.6 of the font size wide.
internal const val CELL_WIDTH = 0.6f
private const val MIN_SP = 5f
private const val MAX_SP = 28f
private const val PLAIN_SP = 12f
private const val PREFETCH_TOP_THRESHOLD = 35

private val sharedRowCache = AnsiRowCache()

/** Whether some text is selected, which holds the screen still. */
internal val SelectionState.holds: Boolean
    get() = selectedTexts.any { it.isNotEmpty() }

/** Where `query` appears in `text`, ignoring case; nothing for an empty query. */
fun findAll(text: String, query: String): List<IntRange> {
    if (query.isEmpty()) return emptyList()
    val found = mutableListOf<IntRange>()
    var from = text.indexOf(query, ignoreCase = true)
    while (from >= 0) {
        found += from until from + query.length
        from = text.indexOf(query, from + query.length, ignoreCase = true)
    }
    return found
}

/** Matches of `query` in the cached history; counted apart from the live rows, so only a frame that pushes rows into history rescans it. */
internal fun historyMatches(rows: List<AnnotatedString>, query: String): Int = rows.sumOf { findAll(it.text, query).size }

/** Matches of `query` in the frame's rows, without the agent's input box when it is hidden. */
internal fun liveMatches(frame: Frame?, hideInput: Boolean, query: String): Int {
    if (frame == null || query.isEmpty()) return 0
    val hidden = if (hideInput) inputBox(frame.lines) else null
    return keptRows(frame.rows.size, hidden).sumOf { findAll(frame.lines[it], query).size }
}

private fun highlight(row: AnnotatedString, query: String): AnnotatedString {
    val found = findAll(row.text, query)
    if (found.isEmpty()) return row
    return buildAnnotatedString {
        append(row)
        found.forEach { addStyle(SpanStyle(background = Color(0xFFFACC15), color = Color.Black), it.first, it.last + 1) }
    }
}

/** The prepared frame, built off the UI thread. */
internal data class Frame(
    val rows: List<AnnotatedString>,
    val cols: Int,
    val background: Color,
    val foreground: Color,
    val revision: String,
    val scrollOffset: Int = 0,
    val scrollMax: Int = 0,
) {
    /** Each row's text, for finding the agent's input box and its numbered answers. */
    val lines: List<String> = rows.map { it.text }
}

/** The pinch zoom, kept per phone: a factor on the fitted or plain size. */
private fun savedZoom(context: Context) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).getFloat("zoom", 1f)

private fun saveZoom(context: Context, zoom: Float) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).edit { putFloat("zoom", zoom) }

/**
 * Virtualized terminal screen backed by [LazyListState], client-side scrollback caching,
 * smart auto-hiding scrollbars, and clean wrap-mode suppression of horizontal scrolling.
 */
@Composable
internal fun TermCanvas(
    frame: Frame?,
    fit: Boolean,
    wrap: Boolean,
    hideInput: Boolean,
    query: String,
    modifier: Modifier,
    scrollHistory: (Int) -> Unit,
    historyState: PaneHistoryState = PaneHistoryState(),
    onNeedMoreHistory: (() -> Unit)? = null,
    paneKey: String? = null,
    topClearance: Dp = 4.dp,
    onJumpToBottom: (() -> Unit)? = null,
    selection: SelectionState,
    /** A tap on a character: its row in `frame`, its UTF-16 offset, and the row's text. */
    tap: (Int, Int, String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val onHistory by rememberUpdatedState(scrollHistory)
    val onNeedMore by rememberUpdatedState(onNeedMoreHistory)
    // One lambda for the screen's life: a new one each frame would make every
    // row recompose and lay out again, changed or not.
    val onTap by rememberUpdatedState(tap)
    val rowTap = remember { { row: Int, offset: Int, text: String -> onTap(row, offset, text) } }
    var zoom by remember(Prefs.zoomResets) { mutableFloatStateOf(savedZoom(context)) }
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .background(frame?.background ?: Color.Black)
            .pointerInput(Prefs.zoomResets) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    val before = zoom
                    do {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        if (event.changes.count { it.pressed } >= 2) {
                            val factor = event.calculateZoom()
                            if (factor != 1f) {
                                zoom = (zoom * factor).coerceIn(0.4f, 4f)
                                event.changes.forEach { it.consume() }
                            }
                        }
                    } while (event.changes.any { it.pressed })
                    if (zoom != before) saveZoom(context, zoom)
                }
            }
            .padding(6.dp),
    ) {
        if (frame == null) return@BoxWithConstraints Empty(stringResource(R.string.terminal_waiting))
        val density = LocalDensity.current
        val fitted = with(density) { (maxWidth.toPx() / (frame.cols.coerceAtLeast(1) * CELL_WIDTH)).toSp() }.value
        val base = if (fit) fitted else PLAIN_SP
        val size = (base * zoom).coerceIn(MIN_SP, MAX_SP)
        val style = remember(size) {
            TextStyle(fontFamily = FontFamily.Monospace, fontSize = size.sp, lineHeight = (size * 1.2f).sp)
        }
        val listState = rememberLazyListState()
        val colsScroll = rememberScrollState()
        var following by remember(paneKey) { mutableStateOf(true) }
        var draggingScrollbar by remember { mutableStateOf(false) }
        var historyOffset by remember(paneKey) { mutableIntStateOf(0) }
        val selecting by remember(selection) { derivedStateOf { selection.holds } }
        val trackAndSendHistory by rememberUpdatedState { lines: Int ->
            // A held screen would not show the computer scrolling.
            if (!selection.holds) {
                historyOffset = clampHistoryOffset(historyOffset, lines)
                onHistory(lines)
            }
        }
        val isDraggingBar by rememberUpdatedState(draggingScrollbar)

        val liveRows = remember(frame, hideInput, query) {
            keptRows(frame.rows.size, if (hideInput) inputBox(frame.lines) else null).map { index ->
                index to frame.rows[index].let { if (query.isEmpty()) it else highlight(it, query) }
            }
        }
        // Highlighted per visible row: a row scrolling into history must not re-highlight all 2000.
        val cachedRows = historyState.historyRows
        val histCount = cachedRows.size
        val totalItems = histCount + liveRows.size

        // Keep a scrolled-up view on the same row when older rows are prepended or the oldest trimmed at the cap.
        // At the cap rows are keyed by their number, so LazyList itself follows a trim, even mid-drag.
        // Below it they are keyed by position, and the view is moved here after a prepend.
        val capped = historyState.historyRows.size >= MAX_CACHED_HISTORY_ROWS
        var lastHistory by remember(paneKey) { mutableStateOf(historyState) }
        // A drag or fling would cancel the jump: it waits for the gesture to end, and a cancelled one carries over.
        LaunchedEffect(historyState.rowBase, capped, listState.isScrollInProgress) {
            if (lazyKeysFollow(lastHistory, historyState)) {
                lastHistory = historyState
                return@LaunchedEffect
            }
            if (listState.isScrollInProgress) return@LaunchedEffect
            val shift = historyAnchorShift(lastHistory, historyState)
            if (shift != 0 && !following) {
                val target = (listState.firstVisibleItemIndex + shift).coerceIn(0, (totalItems - 1).coerceAtLeast(0))
                listState.scrollToItem(target, listState.firstVisibleItemScrollOffset)
            }
            lastHistory = historyState
        }

        // Sync bottom-follow state cleanly without recomposing parent on every pixel delta.
        val scrollOffset by rememberUpdatedState(frame.scrollOffset)
        LaunchedEffect(listState, paneKey) {
            snapshotFlow { Triple(listState.isScrollInProgress, listState.canScrollForward, listState.lastScrolledBackward) }.collect { (moving, canForward, back) ->
                val atBottom = !canForward
                if (moving && back && !atBottom) {
                    following = false
                } else if (!moving && atBottom && scrollOffset == 0) {
                    following = true
                }
            }
        }
        LaunchedEffect(totalItems, frame.revision, following, isDraggingBar, selecting) {
            if (following && !selecting && !listState.isScrollInProgress && !isDraggingBar && totalItems > 0 && frame.scrollOffset == 0) {
                listState.scrollToItem(totalItems - 1)
            }
        }

        // Prefetch older scrollback automatically when the user scrolls near the top of local cache.
        val nearTop by remember { derivedStateOf { listState.firstVisibleItemIndex < PREFETCH_TOP_THRESHOLD } }
        LaunchedEffect(nearTop, paneKey, historyState.hasMoreRemote, selecting) {
            if (nearTop && !selecting && historyState.hasMoreRemote) {
                onNeedMore?.invoke()
            }
        }

        // Jump to search hit cleanly inside LazyColumn.
        LaunchedEffect(query) {
            if (query.isEmpty()) return@LaunchedEffect
            val inHistory = cachedRows.indexOfFirst { findAll(it.text, query).isNotEmpty() }
            val hitIndex = if (inHistory >= 0) {
                inHistory
            } else {
                val inLive = liveRows.indexOfFirst { findAll(it.second.text, query).isNotEmpty() }
                if (inLive >= 0) histCount + inLive else -1
            }
            if (hitIndex >= 0) {
                following = false
                listState.scrollToItem(hitIndex)
            }
        }

        val linePx = with(density) { (size * 1.2f).sp.toPx() }.coerceAtLeast(1f)
        val historyNestedScroll = remember(linePx) {
            object : NestedScrollConnection {
                var carried = 0f

                override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                    if (available.y == 0f) return Offset.Zero
                    carried += available.y
                    val lines = (carried / linePx).toInt()
                    if (lines != 0) {
                        carried -= lines * linePx
                        trackAndSendHistory(lines)
                    }
                    return Offset(0f, available.y)
                }
            }
        }

        val pans = shouldPanHorizontally(wrap, fit, size, fitted)
        LaunchedEffect(pans) {
            if (!pans && colsScroll.value != 0) colsScroll.scrollTo(0)
        }
        val paneContentWidth = if (pans) {
            with(density) { (frame.cols.coerceAtLeast(1) * CELL_WIDTH * size.sp.toPx()).toDp() }.coerceAtLeast(maxWidth)
        } else {
            maxWidth
        }

        val showJumpButton by remember(historyOffset, frame.scrollOffset) {
            derivedStateOf {
                (!following && listState.canScrollForward) || historyOffset > 0 || frame.scrollOffset > 0
            }
        }

        Box(Modifier.fillMaxSize()) {
            val scrollHostModifier = if (pans) {
                Modifier.fillMaxSize().nestedScroll(historyNestedScroll).horizontalScroll(colsScroll)
            } else {
                Modifier.fillMaxSize().nestedScroll(historyNestedScroll)
            }
            Box(scrollHostModifier) {
                SelectionContainer(state = selection) {
                    LazyColumn(
                        state = listState,
                        modifier = if (pans) Modifier.fillMaxHeight().width(paneContentWidth) else Modifier.fillMaxSize(),
                    ) {
                        val rowBase = historyState.rowBase
                        itemsIndexed(
                            items = cachedRows,
                            key = if (capped) { index, _ -> termRowKey(rowBase, index) } else null,
                            contentType = { _, _ -> "row" },
                        ) { _, row ->
                            Text(
                                text = remember(row, query) { if (query.isEmpty()) row else highlight(row, query) },
                                style = style,
                                softWrap = wrap,
                                maxLines = if (wrap) Int.MAX_VALUE else 1,
                            )
                        }
                        // Numbered on from the history, so a row keeps its key when it scrolls into it.
                        itemsIndexed(
                            items = liveRows,
                            key = if (capped) { index, _ -> termRowKey(rowBase, histCount + index) } else null,
                            contentType = { _, _ -> "row" },
                        ) { _, (frameRowIdx, row) ->
                            TermRow(row, frameRowIdx, style, wrap, rowTap)
                        }
                    }
                }
            }
            TermLazyVerticalScrollbar(
                listState = listState,
                totalItems = totalItems,
                historyOffset = historyOffset,
                onScrollViewportItem = { target ->
                    following = totalItems > 0 && target >= totalItems - 2
                },
                onScrollHistory = { lines -> trackAndSendHistory(lines) },
                onDragStateChanged = { draggingScrollbar = it },
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .padding(top = topClearance, bottom = 8.dp),
            )
            if (pans) {
                TermHorizontalScrollbar(
                    scrollState = colsScroll,
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .fillMaxWidth()
                        .padding(start = 4.dp, end = 26.dp, bottom = 1.dp),
                )
            }
            TermJumpBottomButton(
                visible = showJumpButton,
                onClick = {
                    selection.clear()
                    following = true
                    scope.launch {
                        if (totalItems > 0) listState.scrollToItem(totalItems - 1)
                    }
                    if (historyOffset > 0 || frame.scrollOffset > 0) {
                        if (onJumpToBottom != null) onJumpToBottom() else onHistory(-5_000)
                        historyOffset = 0
                    }
                },
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = 28.dp, bottom = 10.dp),
            )
        }
    }
}

/** The rows of `count` that stay shown: all but the hidden input box's. */
internal fun keptRows(count: Int, hidden: IntRange?): List<Int> = (0 until count).filter { hidden == null || it !in hidden }

/**
 * One live row of the screen. A tap on it is reported without being consumed, so
 * a long press still selects and a swipe still scrolls.
 */
@Composable
private fun TermRow(row: AnnotatedString, index: Int, style: TextStyle, wrap: Boolean, tap: (Int, Int, String) -> Unit) {
    val onTap by rememberUpdatedState(tap)
    val layout = remember { arrayOfNulls<TextLayoutResult>(1) }
    Text(
        row,
        Modifier
            .fillMaxWidth()
            .pointerInput(index) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    if (down.isConsumed) return@awaitEachGesture
                    while (true) {
                        val event = awaitPointerEvent(PointerEventPass.Final)
                        val change = event.changes.firstOrNull { it.id == down.id } ?: return@awaitEachGesture
                        if (event.changes.count { it.pressed } > 1) return@awaitEachGesture
                        if ((change.position - down.position).getDistance() > viewConfiguration.touchSlop) return@awaitEachGesture
                        if (change.pressed) continue
                        if (change.uptimeMillis - down.uptimeMillis >= viewConfiguration.longPressTimeoutMillis) return@awaitEachGesture
                        val shown = layout[0] ?: return@awaitEachGesture
                        charAt(shown, change.position)?.let { onTap(index, it, shown.layoutInput.text.text) }
                        return@awaitEachGesture
                    }
                }
            },
        style = style,
        softWrap = wrap,
        maxLines = if (wrap) Int.MAX_VALUE else 1,
        onTextLayout = { layout[0] = it },
    )
}

private fun charAt(layout: TextLayoutResult, position: Offset): Int? {
    val text = layout.layoutInput.text.text
    if (text.isEmpty()) return null
    var offset = layout.getOffsetForPosition(position).coerceAtMost(text.length - 1)
    val box = layout.getBoundingBox(offset)
    if (offset > 0 && (position.x < box.left || position.y < box.top)) offset--
    if (offset > 0 && Character.isLowSurrogate(text[offset])) offset--
    val endBox = layout.getBoundingBox(offset)
    if (position.x > endBox.right + (endBox.width * 0.5f)) return null
    return offset
}

/** The screen as styled text; reuses cached `AnnotatedString`s for unchanged rows. */
internal fun render(screen: Screen): Frame {
    val colors = screen.colors
    val colorsHash = colors.hashCode()
    val grid = parseAnsi(screen.ansi, screen.rows, colors.ansi)
    val rows = grid.rows.mapIndexed { index, runs ->
        val rawSignature = buildString {
            runs.forEach { r ->
                append(r.text)
                append('\u0001')
                append(r.style.fg ?: -1)
                append(':')
                append(r.style.bg ?: -1)
                append(':')
                var flags = 0
                if (r.style.bold) flags = flags or 1
                if (r.style.dim) flags = flags or 2
                if (r.style.italic) flags = flags or 4
                if (r.style.underline) flags = flags or 8
                if (r.style.reversed) flags = flags or 16
                if (r.style.hidden) flags = flags or 32
                if (r.style.strike) flags = flags or 64
                append(flags)
                append('\u0002')
            }
        }
        val baseRow = sharedRowCache.getOrPut(colorsHash, rawSignature) {
            buildAnnotatedString {
                runs.forEach { run ->
                    pushStyle(span(run.style, colors))
                    append(run.text)
                    pop()
                }
            }
        }
        val cursor = grid.cursor?.takeIf { it.first == index } ?: return@mapIndexed baseRow
        buildAnnotatedString {
            append(baseRow)
            val column = cursor.second.coerceIn(0, maxOf(screen.cols - 1, 0))
            while (length <= column) append(' ')
            addStyle(SpanStyle(color = Color(colors.background), background = Color(colors.cursor)), column, column + 1)
        }
    }
    return Frame(
        rows = rows,
        cols = screen.cols,
        background = Color(colors.background),
        foreground = Color(colors.foreground),
        revision = screen.revision,
        scrollOffset = screen.scrollOffset,
        scrollMax = screen.scrollMax,
    )
}

private fun span(style: Style, colors: TermColors): SpanStyle {
    var fg = style.fg ?: colors.foreground
    var bg = style.bg
    if (style.reversed) {
        val swapped = bg ?: colors.background
        bg = fg
        fg = swapped
    }
    if (style.hidden) fg = bg ?: colors.background
    val ink = Color(fg).let { if (style.dim) it.copy(alpha = 0.6f) else it }
    val lines = listOfNotNull(
        TextDecoration.Underline.takeIf { style.underline },
        TextDecoration.LineThrough.takeIf { style.strike },
    )
    return SpanStyle(
        color = ink,
        background = bg?.let(::Color) ?: Color.Unspecified,
        fontWeight = if (style.bold) FontWeight.Bold else null,
        fontStyle = if (style.italic) FontStyle.Italic else null,
        textDecoration = if (lines.isEmpty()) null else TextDecoration.combine(lines),
    )
}
