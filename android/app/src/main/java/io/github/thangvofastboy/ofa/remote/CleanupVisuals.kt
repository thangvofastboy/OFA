package io.github.thangvofastboy.ofa.remote

import android.text.format.Formatter
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

private fun groupColor(group: String): Color = when (group) {
    "worktrees" -> Color(0xFF38BDF8)
    "caches" -> Color(0xFFA78BFA)
    "docker" -> Color(0xFF60A5FA)
    "dev_caches" -> Color(0xFF34D399)
    "app_caches" -> Color(0xFFFBBF24)
    "temp_files" -> Color(0xFFF87171)
    "ide_caches" -> Color(0xFFF472B6)
    "logs" -> Color(0xFF2DD4BF)
    else -> Color(0xFF94A3B8)
}

@Composable
internal fun CleanupHeroCard(
    view: CleanupView,
    picked: List<CleanupLine>,
    aiBusy: Boolean,
    aiResult: CleanupAiPick?,
    onAiPick: () -> Unit,
    onClear: () -> Unit,
    onDefaults: () -> Unit,
    onDismissAi: () -> Unit,
) {
    val allTotal = cleanupTotal(view.lines)
    val selectedTotal = cleanupTotal(picked)
    val shares = view.lines
        .groupBy { it.group }
        .mapValues { (_, items) -> items.sumOf { it.size?.bytes ?: 0L } }
        .filterValues { it > 0L }
    val shareSum = shares.values.sum().coerceAtLeast(1L)
    val barGrow by animateFloatAsState(
        targetValue = 1f,
        animationSpec = tween(durationMillis = 420, easing = FastOutSlowInEasing),
        label = "cleanup_bar_grow",
    )

    val cardShape = RoundedCornerShape(16.dp)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(cardShape, tint = Palette.surfaceContainer)
            .padding(14.dp)
            .animateContentSize(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    sizeText(selectedTotal),
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.Bold,
                    color = Palette.text,
                )
                Text(
                    stringResource(R.string.cleanup_reclaimable_summary, sizeText(selectedTotal), sizeText(allTotal)),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                )
            }
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(50))
                    .background(Palette.accentSoft)
                    .padding(horizontal = 10.dp, vertical = 4.dp),
            ) {
                Text(
                    "${picked.size} / ${view.lines.count { it.phone }}",
                    style = MaterialTheme.typography.labelMedium,
                    color = Palette.accent,
                    fontFamily = FontFamily.Monospace,
                )
            }
        }

        if (shares.isNotEmpty()) {
            Canvas(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(8.dp)
                    .clip(RoundedCornerShape(50))
                    .background(Palette.outlineVariant.copy(alpha = 0.4f)),
            ) {
                var x = 0f
                val gap = 2.dp.toPx()
                shares.forEach { (group, bytes) ->
                    val w = (size.width * (bytes.toFloat() / shareSum.toFloat()) * barGrow - gap).coerceAtLeast(2.dp.toPx())
                    if (x < size.width) {
                        drawRect(
                            color = groupColor(group),
                            topLeft = Offset(x, 0f),
                            size = Size(w.coerceAtMost(size.width - x), size.height),
                        )
                    }
                    x += w + gap
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedButton(
                onClick = onAiPick,
                enabled = !aiBusy && view.lines.any { it.phone },
                colors = ButtonDefaults.outlinedButtonColors(
                    containerColor = Palette.accentSoft.copy(alpha = 0.7f),
                    contentColor = Palette.text,
                ),
                border = androidx.compose.foundation.BorderStroke(1.dp, Palette.accent.copy(alpha = 0.7f)),
                modifier = Modifier.weight(1f),
            ) {
                if (aiBusy) SpinningAiIcon() else AiIcon(Modifier)
                Spacer(Modifier.width(6.dp))
                Text(
                    if (aiBusy) stringResource(R.string.cleanup_ai_picking)
                    else stringResource(R.string.cleanup_ai_pick),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            TextButton(onClick = if (picked.isEmpty()) onDefaults else onClear) {
                Text(
                    if (picked.isEmpty()) stringResource(R.string.cleanup_defaults)
                    else stringResource(R.string.cleanup_clear),
                )
            }
        }

        AnimatedVisibility(
            visible = aiResult != null,
            enter = fadeIn() + expandVertically(),
            exit = fadeOut() + shrinkVertically(),
        ) {
            aiResult?.let { result ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(Palette.accentSoft.copy(alpha = 0.55f))
                        .border(1.dp, Palette.accent.copy(alpha = 0.45f), RoundedCornerShape(12.dp))
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.Top,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(50))
                            .background(Palette.accent.copy(alpha = 0.2f))
                            .padding(horizontal = 7.dp, vertical = 2.dp),
                    ) {
                        Text(
                            if (result.source == "claude") stringResource(R.string.cleanup_ai_badge)
                            else stringResource(R.string.cleanup_rules_badge),
                            style = MaterialTheme.typography.labelSmall,
                            color = Palette.accent,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                    Text(
                        result.summary,
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.text,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(onClick = onDismissAi, modifier = Modifier.size(22.dp)) {
                        Icon(Icons.Rounded.Close, stringResource(R.string.close), Modifier.size(14.dp), tint = Palette.muted)
                    }
                }
            }
        }
    }
}

@Composable
private fun AiIcon(modifier: Modifier) {
    Icon(Icons.Rounded.AutoAwesome, contentDescription = null, modifier = modifier.size(16.dp), tint = Palette.accent)
}

/** Composed only while a pick runs: an infinite transition asks for every frame as long as it exists. */
@Composable
private fun SpinningAiIcon() {
    val spin = rememberInfiniteTransition(label = "ai_spin")
    val rotation by spin.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(1100, easing = LinearEasing)),
        label = "ai_rotate",
    )
    AiIcon(Modifier.rotate(rotation))
}

