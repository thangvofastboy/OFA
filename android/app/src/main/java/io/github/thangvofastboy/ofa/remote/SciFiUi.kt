package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Clean Sci-Fi Tactical HUD card: deep surface, subtle border, and an optional
 * thin top accent edge to mark priority or status without visual clutter.
 */
@Composable
fun HudCard(
    modifier: Modifier = Modifier,
    accentEdge: Color? = null,
    onClick: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = RoundedCornerShape(16.dp)
    val showAccent = accentEdge != null && UiPrefs.hudAccents
    val border = if (showAccent && accentEdge != null) BorderStroke(1.dp, accentEdge.copy(alpha = 0.35f)) else Hairline
    Column(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Palette.surfaceContainer)
            .border(border, shape)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier),
    ) {
        if (showAccent && accentEdge != null) {
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(2.dp)
                    .background(
                        Brush.horizontalGradient(
                            listOf(accentEdge.copy(alpha = 0.85f), accentEdge.copy(alpha = 0.15f)),
                        ),
                    ),
            )
        }
        Column(Modifier.padding(UiPrefs.density.cardPadDp.dp), content = content)
    }
}

/** Monospace telemetry gauge with a slim rounded progress bar colored by [Level]. */
@Composable
fun HudMetricBar(
    label: String,
    value: String,
    fraction: Float?,
    level: Level,
    modifier: Modifier = Modifier,
) {
    val tone = when (level) {
        Level.Ok -> Palette.accent
        Level.Warn -> Palette.warn
        Level.Bad -> Palette.bad
    }
    Column(modifier) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                label,
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
                letterSpacing = 0.6.sp,
                modifier = Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                value,
                style = MaterialTheme.typography.labelMedium,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold,
                color = if (level == Level.Ok) Palette.text else tone,
                maxLines = 1,
            )
        }
        Spacer(Modifier.height(5.dp))
        Box(
            Modifier
                .fillMaxWidth()
                .height(5.dp)
                .clip(RoundedCornerShape(50))
                .background(Palette.surfaceContainerHighest),
        ) {
            if (fraction != null) {
                Box(
                    Modifier
                        .fillMaxWidth(fraction.coerceIn(0f, 1f))
                        .fillMaxHeight()
                        .clip(RoundedCornerShape(50))
                        .background(tone),
                )
            }
        }
    }
}

/** Lightweight Compose Canvas sparkline for 0..100 utilization samples. */
@Composable
fun Sparkline(
    samples: List<Float>,
    color: Color,
    modifier: Modifier = Modifier,
) {
    Canvas(
        modifier
            .fillMaxWidth()
            .height(34.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(Palette.surfaceContainerLow),
    ) {
        if (samples.isEmpty()) return@Canvas
        val w = size.width
        val h = size.height
        val padY = 4.dp.toPx()
        val usableH = (h - padY * 2).coerceAtLeast(1f)
        val count = samples.size
        val points = if (count == 1) {
            val y = h - padY - (samples[0].coerceIn(0f, 100f) / 100f) * usableH
            listOf(Offset(0f, y), Offset(w, y))
        } else {
            samples.mapIndexed { idx, value ->
                val x = idx.toFloat() / (count - 1) * w
                val y = h - padY - (value.coerceIn(0f, 100f) / 100f) * usableH
                Offset(x, y)
            }
        }
        val strokePath = Path().apply {
            moveTo(points.first().x, points.first().y)
            for (i in 1 until points.size) lineTo(points[i].x, points[i].y)
        }
        val fillPath = Path().apply {
            addPath(strokePath)
            lineTo(points.last().x, h)
            lineTo(points.first().x, h)
            close()
        }
        drawPath(
            path = fillPath,
            brush = Brush.verticalGradient(listOf(color.copy(alpha = 0.28f), Color.Transparent)),
        )
        drawPath(
            path = strokePath,
            color = color,
            style = Stroke(width = 1.8.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
        drawCircle(color = color, radius = 2.6.dp.toPx(), center = points.last())
    }
}

/** Compact Sci-Fi tactical status pill. */
@Composable
fun StatusPill(
    text: String,
    color: Color,
    modifier: Modifier = Modifier,
    dot: Boolean = false,
) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier
            .clip(shape)
            .background(color.copy(alpha = 0.14f))
            .border(1.dp, color.copy(alpha = 0.34f), shape)
            .padding(horizontal = 8.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (dot) {
            Dot(color)
            Spacer(Modifier.width(5.dp))
        }
        Text(
            text,
            fontSize = 10.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.SemiBold,
            color = color,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Tracked uppercase tactical section divider header. */
@Composable
fun SectionHeader(
    title: String,
    modifier: Modifier = Modifier,
    hue: Color = Palette.accent,
    trailing: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier.fillMaxWidth().padding(horizontal = 2.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier
                .size(width = 3.dp, height = 12.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(hue),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            title.uppercase(),
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.Bold,
            letterSpacing = 1.1.sp,
            color = Palette.muted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.width(10.dp))
        HorizontalDivider(Modifier.weight(1f), color = Palette.outlineVariant)
        trailing?.let {
            Spacer(Modifier.width(8.dp))
            it()
        }
    }
}
