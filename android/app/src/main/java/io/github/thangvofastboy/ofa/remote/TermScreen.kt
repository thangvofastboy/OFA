package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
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
private const val FOLLOW_SLACK_PX = 24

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

private fun highlight(row: AnnotatedString, query: String): AnnotatedString {
    val found = findAll(row.text, query)
    if (found.isEmpty()) return row
    return buildAnnotatedString {
        append(row)
        found.forEach { addStyle(SpanStyle(background = Color(0xFFFACC15), color = Color.Black), it.first, it.last + 1) }
    }
}

/** The prepared frame, built off the UI thread. */
internal data class Frame(val rows: List<AnnotatedString>, val cols: Int, val background: Color, val revision: String) {
    /** Each row's text, for finding the agent's input box and its numbered answers. */
    val lines: List<String> = rows.map { it.text }
}

/** The pinch zoom, kept per phone: a factor on the fitted or plain size. */
private fun savedZoom(context: Context) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).getFloat("zoom", 1f)

private fun saveZoom(context: Context, zoom: Float) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).edit { putFloat("zoom", zoom) }

/**
 * The screen. Two fingers zoom the font; past the size that fits the width,
 * the screen pans sideways rather than wrapping rows.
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
    paneKey: String? = null,
    topClearance: Dp = 4.dp,
    onJumpToBottom: (() -> Unit)? = null,
    /** A tap on a character: its row in `frame`, its UTF-16 offset, and the row's text. */
    tap: (Int, Int, String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val onHistory by rememberUpdatedState(scrollHistory)
    // One lambda for the screen's life: a new one each frame would make every
    // row recompose and lay out again, changed or not.
    val onTap by rememberUpdatedState(tap)
    val rowTap = remember { { row: Int, offset: Int, text: String -> onTap(row, offset, text) } }
    var zoom by remember(Prefs.zoomResets) { mutableFloatStateOf(savedZoom(context)) }
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .background(frame?.background ?: Color.Black)
            // Restarted with the zoom state a Settings reset makes, so a pinch
            // after the reset moves the new state rather than the old one.
            .pointerInput(Prefs.zoomResets) {
                // Seen before scrolling and selection, so a pinch is not also a drag.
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
                    // Taps, scrolls and selections end here too; only a pinch is saved.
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
        // The newest lines are at the bottom: follow them as the screen grows,
        // unless the user has scrolled up to read, until they come back down.
        val rows = rememberScrollState()
        val colsScroll = rememberScrollState()
        var following by remember { mutableStateOf(true) }
        var draggingScrollbar by remember { mutableStateOf(false) }
        var historyOffset by remember(paneKey) { mutableIntStateOf(0) }
        val trackAndSendHistory by rememberUpdatedState { lines: Int ->
            historyOffset = clampHistoryOffset(historyOffset, lines)
            onHistory(lines)
        }
        val isDraggingBar by rememberUpdatedState(draggingScrollbar)
        LaunchedEffect(rows) {
            // Only an upward scroll stops following, at once, so a frame landing
            // mid-swipe does not pull the screen down; the app's own scrolls go
            // down and never turn it off.
            snapshotFlow { Triple(rows.isScrollInProgress, rows.value, rows.lastScrolledBackward) }.collect { (moving, value, back) ->
                val atBottom = value >= rows.maxValue - FOLLOW_SLACK_PX
                if (moving && back && !atBottom) following = false else if (!moving && atBottom) following = true
            }
        }
        LaunchedEffect(rows) {
            // Not during a drag: the drag's higher priority would cancel this effect for good.
            snapshotFlow { rows.maxValue }.collect {
                if (following && !rows.isScrollInProgress && !isDraggingBar) rows.scrollTo(it)
            }
        }
        // What the screen's own scroll did not use, past its top or bottom, goes
        // to the computer as lines: down the screen is up into history.
        val linePx = with(density) { (size * 1.2f).sp.toPx() }.coerceAtLeast(1f)
        val history = remember(linePx) {
            object : NestedScrollConnection {
                var carried = 0f

                override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                    // Fling too, so a flick keeps scrolling the history.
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
        // Long-press selects across rows and offers Copy; hold the screen
        // (Actions) first so a new frame does not drop the selection.
        Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().nestedScroll(history)) {
        SelectionContainer {
            // Each kept row with its index in the frame, which a tap reports.
            val shown = remember(frame, hideInput, query) {
                keptRows(frame.rows.size, if (hideInput) inputBox(frame.lines) else null).map { index ->
                    index to frame.rows[index].let { if (query.isEmpty()) it else highlight(it, query) }
                }
            }
            // A new search shows its first match, roughly where its row sits.
            LaunchedEffect(query) {
                val first = shown.indexOfFirst { findAll(it.second.text, query).isNotEmpty() }
                if (query.isNotEmpty() && first >= 0) {
                    following = false
                    rows.scrollTo(rows.maxValue * first / shown.size.coerceAtLeast(1))
                }
            }
            // By default rows never wrap, as on the computer: a TUI's boxes keep their
            // shape and a screen wider than the phone pans sideways. With Wrap on, long
            // rows break to the screen's width instead and nothing pans.
            // Fit's estimate of a glyph's width can be a few pixels short; a fitted
            // screen clips that rather than catching diagonal swipes.
            val pans = !wrap && (!fit || size > fitted + 0.01f)
            Column(Modifier.verticalScroll(rows).then(if (pans) Modifier.horizontalScroll(colsScroll) else Modifier)) {
                // Keyed by row, so an unchanged row is skipped rather than
                // compared against whatever row now sits in its slot.
                shown.forEach { (index, row) -> key(index) { TermRow(row, index, style, wrap, rowTap) } }
            }
        }
        }
        TermVerticalScrollbar(
            scrollState = rows,
            historyOffset = historyOffset,
            onScrollViewport = { target ->
                following = target >= rows.maxValue - FOLLOW_SLACK_PX
                scope.launch { rows.scrollTo(target) }
            },
            onScrollHistory = { lines -> trackAndSendHistory(lines) },
            onDragStateChanged = { draggingScrollbar = it },
            modifier = Modifier
                .align(Alignment.CenterEnd)
                .padding(top = topClearance, bottom = 8.dp),
        )
        TermHorizontalScrollbar(
            scrollState = colsScroll,
            modifier = Modifier
                .align(Alignment.BottomStart)
                .fillMaxWidth()
                .padding(start = 4.dp, end = 26.dp, bottom = 1.dp),
        )
        TermJumpBottomButton(
            visible = (!following && rows.maxValue > 0) || historyOffset > 0,
            onClick = {
                following = true
                scope.launch { rows.scrollTo(rows.maxValue) }
                if (historyOffset > 0) {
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
 * One row of the screen. A tap on it is reported without being consumed, so
 * a long press still selects and a swipe still scrolls: only one finger that
 * stays within touch slop and lifts before a long press counts, and only
 * when nothing else took the gesture.
 */
@Composable
private fun TermRow(row: AnnotatedString, index: Int, style: TextStyle, wrap: Boolean, tap: (Int, Int, String) -> Unit) {
    val onTap by rememberUpdatedState(tap)
    // Read only when tapped, so a new layout does not recompose the row.
    val layout = remember { arrayOfNulls<TextLayoutResult>(1) }
    Text(
        row,
        // Final pass: by then the scroll (Main) and the pinch (Initial) have consumed what they took.
        Modifier.pointerInput(index) {
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Final)
                if (down.isConsumed) return@awaitEachGesture
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Final)
                    val change = event.changes.firstOrNull { it.id == down.id } ?: return@awaitEachGesture
                    if (event.changes.any { it.isConsumed } || event.changes.count { it.pressed } > 1) return@awaitEachGesture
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

/**
 * The character under `position`, or null on an empty row. The layout gives
 * the caret boundary nearest the finger, which is after a glyph tapped on its
 * right half, or the start of the next line when Wrap breaks a row.
 */
private fun charAt(layout: TextLayoutResult, position: Offset): Int? {
    val text = layout.layoutInput.text.text
    if (text.isEmpty()) return null
    var offset = layout.getOffsetForPosition(position).coerceAtMost(text.length - 1)
    val box = layout.getBoundingBox(offset)
    if (offset > 0 && (position.x < box.left || position.y < box.top)) offset--
    // Stepped back into an emoji: its first half names the character.
    if (offset > 0 && Character.isLowSurrogate(text[offset])) offset--
    // Past the end of a short row or wrapped line: nothing is under the finger.
    if (position.x > layout.getBoundingBox(offset).right) return null
    return offset
}

/** The screen as styled text; the cursor is drawn reversed in the theme's cursor color. */
internal fun render(screen: Screen): Frame {
    val colors = screen.colors
    val grid = parseAnsi(screen.ansi, screen.rows, colors.ansi)
    val rows = grid.rows.mapIndexed { index, runs ->
        buildAnnotatedString {
            runs.forEach { run ->
                pushStyle(span(run.style, colors))
                append(run.text)
                pop()
            }
            val cursor = grid.cursor?.takeIf { it.first == index } ?: return@buildAnnotatedString
            // ponytail: one char per column, so a wide glyph earlier in the row shifts the cursor right.
            // Bounded by the grid: the position comes from the computer's escape codes.
            val column = cursor.second.coerceIn(0, maxOf(screen.cols - 1, 0))
            while (length <= column) append(' ')
            addStyle(SpanStyle(color = Color(colors.background), background = Color(colors.cursor)), column, column + 1)
        }
    }
    return Frame(rows, screen.cols, Color(colors.background), screen.revision)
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