@Composable
internal fun CleanupGroupCard(
    group: String,
    lines: List<CleanupLine>,
    moreCount: Int,
    ticks: CleanupTicks,
    aiPickedIds: Set<Long>,
    expanded: Boolean,
    onToggleExpand: () -> Unit,
    onToggleGroup: () -> Unit,
    onToggleLine: (CleanupLine) -> Unit,
) {
    val eligible = lines.filter { it.phone }
    val selectedInGroup = eligible.count { it.id in ticks.ticked }
    val groupSize = cleanupTotal(lines)
    val allGroupTicked = eligible.isNotEmpty() && selectedInGroup == eligible.size

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(RoundedCornerShape(14.dp), tint = Palette.surfaceContainer, elevation = 3.dp)
            .animateContentSize(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onToggleExpand)
                .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(10.dp)
                    .clip(CircleShape)
                    .background(groupColor(group)),
            )
            if (eligible.isNotEmpty()) {
                Checkbox(
                    checked = allGroupTicked,
                    onCheckedChange = { onToggleGroup() },
                    modifier = Modifier.size(22.dp),
                )
            }
            Text(
                groupLabel(group),
                style = MaterialTheme.typography.titleSmall,
                color = Palette.text,
                modifier = Modifier.weight(1f),
            )
            if (lines.isNotEmpty()) {
                Text(
                    "$selectedInGroup/${lines.size}",
                    style = MaterialTheme.typography.labelSmall,
                    color = Palette.muted,
                    fontFamily = FontFamily.Monospace,
                )
            }
            Text(
                sizeText(groupSize),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
                fontFamily = FontFamily.Monospace,
            )
            Icon(
                if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                contentDescription = null,
                tint = Palette.muted,
                modifier = Modifier.size(20.dp),
            )
        }

        if (expanded) {
            lines.forEach { line ->
                val isTicked = line.id in ticks.ticked
                val rowBg by animateColorAsState(
                    targetValue = if (isTicked) Palette.accentSoft.copy(alpha = 0.35f) else Color.Transparent,
                    animationSpec = tween(180),
                    label = "cleanup_row_bg",
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(rowBg)
                        .let { if (line.phone) it.clickable { onToggleLine(line) } else it }
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (line.phone) {
                        Checkbox(checked = isTicked, onCheckedChange = { onToggleLine(line) }, modifier = Modifier.size(22.dp))
                    } else {
                        Icon(Icons.Default.Lock, null, Modifier.size(18.dp), tint = Palette.muted)
                    }
                    Column(Modifier.weight(1f)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(line.name, style = MaterialTheme.typography.bodyMedium, color = Palette.text, modifier = Modifier.weight(1f, fill = false))
                            if (line.id in aiPickedIds) {
                                Box(Modifier.size(7.dp).clip(CircleShape).background(Palette.accent))
                            }
                        }
                        kindLabel(line.kind)?.let {
                            Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                        if (!line.phone) {
                            Text(stringResource(R.string.cleanup_computer_only), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                    }
                    Text(sizeText(line.size), style = MaterialTheme.typography.bodySmall, color = Palette.muted, fontFamily = FontFamily.Monospace)
                }
            }
            if (moreCount > 0) {
                Text(
                    pluralStringResource(R.plurals.cleanup_more, moreCount, moreCount),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                    modifier = Modifier.padding(start = 42.dp, bottom = 10.dp),
                )
            }
        }
    }
}

