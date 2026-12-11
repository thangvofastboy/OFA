package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

data class ChartSegment(val label: String, val value: Int, val color: Color)

data class FlowNode(
    val key: String,
    val label: String,
    val count: Int,
    val color: Color,
    val active: Boolean = false,
)

/** Multi-segment tactical donut chart rendered on Compose Canvas with compact legend. */
@Composable
fun ProgressDonutChart(
    segments: List<ChartSegment>,
    centerValue: String,
    centerLabel: String,
    modifier: Modifier = Modifier,
) {
    val sweeps = remember(segments) { donutSweeps(segments.map { it.value }) }
    val trackColor = Palette.surfaceContainerHighest

    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.size(104.dp), contentAlignment = Alignment.Center) {
            Canvas(Modifier.size(96.dp)) {
                val strokeWidth = 11.dp.toPx()
                val pad = strokeWidth / 2f
                val arcSize = Size(size.width - strokeWidth, size.height - strokeWidth)
                val topLeft = Offset(pad, pad)
                drawArc(
                    color = trackColor,
                    startAngle = 0f,
                    sweepAngle = 360f,
                    useCenter = false,
                    topLeft = topLeft,
                    size = arcSize,
                    style = Stroke(width = strokeWidth),
                )
                sweeps.forEachIndexed { idx, seg ->
                    if (seg == null) return@forEachIndexed
                    drawArc(
                        color = segments[idx].color,
                        startAngle = seg.first,
                        sweepAngle = seg.second,
                        useCenter = false,
                        topLeft = topLeft,
                        size = arcSize,
                        style = Stroke(width = strokeWidth, cap = StrokeCap.Round),
                    )
                }
            }
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(
                    centerValue,
                    style = MaterialTheme.typography.titleMedium,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    color = Palette.text,
                    maxLines = 1,
                )
                Text(
                    centerLabel,
                    style = MaterialTheme.typography.labelSmall,
                    fontSize = 9.sp,
                    color = Palette.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            segments.forEach { seg ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Dot(seg.color)
                    Spacer(Modifier.width(8.dp))
                    Text(
                        seg.label,
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.muted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        "${seg.value}",
                        style = MaterialTheme.typography.labelMedium,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.Bold,
                        color = if (seg.value > 0) Palette.text else Palette.muted,
                    )
                }
            }
        }
    }
}

