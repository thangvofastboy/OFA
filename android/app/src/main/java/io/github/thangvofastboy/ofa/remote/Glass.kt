package io.github.thangvofastboy.ofa.remote

import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.BorderStroke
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.DropdownMenu
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * A raised pane of glass: a soft drop shadow, a body lit from above (a
 * lighter top fading into the tint), and a bright rim along the top edge, so
 * it reads as a block standing off the canvas. Every button, chip and bar in
 * the app wears it, so they share one material.
 */
fun Modifier.glass(shape: Shape, tint: Color = Palette.raised, elevation: Dp = 6.dp): Modifier =
    this
        .shadow(
            elevation = elevation.coerceAtMost(8.dp),
            shape = shape,
            ambientColor = Color.Black.copy(alpha = 0.40f),
            spotColor = Color.Black.copy(alpha = 0.25f),
        )
        .clip(shape)
        .background(tint)
        .border(1.dp, Palette.outlineVariant, shape)

/** An expressive pill chip: quick keys, filter tags, actions, switch targets. */
@Composable
fun GlassChip(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    monospace: Boolean = false,
    leading: (@Composable () -> Unit)? = null,
    onLongClick: (() -> Unit)? = null,
    longClickLabel: String? = null,
    hue: FeatureHue? = null,
) {
    val shape = RoundedCornerShape(50)
    val background = if (selected) Palette.accentSoft else Palette.surfaceContainerHigh
    val border = when {
        selected -> BorderStroke(1.dp, Palette.accent.copy(alpha = 0.65f))
        hue != null -> BorderStroke(1.dp, hue.edge(Palette.theme))
        else -> Hairline
    }
    Row(
        modifier
            // Bounded here: in a lazy row the chip gets no width limit, so a long label would never ellipsize.
            .widthIn(max = 240.dp)
            .clip(shape)
            .background(background)
            .border(border, shape)
            .combinedClickable(
                role = Role.Button,
                onClick = onClick,
                onLongClick = onLongClick,
                onLongClickLabel = longClickLabel,
            )
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        leading?.let {
            it()
            Spacer(Modifier.width(6.dp))
        }
        Text(
            label,
            fontSize = 13.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            fontFamily = if (monospace) FontFamily.Monospace else null,
            color = if (selected) Palette.accent else Palette.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** An expressive tonal round button with an icon; `accent` fills it with the theme's accent. */
@Composable
fun GlassIconButton(
    icon: ImageVector,
    description: String?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 40.dp,
    accent: Boolean = false,
    onLongClick: (() -> Unit)? = null,
    hue: FeatureHue? = null,
) {
    val bg = if (accent) Palette.accent else Palette.surfaceContainerHigh
    val iconTint = when {
        accent -> Palette.theme.onAccent
        hue != null -> hue.color
        else -> Palette.text
    }
    // The clickable wraps the 48 dp minimum, so the whole target responds, not only the drawn circle.
    Box(
        modifier.minimumInteractiveComponentSize().clip(CircleShape).combinedClickable(onClick = onClick, onLongClick = onLongClick, role = Role.Button),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .size(size)
                // Shadow before clip, or the clip cuts the shadow away.
                .shadow(if (accent) 8.dp else 2.dp, CircleShape, ambientColor = Color.Black.copy(alpha = 0.3f), spotColor = Color.Black.copy(alpha = 0.2f))
                .clip(CircleShape)
                .background(bg)
                .border(1.dp, if (accent) Color.Transparent else Palette.outlineVariant, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, description, Modifier.size(size * 0.52f), tint = iconTint)
        }
    }
}

/** The SaaS popup look shared by menus, dialogs and sheets: one radius, raised fill, hairline rim. */
object Popup {
    val shape = RoundedCornerShape(16.dp)
    val sheetShape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
    val color get() = Palette.raised
    val sheetColor get() = Palette.card
}

/** A dropdown menu in the [Popup] look. */
@Composable
fun SaasMenu(expanded: Boolean, onDismissRequest: () -> Unit, content: @Composable ColumnScope.() -> Unit) =
    DropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismissRequest,
        shape = Popup.shape,
        containerColor = Popup.color,
        border = Hairline,
        shadowElevation = 8.dp,
        content = content,
    )
