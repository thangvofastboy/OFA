package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp

/** The window width from which the agents list and the terminal sit side by side. */
const val WIDE_MIN_DP = 840

/** The agents column of the two-pane layout. */
const val WIDE_LIST_DP = 360

/** Pure choice of layout from the window width in dp. */
fun isWide(widthDp: Int): Boolean = widthDp >= WIDE_MIN_DP

/** Follows rotation and window resizing: the activity is not recreated, only recomposed. */
@Composable
fun rememberWide(): Boolean = isWide(LocalConfiguration.current.screenWidthDp)

/** Whether the terminal is on screen: its own tab, or beside the agents when wide. */
fun terminalShown(tab: Int, wide: Boolean): Boolean = tab == TERMINAL_TAB || (wide && tab == AGENTS_TAB)

@Composable
fun SplitPanes(list: @Composable () -> Unit, terminal: @Composable () -> Unit) {
    Row(Modifier.fillMaxSize()) {
        Box(Modifier.width(WIDE_LIST_DP.dp).fillMaxHeight()) { list() }
        Box(Modifier.weight(1f).fillMaxHeight()) { terminal() }
    }
}