@Composable
internal fun ScanningStageCard() {
    val pulse = rememberInfiniteTransition(label = "scan_pulse")
    val ringScale by pulse.animateFloat(0.75f, 1.3f, infiniteRepeatable(tween(1100), RepeatMode.Restart), label = "scan_scale")
    val ringAlpha by pulse.animateFloat(0.6f, 0.05f, infiniteRepeatable(tween(1100), RepeatMode.Restart), label = "scan_alpha")
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(RoundedCornerShape(16.dp), tint = Palette.surfaceContainer)
            .padding(20.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(contentAlignment = Alignment.Center, modifier = Modifier.size(56.dp)) {
            Box(Modifier.size(48.dp).scale(ringScale).alpha(ringAlpha).clip(CircleShape).border(2.dp, Palette.accent, CircleShape))
            Box(Modifier.size(16.dp).clip(CircleShape).background(Palette.accent))
        }
        Text(stringResource(R.string.cleanup_scanning), style = MaterialTheme.typography.titleSmall, color = Palette.text)
        LinearProgressIndicator(Modifier.fillMaxWidth())
    }
}

@Composable
internal fun StartingCountdownCard(startsIn: Int, busy: Boolean, onCancel: () -> Unit) {
    val sweep by animateFloatAsState(
        targetValue = (startsIn.coerceIn(0, 10) / 10f) * 360f,
        animationSpec = tween(durationMillis = 350, easing = LinearEasing),
        label = "countdown_sweep",
    )
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(RoundedCornerShape(16.dp), tint = Palette.surfaceContainer)
            .padding(18.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(contentAlignment = Alignment.Center, modifier = Modifier.size(72.dp)) {
            Canvas(Modifier.size(68.dp)) {
                drawArc(Palette.outlineVariant, 0f, 360f, false, style = Stroke(6.dp.toPx(), cap = StrokeCap.Round))
                drawArc(Palette.bad, -90f, sweep, false, style = Stroke(6.dp.toPx(), cap = StrokeCap.Round))
            }
            Text(stringResource(R.string.cleanup_countdown_seconds, startsIn), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = Palette.bad)
        }
        Text(stringResource(R.string.cleanup_starting, startsIn), style = MaterialTheme.typography.bodyMedium, color = Palette.text)
        OutlinedButton(onClick = onCancel, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.cancel), color = Palette.bad)
        }
    }
}

@Composable
internal fun RunningProgressCard(done: Int, total: Int, command: String?) {
    val fraction by animateFloatAsState(
        targetValue = if (total > 0) done.toFloat() / total.toFloat() else 0f,
        animationSpec = tween(durationMillis = 300, easing = FastOutSlowInEasing),
        label = "remove_progress",
    )
    val pct = (fraction.coerceIn(0f, 1f) * 100f).toInt()
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(RoundedCornerShape(16.dp), tint = Palette.surfaceContainer)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.cleanup_running, done, total), style = MaterialTheme.typography.titleSmall, color = Palette.text, modifier = Modifier.weight(1f))
            Text(stringResource(R.string.cleanup_percent_done, pct), style = MaterialTheme.typography.labelMedium, color = Palette.accent, fontFamily = FontFamily.Monospace)
        }
        LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(50)))
        command?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
                fontFamily = FontFamily.Monospace,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(8.dp))
                    .background(Palette.canvas)
                    .padding(8.dp),
            )
        }
    }
}

