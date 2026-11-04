package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * A raised pane of glass: a soft drop shadow, a body lit from above (a
 * lighter top fading into the tint), and a bright rim along the top edge, so
 * it reads as a block standing off the canvas. Every button, chip and bar in
 * the app wears it, so they share one material.
 */
fun Modifier.glass(shape: Shape, tint: Color = Palette.raised, elevation: Dp = 8.dp): Modifier =
    this
        .shadow(elevation, shape, ambientColor = Color.Black, spotColor = Color.Black)
        .clip(shape)
        .background(Brush.verticalGradient(listOf(lerp(tint, Color.White, 0.10f), tint, lerp(tint, Color.Black, 0.12f))))
        .border(1.dp, Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.30f), Color.White.copy(alpha = 0.04f))), shape)

/** A pill of glass with a label: quick keys, create actions, switch targets. */
@Composable
fun GlassChip(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    monospace: Boolean = false,
    leading: (@Composable () -> Unit)? = null,
) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier
            .glass(shape, if (selected) lerp(Palette.raised, Palette.accent, 0.45f) else Palette.raised, 4.dp)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        leading?.let {
            it()
            Spacer(Modifier.width(6.dp))
        }
        Text(label, fontSize = 13.sp, fontFamily = if (monospace) FontFamily.Monospace else null, color = Palette.text, maxLines = 1)
    }
}

/** A round glass button with an icon; `accent` fills it with the theme's accent. */
@Composable
fun GlassIconButton(
    icon: ImageVector,
    description: String?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 40.dp,
    accent: Boolean = false,
    onLongClick: (() -> Unit)? = null,
) {
    Box(
        modifier
            .size(size)
            .glass(CircleShape, if (accent) Palette.accent else Palette.raised, if (accent) 10.dp else 6.dp)
            .combinedClickable(onClick = onClick, onLongClick = onLongClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, description, Modifier.size(size * 0.5f), tint = if (accent) Palette.theme.onAccent else Palette.text)
    }
}
