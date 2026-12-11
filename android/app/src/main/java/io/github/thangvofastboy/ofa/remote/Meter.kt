package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp

/** How full a share is, on the computer's status bar scale: amber from 60%, red from 80%. */
fun usageLevel(percent: Float): Level = when {
    percent >= 80f -> Level.Bad
    percent >= 60f -> Level.Warn
    else -> Level.Ok
}

/** A thin bar coloured by [level], `percent` in 0..100. */
@Composable
internal fun Meter(percent: Float, modifier: Modifier = Modifier.fillMaxWidth(), thickness: Int = 6) {
    val color = when (usageLevel(percent)) {
        Level.Bad -> Palette.bad
        Level.Warn -> Palette.warn
        Level.Ok -> Palette.good
    }
    Box(modifier.height(thickness.dp).clip(RoundedCornerShape(50)).background(Palette.surfaceContainerHighest)) {
        Box(Modifier.fillMaxWidth((percent / 100f).coerceIn(0f, 1f)).fillMaxHeight().clip(RoundedCornerShape(50)).background(color))
    }
}