@Composable
internal fun CleanupReportCards(report: CleanupReport, onAgain: () -> Unit) {
    val badgeScale by animateFloatAsState(1f, tween(380, easing = FastOutSlowInEasing), label = "done_badge")
    val barScale by animateFloatAsState(1f, tween(450, easing = FastOutSlowInEasing), label = "done_bars")
    val maxBytes = report.freed.maxOfOrNull { it.size?.bytes ?: 0L }?.coerceAtLeast(1L) ?: 1L
    val context = LocalContext.current

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(RoundedCornerShape(16.dp), tint = Palette.surfaceContainer)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier.size(34.dp).scale(badgeScale).clip(CircleShape).background(Palette.good.copy(alpha = 0.2f)),
            ) {
                Icon(Icons.Default.Check, null, Modifier.size(18.dp), tint = Palette.good)
            }
            Text(stringResource(R.string.cleanup_done), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, color = Palette.text)
        }
        report.freed.forEach { freed ->
            val share = ((freed.size?.bytes ?: 0L).toFloat() / maxBytes.toFloat()).coerceIn(0.05f, 1f) * barScale
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(groupLabel(freed.group), style = MaterialTheme.typography.bodyMedium, color = Palette.text, modifier = Modifier.weight(1f))
                    Text(sizeText(freed.size), style = MaterialTheme.typography.bodySmall, color = Palette.muted, fontFamily = FontFamily.Monospace)
                }
                Box(Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(50)).background(Palette.outlineVariant.copy(alpha = 0.35f))) {
                    Box(Modifier.fillMaxWidth(share).height(5.dp).clip(RoundedCornerShape(50)).background(groupColor(freed.group)))
                }
            }
        }
        if (report.unconfirmed.isNotEmpty()) {
            Text(stringResource(R.string.cleanup_unconfirmed).uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted, modifier = Modifier.padding(top = 4.dp))
            report.unconfirmed.forEach { Text("${it.name}: ${it.reason}", style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
            if (report.moreUnconfirmed > 0) {
                Text(pluralStringResource(R.plurals.cleanup_more, report.moreUnconfirmed, report.moreUnconfirmed), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        }
        if (report.skipped.isNotEmpty()) {
            Text(stringResource(R.string.cleanup_skipped).uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted, modifier = Modifier.padding(top = 4.dp))
            report.skipped.forEach { Text("${it.name}: ${it.reason}", style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
            if (report.moreSkipped > 0) {
                Text(pluralStringResource(R.plurals.cleanup_more, report.moreSkipped, report.moreSkipped), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        }
        report.space.forEach { space ->
            val gained = space.after - space.before
            Row(
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(Palette.canvas).padding(10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    stringResource(R.string.cleanup_space, space.mount, Formatter.formatShortFileSize(context, space.before), Formatter.formatShortFileSize(context, space.after)),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                    modifier = Modifier.weight(1f),
                )
                if (gained > 0L) {
                    Text("+${Formatter.formatShortFileSize(context, gained)}", style = MaterialTheme.typography.labelMedium, color = Palette.good, fontFamily = FontFamily.Monospace)
                }
            }
        }
        TextButton(onClick = onAgain) { Text(stringResource(R.string.cleanup_review_again)) }
    }
}

@Composable
internal fun sizeText(size: CleanupSize?): String {
    size ?: return "?"
    val shown = Formatter.formatShortFileSize(LocalContext.current, size.bytes)
    return if (size.exact) shown else "≥ $shown"
}

@Composable
internal fun groupLabel(group: String): String = when (group) {
    "app_caches" -> stringResource(R.string.cleanup_group_app_caches)
    "caches" -> stringResource(R.string.cleanup_group_caches)
    "dev_caches" -> stringResource(R.string.cleanup_group_dev_caches)
    "docker" -> stringResource(R.string.cleanup_group_docker)
    "ide_caches" -> stringResource(R.string.cleanup_group_ide_caches)
    "logs" -> stringResource(R.string.cleanup_group_logs)
    "temp_files" -> stringResource(R.string.cleanup_group_temp_files)
    "worktrees" -> stringResource(R.string.cleanup_group_worktrees)
    else -> group.replace('_', ' ').replaceFirstChar { it.uppercase() }
}

/** A word for kinds whose name alone could mislead; null shows the line's name only. */
@Composable
internal fun kindLabel(kind: String): String? = when (kind) {
    "coredump" -> stringResource(R.string.cleanup_kind_coredump)
    "crash_report" -> stringResource(R.string.cleanup_kind_crash_report)
    "rotated_logs" -> stringResource(R.string.cleanup_kind_rotated_logs)
    "running_container" -> stringResource(R.string.cleanup_kind_running_container)
    "snap_user_data" -> stringResource(R.string.cleanup_kind_snap_user_data)
    "snapd_cache" -> stringResource(R.string.cleanup_kind_snapd_cache)
    "user_log" -> stringResource(R.string.cleanup_kind_user_log)
    else -> null
}