/** Interactive horizontal pipeline flow diagram with directional Canvas connectors. */
@Composable
fun WorkFlowDiagram(
    nodes: List<FlowNode>,
    modifier: Modifier = Modifier,
    selectedKey: String? = null,
    onSelect: ((String) -> Unit)? = null,
) {
    if (nodes.isEmpty()) return
    val inactiveEdge = Palette.outlineVariant
    Row(
        modifier = modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        nodes.forEachIndexed { idx, node ->
            val selected = selectedKey != null && selectedKey == node.key
            val shape = RoundedCornerShape(12.dp)
            val borderStroke = when {
                selected -> BorderStroke(1.5.dp, node.color)
                node.active || node.count > 0 -> BorderStroke(1.dp, node.color.copy(alpha = 0.45f))
                else -> Hairline
            }
            val bg = if (selected) node.color.copy(alpha = 0.16f) else Palette.surfaceContainerLow
            Column(
                modifier = Modifier
                    .widthIn(min = 74.dp)
                    .clip(shape)
                    .background(bg)
                    .border(borderStroke, shape)
                    .then(if (onSelect != null) Modifier.clickable { onSelect(node.key) } else Modifier)
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    "${node.count}",
                    style = MaterialTheme.typography.titleMedium,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    color = if (node.count > 0) node.color else Palette.muted,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    node.label,
                    style = MaterialTheme.typography.labelSmall,
                    fontSize = 10.sp,
                    color = if (selected || node.count > 0) Palette.text else Palette.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (idx < nodes.lastIndex) {
                val next = nodes[idx + 1]
                val lit = node.count > 0 || next.count > 0
                val edgeColor = if (lit) next.color.copy(alpha = 0.78f) else inactiveEdge
                Canvas(Modifier.width(22.dp).height(18.dp)) {
                    val midY = size.height / 2f
                    val endX = size.width - 3.dp.toPx()
                    drawLine(
                        color = edgeColor,
                        start = Offset(2.dp.toPx(), midY),
                        end = Offset(endX, midY),
                        strokeWidth = if (lit) 2.dp.toPx() else 1.2.dp.toPx(),
                        cap = StrokeCap.Round,
                    )
                    val headSize = 4.5.dp.toPx()
                    val arrow = Path().apply {
                        moveTo(endX, midY)
                        lineTo(endX - headSize, midY - headSize * 0.75f)
                        lineTo(endX - headSize, midY + headSize * 0.75f)
                        close()
                    }
                    drawPath(arrow, color = edgeColor)
                }
            }
        }
    }
}

/** Stacked horizontal workload bars per online machine showing agent distribution and CPU load. */
@Composable
fun MachineWorkloadChart(
    loads: List<MachineLoad>,
    onSelectMachine: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val maxAgents = remember(loads) { loads.maxOfOrNull { it.mix.total }?.coerceAtLeast(1) ?: 1 }
        loads.forEach { load ->
            val shape = RoundedCornerShape(10.dp)
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(shape)
                    .background(Palette.surfaceContainerLow)
                    .border(Hairline, shape)
                    .clickable { onSelectMachine(load.origin) }
                    .padding(horizontal = 10.dp, vertical = 8.dp),
            ) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        load.label,
                        style = MaterialTheme.typography.bodySmall,
                        fontWeight = FontWeight.SemiBold,
                        color = Palette.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        "${load.mix.working}/${load.mix.total}",
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        color = if (load.mix.blocked > 0) Palette.bad else Palette.accent,
                    )
                    load.cpu?.let { cpu ->
                        Spacer(Modifier.width(8.dp))
                        StatusPill("${cpu.toInt()}%", if (cpu >= 80.0) Palette.warn else Palette.muted)
                    }
                }
                Spacer(Modifier.height(6.dp))
                Row(
                    Modifier
                        .fillMaxWidth()
                        .height(7.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(Palette.surfaceContainerHighest),
                    horizontalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    val emptyWeight = (maxAgents - load.mix.total).coerceAtLeast(0)
                    listOf(
                        load.mix.working to Palette.good,
                        load.mix.blocked to Palette.bad,
                        load.mix.done to Palette.accent,
                        load.mix.idle to Palette.line,
                    ).filter { it.first > 0 }.forEach { (count, color) ->
                        Box(
                            Modifier
                                .weight(count.toFloat())
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(4.dp))
                                .background(color),
                        )
                    }
                    if (emptyWeight > 0) {
                        Spacer(Modifier.weight(emptyWeight.toFloat()))
                    }
                }
            }
        }
    }
}

/** Compact 4-tier bar chart showing open Linear issues across priorities P0..P3. */
@Composable
fun PriorityBreakdownChart(
    counts: IntArray,
    modifier: Modifier = Modifier,
) {
    val rows = remember(counts) {
        listOf(
            Triple("P0", counts.getOrElse(1) { 0 }, Palette.bad),
            Triple("P1", counts.getOrElse(2) { 0 }, Palette.warn),
            Triple("P2", counts.getOrElse(3) { 0 }, Palette.accent),
            Triple("P3", counts.getOrElse(4) { 0 }, Palette.muted),
        )
    }
    val peak = remember(rows) { rows.maxOfOrNull { it.second }?.coerceAtLeast(1) ?: 1 }
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Text(
            stringResource(R.string.charts_priority_breakdown),
            style = MaterialTheme.typography.labelSmall,
            color = Palette.muted,
            letterSpacing = 0.5.sp,
        )
        rows.forEach { (tag, count, color) ->
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    tag,
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    color = if (count > 0) color else Palette.muted,
                    modifier = Modifier.width(28.dp),
                )
                Box(
                    Modifier
                        .weight(1f)
                        .height(6.dp)
                        .clip(RoundedCornerShape(3.dp))
                        .background(Palette.surfaceContainerHighest),
                ) {
                    if (count > 0) {
                        Box(
                            Modifier
                                .fillMaxWidth((count.toFloat() / peak).coerceIn(0.06f, 1f))
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(3.dp))
                                .background(color),
                        )
                    }
                }
                Spacer(Modifier.width(8.dp))
                Text(
                    "$count",
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    color = if (count > 0) Palette.text else Palette.muted,
                    modifier = Modifier.width(24.dp),
                )
            }
        }
    }
}
