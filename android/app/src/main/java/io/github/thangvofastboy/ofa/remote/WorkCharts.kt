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
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(78.dp), contentAlignment = Alignment.Center) {
            Canvas(Modifier.size(72.dp)) {
                val strokeWidth = 8.dp.toPx()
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
                    style = MaterialTheme.typography.titleSmall,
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

/** Viewport-fitted horizontal pipeline flow diagram with zero overflow. */
@Composable
fun WorkFlowDiagram(
    nodes: List<FlowNode>,
    modifier: Modifier = Modifier,
    selectedKey: String? = null,
    onSelect: ((String) -> Unit)? = null,
) {
    if (nodes.isEmpty()) return
    val inactiveEdge = Palette.outlineVariant
    val arrowPath = remember { Path() }
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        nodes.forEachIndexed { idx, node ->
            val selected = selectedKey != null && selectedKey == node.key
            val shape = RoundedCornerShape(10.dp)
            val borderStroke = when {
                selected -> BorderStroke(1.5.dp, node.color)
                node.active || node.count > 0 -> BorderStroke(1.dp, node.color.copy(alpha = 0.45f))
                else -> Hairline
            }
            val bg = if (selected) node.color.copy(alpha = 0.16f) else Palette.surfaceContainerLow
            Column(
                modifier = Modifier
                    .weight(1f)
                    .clip(shape)
                    .background(bg)
                    .border(borderStroke, shape)
                    .then(if (onSelect != null) Modifier.clickable { onSelect(node.key) } else Modifier)
                    .padding(horizontal = 4.dp, vertical = 6.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    "${node.count}",
                    style = MaterialTheme.typography.titleSmall,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    color = if (node.count > 0) node.color else Palette.muted,
                    maxLines = 1,
                )
                Spacer(Modifier.height(1.dp))
                Text(
                    node.label,
                    style = MaterialTheme.typography.labelSmall,
                    fontSize = 10.sp,
                    color = if (selected || node.count > 0) Palette.text else Palette.muted,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (idx < nodes.lastIndex) {
                val next = nodes[idx + 1]
                val lit = node.count > 0 || next.count > 0
                val edgeColor = if (lit) next.color.copy(alpha = 0.78f) else inactiveEdge
                Canvas(Modifier.width(12.dp).height(14.dp)) {
                    val midY = size.height / 2f
                    val endX = size.width - 1.5.dp.toPx()
                    drawLine(
                        color = edgeColor,
                        start = Offset(1.dp.toPx(), midY),
                        end = Offset(endX, midY),
                        strokeWidth = if (lit) 1.8.dp.toPx() else 1.1.dp.toPx(),
                        cap = StrokeCap.Round,
                    )
                    val headSize = 3.5.dp.toPx()
                    arrowPath.reset()
                    arrowPath.moveTo(endX, midY)
                    arrowPath.lineTo(endX - headSize, midY - headSize * 0.75f)
                    arrowPath.lineTo(endX - headSize, midY + headSize * 0.75f)
                    arrowPath.close()
                    drawPath(arrowPath, color = edgeColor)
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

/** Stacked horizontal ratio bar with inline colored legend dots. */
@Composable
fun SegmentedRatioBar(
    segments: List<ChartSegment>,
    modifier: Modifier = Modifier,
) {
    val total = remember(segments) { segments.sumOf { it.value.coerceAtLeast(0) } }
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(8.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(Palette.surfaceContainerHighest),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            if (total > 0) {
                segments.filter { it.value > 0 }.forEach { seg ->
                    Box(
                        Modifier
                            .weight(seg.value.toFloat())
                            .fillMaxHeight()
                            .clip(RoundedCornerShape(4.dp))
                            .background(seg.color),
                    )
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            segments.forEach { seg ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    Dot(seg.color)
                    Text(
                        "${seg.label}: ${seg.value}",
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        color = if (seg.value > 0) Palette.text else Palette.muted,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

/** Proportional horizontal bar chart of agents grouped by CLI runtime. */
@Composable
fun RuntimeBreakdownChart(
    stats: List<RuntimeStat>,
    modifier: Modifier = Modifier,
) {
    if (stats.isEmpty()) return
    val peak = remember(stats) { stats.maxOf { it.count }.coerceAtLeast(1) }
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        stats.take(6).forEach { stat ->
            val barColor = when {
                stat.blocked > 0 -> Palette.bad
                stat.working > 0 -> Palette.good
                else -> Palette.accent
            }
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stat.label,
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Medium,
                        color = Palette.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    if (stat.working > 0) {
                        StatusPill("${stat.working}", Palette.good)
                        Spacer(Modifier.width(4.dp))
                    }
                    if (stat.blocked > 0) {
                        StatusPill("${stat.blocked}", Palette.bad)
                        Spacer(Modifier.width(4.dp))
                    }
                    Text(
                        "${stat.count}",
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.Bold,
                        color = Palette.muted,
                    )
                }
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(6.dp)
                        .clip(RoundedCornerShape(3.dp))
                        .background(Palette.surfaceContainerHighest),
                ) {
                    Box(
                        Modifier
                            .fillMaxWidth((stat.count.toFloat() / peak).coerceIn(0.06f, 1f))
                            .fillMaxHeight()
                            .clip(RoundedCornerShape(3.dp))
                            .background(barColor),
                    )
                }
            }
        }
    }
}

/** Stacked status bars per workspace showing tabs and active/total agent distribution. */
@Composable
fun WorkspaceActivityChart(
    stats: List<WorkspaceStat>,
    modifier: Modifier = Modifier,
) {
    if (stats.isEmpty()) return
    val peak = remember(stats) { stats.maxOf { it.mix.total }.coerceAtLeast(1) }
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        stats.take(6).forEach { ws ->
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        ws.label,
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Medium,
                        color = Palette.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        "${ws.tabs}t · ${ws.mix.working}/${ws.mix.total}",
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        color = if (ws.mix.blocked > 0) Palette.bad else Palette.muted,
                    )
                }
                Row(
                    Modifier
                        .fillMaxWidth()
                        .height(6.dp)
                        .clip(RoundedCornerShape(3.dp))
                        .background(Palette.surfaceContainerHighest),
                    horizontalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    val emptyWeight = (peak - ws.mix.total).coerceAtLeast(0)
                    listOf(
                        ws.mix.working to Palette.good,
                        ws.mix.blocked to Palette.bad,
                        ws.mix.done to Palette.accent,
                        ws.mix.idle to Palette.line,
                    ).filter { it.first > 0 }.forEach { (count, color) ->
                        Box(
                            Modifier
                                .weight(count.toFloat())
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(3.dp))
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

/** Comparative horizontal bar chart of plan usage quota windows across providers. */
@Composable
fun UsageQuotaChart(
    usage: Usage?,
    modifier: Modifier = Modifier,
) {
    val rows = remember(usage) {
        usage?.providers.orEmpty().flatMap { provider ->
            provider.windows.map { win ->
                val tag = listOfNotNull(provider.name, win.title).joinToString(" · ")
                tag to win.used.coerceIn(0f, 100f)
            }
        }
    }
    if (rows.isEmpty()) return
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        rows.take(8).forEach { (label, used) ->
            val color = when {
                used >= 85f -> Palette.bad
                used >= 60f -> Palette.warn
                else -> Palette.accent
            }
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        label,
                        style = MaterialTheme.typography.labelSmall,
                        color = Palette.muted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        "${used.toInt()}%",
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.Bold,
                        color = color,
                    )
                }
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(6.dp)
                        .clip(RoundedCornerShape(3.dp))
                        .background(Palette.surfaceContainerHighest),
                ) {
                    if (used > 0f) {
                        Box(
                            Modifier
                                .fillMaxWidth((used / 100f).coerceIn(0.03f, 1f))
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(3.dp))
                                .background(color),
                        )
                    }
                }
            }
        }
    }
}
