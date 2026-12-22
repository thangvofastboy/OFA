package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The window width from which the agents list and the terminal sit side by side. */
const val WIDE_MIN_DP = 840

/** The agents column of the two-pane layout. */
const val WIDE_LIST_DP = 360

/** The narrowest terminal worth showing beside the agents list. */
const val WIDE_TERMINAL_MIN_DP = 420

/** A window whose smallest width reaches this is a tablet's, not a phone's on its side. */
const val TABLET_SMALLEST_DP = 600

/** The widest a list, form or card screen grows; wider windows centre it. */
const val READABLE_MAX_DP = 720

/**
 * Pure choice of layout from the window's width and smallest width, in dp.
 * A tablet splits as soon as both panes fit (a portrait 800dp tablet); a phone on its
 * side keeps the 840dp threshold so its landscape layout does not change.
 */
fun isWide(widthDp: Int, smallestDp: Int): Boolean =
    widthDp >= WIDE_MIN_DP ||
        (smallestDp >= TABLET_SMALLEST_DP && widthDp >= WIDE_LIST_DP + WIDE_TERMINAL_MIN_DP)

/** Follows rotation and window resizing: the activity is not recreated, only recomposed. */
@Composable
fun rememberWide(): Boolean = LocalConfiguration.current.let { isWide(it.screenWidthDp, it.smallestScreenWidthDp) }

/** Centres content and caps its width; a no-op below [READABLE_MAX_DP]. Put it inside a scroll so the gutters scroll too. */
fun Modifier.readableWidth(): Modifier =
    fillMaxWidth().wrapContentWidth(Alignment.CenterHorizontally).widthIn(max = READABLE_MAX_DP.dp).fillMaxWidth()

/** The side margin, in dp, that keeps content of a [widthDp] window at most [READABLE_MAX_DP] wide; never negative. */
fun readableGutter(widthDp: Float): Float = ((widthDp - READABLE_MAX_DP) / 2).coerceAtLeast(0f)

/** The side margin a list screen adds to its own horizontal padding; 0 outside [Readable]. */
val LocalReadableGutter = compositionLocalOf { 0.dp }

/**
 * Gives a list, form or card screen its [LocalReadableGutter]. The screen keeps its scroll
 * container full width and pads it, so a swipe in the margin still scrolls.
 */
@Composable
fun Readable(content: @Composable () -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        CompositionLocalProvider(LocalReadableGutter provides readableGutter(maxWidth.value).dp, content = content)
    }
}

/** [horizontal] plus the readable gutter on both sides, for a list's contentPadding. */
@Composable
fun readablePadding(horizontal: Dp, top: Dp, bottom: Dp): PaddingValues {
    val side = horizontal + LocalReadableGutter.current
    return PaddingValues(start = side, top = top, end = side, bottom = bottom)
}

/** Whether the terminal is on screen: its own tab, or beside the agents when wide. */
fun terminalShown(tab: Int, wide: Boolean): Boolean = tab == TERMINAL_TAB || (wide && tab == AGENTS_TAB)

@Composable
fun SplitPanes(list: @Composable () -> Unit, terminal: @Composable () -> Unit) {
    Row(Modifier.fillMaxSize()) {
        Box(Modifier.width(WIDE_LIST_DP.dp).fillMaxHeight()) { list() }
        Box(Modifier.weight(1f).fillMaxHeight()) { terminal() }
    }
}
