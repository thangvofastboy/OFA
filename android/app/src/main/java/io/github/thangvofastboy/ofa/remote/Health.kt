package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject
import kotlin.math.roundToInt

/**
 * How long the card waits between asks, while it is shown and the app is in front: first under the
 * computer's 10 s keep-alive, so the connection is reused, then longer while asks keep failing.
 */
internal val HEALTH_STEPS_MS = longArrayOf(8_000, 30_000, 60_000)
private const val CLEANUP_SENT_MS = 6_000L
private const val CRITICAL = 90.0
private const val GIB = 1024.0 * 1024 * 1024

/** The computer's load as `GET /api/health` reports it; every part may be missing. */
data class Health(
    val cpu: Double?,
    val memoryUsed: Long?,
    val memoryTotal: Long?,
    val diskPercent: Double?,
    val warn: Warn = Warn(),
    val cores: Int? = null,
    val load: List<Double>? = null,
    val uptimeSec: Long? = null,
    val diskAvailable: Long? = null,
    val diskTotal: Long? = null,
) {
    val memoryPercent: Double?
        get() = if (memoryUsed != null && memoryTotal != null && memoryTotal > 0) memoryUsed * 100.0 / memoryTotal else null
}

/** The percentages from which each reading turns to a warning: the computer's own. */
data class Warn(val cpu: Double = 75.0, val memory: Double = 80.0, val disk: Double = 80.0)

enum class Level { Ok, Warn, Bad }

enum class Gauge { Cpu, Ram, Disk }

/** One reading as shown: its text, and how worrying it is. */
data class Part(val gauge: Gauge, val value: String, val level: Level)

/** Past `warn` a reading is a warning; from 90 % it is critical, as on the computer. */
fun level(percent: Double?, warn: Double): Level = when {
    percent == null -> Level.Ok
    percent >= CRITICAL -> Level.Bad
    percent >= warn -> Level.Warn
    else -> Level.Ok
}

/** Whole GB, or one decimal below 10 GB where a whole number says little. */
fun gigabytes(bytes: Long): String {
    val gb = bytes / GIB
    if (gb >= 10) return gb.roundToInt().toString()
    val tenths = (gb * 10).roundToInt()
    return if (tenths % 10 == 0) (tenths / 10).toString() else "${tenths / 10}.${tenths % 10}"
}

/** Compact human-readable uptime such as `4d 2h`, `3h 15m`, `12m`, or `<1m`. */
fun formatUptime(seconds: Long): String {
    if (seconds < 60) return "<1m"
    val minutes = seconds / 60
    val hours = minutes / 60
    val days = hours / 24
    return when {
        days > 0 -> "${days}d ${hours % 24}h"
        hours > 0 -> "${hours}h ${minutes % 60}m"
        else -> "${minutes}m"
    }
}

/** The readings to show, in order; one the computer could not give is left out. */
fun parts(health: Health): List<Part> = buildList {
    health.cpu?.let { add(Part(Gauge.Cpu, "${it.roundToInt()}%", level(it, health.warn.cpu))) }
    val used = health.memoryUsed
    val total = health.memoryTotal
    if (used != null && total != null && total > 0) {
        add(Part(Gauge.Ram, "${gigabytes(used)}/${gigabytes(total)} GB", level(health.memoryPercent, health.warn.memory)))
    }
    health.diskPercent?.let { add(Part(Gauge.Disk, "${it.roundToInt()}%", level(it, health.warn.disk))) }
}

internal fun JSONObject.toHealth(): Health {
    val memory = optJSONObject("memory")
    val disk = optJSONObject("disk")
    val warn = optJSONObject("warn")
    val fallback = Warn()
    val loadArray = optJSONArray("load")
    val load = if (loadArray != null) {
        (0 until minOf(loadArray.length(), 3))
            .mapNotNull { idx -> loadArray.optDouble(idx).takeUnless(Double::isNaN) }
            .takeIf { it.isNotEmpty() }
    } else null
    val cores = if (isNull("cores") || !has("cores")) null else optInt("cores").takeIf { it > 0 }
    return Health(
        cpu = double("cpu"),
        memoryUsed = memory?.long("used"),
        memoryTotal = memory?.long("total"),
        diskPercent = disk?.double("percent"),
        warn = Warn(
            cpu = warn?.double("cpu") ?: fallback.cpu,
            memory = warn?.double("memory") ?: fallback.memory,
            disk = warn?.double("disk") ?: fallback.disk,
        ),
        cores = cores,
        load = load,
        uptimeSec = long("uptime")?.takeIf { it >= 0 },
        diskAvailable = disk?.long("available"),
        diskTotal = disk?.long("total"),
    )
}

internal const val MAX_HEALTH_HISTORY = 24

data class HealthHistory(
    val cpu: List<Float> = emptyList(),
    val ram: List<Float> = emptyList(),
    val disk: List<Float> = emptyList(),
) {
    fun append(health: Health): HealthHistory {
        fun push(list: List<Float>, next: Double?): List<Float> {
            val v = next?.toFloat()?.coerceIn(0f, 100f) ?: return list
            val grown = list + v
            return if (grown.size > MAX_HEALTH_HISTORY) grown.drop(grown.size - MAX_HEALTH_HISTORY) else grown
        }
        return HealthHistory(
            cpu = push(cpu, health.cpu),
            ram = push(ram, health.memoryPercent),
            disk = push(disk, health.diskPercent),
        )
    }
}

internal fun isDiskHigh(health: Health): Boolean = level(health.diskPercent, health.warn.disk) != Level.Ok

internal fun isSystemOverloaded(health: Health): Boolean =
    level(health.cpu, health.warn.cpu) == Level.Bad || level(health.memoryPercent, health.warn.memory) == Level.Bad

/** The last reading, and whether the latest ask failed since it was taken. */
data class HealthReading(
    val health: Health,
    val stale: Boolean,
    val history: HealthHistory = HealthHistory(),
)

/** What one ask came to. */
internal sealed interface HealthAnswer {
    class Reading(val health: Health) : HealthAnswer

    /** An older OFA, with no such route: not worth asking again. */
    data object Missing : HealthAnswer

    data object Failed : HealthAnswer
}

internal suspend fun askHealth(api: Api): HealthAnswer = try {
    HealthAnswer.Reading(api.health())
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (error: ApiError) {
    if (error.status == 404) HealthAnswer.Missing else HealthAnswer.Failed
} catch (_: Exception) {
    HealthAnswer.Failed
}

/**
 * The computer's load, asked every [HEALTH_STEPS_MS] step while the caller is shown
 * and the app is in front, and not at all with the setting off. Null until the
 * first answer, after a 404 from an older OFA, and with the setting off. A
 * failed ask keeps the last reading but marks it stale, so it never looks current.
 */
@Composable
fun rememberHealth(api: Api, online: Boolean = true): HealthReading? {
    val enabled = Prefs.showHealth
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var health by remember(api) { mutableStateOf<HealthReading?>(null) }
    // `online` coming back starts over: asked at once, at the first step.
    LaunchedEffect(api, enabled, lifecycle, online) {
        if (!enabled) {
            health = null
            return@LaunchedEffect
        }
        var missing = false
        var failures = 0
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (!missing) {
                when (val answer = askHealth(api)) {
                    is HealthAnswer.Reading -> {
                        val nextHistory = (health?.history ?: HealthHistory()).append(answer.health)
                        health = HealthReading(answer.health, stale = false, history = nextHistory)
                        failures = 0
                    }
                    HealthAnswer.Missing -> {
                        missing = true
                        health = null
                    }
                    HealthAnswer.Failed -> {
                        health = health?.copy(stale = true)
                        failures++
                    }
                }
                // Offline, the live feed already says so: ask as if every ask failed.
                if (!missing) delay(pollWait(HEALTH_STEPS_MS, if (online) failures else failures + 1))
            }
        }
    }
    return health.takeIf { enabled }
}

/** Where a "Clean up" request from the phone stands. */
enum class CleanupState { Idle, Sending, Sent, Already, Off, Refused, Missing, Failed }

/** The "Clean up…" button of the health card: shown only when the computer's overview allows it. */
class CleanupAsk(val state: CleanupState, val ask: () -> Unit)

/** What the computer's answer to the ask means for the button: `error` is null when it opened the drawer. */
internal fun cleanupOutcome(error: Throwable?): CleanupState = when {
    error == null -> CleanupState.Sent
    error is ApiError && error.code == "cleanup_disabled" -> CleanupState.Off
    error is ApiError && error.status == 429 -> CleanupState.Already
    error is ApiError && error.status == 404 -> CleanupState.Missing
    error is ApiError && error.status == 409 -> CleanupState.Refused
    else -> CleanupState.Failed
}

/**
 * The request to open the computer's Clean up drawer, or null while the computer does not allow it.
 * It asks once at a time; the computer's own drawer asks the person there before anything is removed.
 */
@Composable
fun rememberCleanupAsk(api: Api, allowed: Boolean): CleanupAsk? {
    val scope = rememberCoroutineScope()
    var state by remember(api) { mutableStateOf(CleanupState.Idle) }
    LaunchedEffect(state) {
        if (state == CleanupState.Idle || state == CleanupState.Sending) return@LaunchedEffect
        delay(CLEANUP_SENT_MS)
        state = CleanupState.Idle
    }
    if (!allowed) return null
    return CleanupAsk(state) {
        if (state != CleanupState.Sending) {
            state = CleanupState.Sending
            scope.launch {
                state = try {
                    api.askCleanup()
                    cleanupOutcome(null)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    cleanupOutcome(error)
                }
            }
        }
    }
}

/** A mark beside a reading that is not Ok, so the level does not rest on colour alone. */
internal fun levelMark(level: Level): String = when (level) {
    Level.Ok -> ""
    Level.Warn -> " !"
    Level.Bad -> " !!"
}

@Composable
fun HealthCard(
    reading: HealthReading,
    offline: Boolean,
    cleanup: CleanupAsk? = null,
    onOpenCleanup: (() -> Unit)? = null,
) {
    val health = reading.health
    val stale = reading.stale || offline
    val readings = parts(health)
    if (readings.isEmpty()) return
    val separator = SpanStyle(color = Palette.muted)
    val spoken = ArrayList<String>()
    val high = stringResource(R.string.health_level_warn)
    val critical = stringResource(R.string.health_level_bad)
    val text = buildAnnotatedString {
        readings.forEachIndexed { index, part ->
            if (index > 0) withStyle(separator) { append(" · ") }
            val label = when (part.gauge) {
                Gauge.Cpu -> stringResource(R.string.health_cpu)
                Gauge.Ram -> stringResource(R.string.health_ram)
                Gauge.Disk -> stringResource(R.string.health_disk)
            }
            withStyle(SpanStyle(color = Palette.muted)) { append("$label ") }
            val color = when (part.level) {
                Level.Ok -> Palette.text
                Level.Warn -> Palette.warn
                Level.Bad -> Palette.bad
            }
            withStyle(SpanStyle(color = color, fontWeight = FontWeight.SemiBold)) { append(part.value + levelMark(part.level)) }
            spoken += "$label ${part.value}" + when (part.level) {
                Level.Ok -> ""
                Level.Warn -> " ($high)"
                Level.Bad -> " ($critical)"
            }
        }
    }
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = Palette.surfaceContainer),
        border = Hairline,
    ) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 12.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Rounded.Memory, null, Modifier.padding(end = 10.dp).size(20.dp).alpha(if (stale) 0.5f else 1f), tint = FeatureHue.Monitor.color)
                Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f).semantics { contentDescription = spoken.joinToString(", ") })
                if (stale) Text(stringResource(R.string.health_stale), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
            }
            if (reading.history.cpu.size >= 2 || reading.history.ram.size >= 2) {
                Spacer(Modifier.height(8.dp))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (reading.history.cpu.size >= 2) {
                        SparklineTile(
                            label = stringResource(R.string.health_cpu),
                            values = reading.history.cpu,
                            color = Palette.accent,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    if (reading.history.ram.size >= 2) {
                        SparklineTile(
                            label = stringResource(R.string.health_ram),
                            values = reading.history.ram,
                            color = Palette.good,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
            val diskHigh = isDiskHigh(health)
            val overloaded = isSystemOverloaded(health)
            if (!offline && (diskHigh || overloaded)) {
                Spacer(Modifier.height(8.dp))
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        Icons.Rounded.Warning,
                        null,
                        Modifier.size(16.dp),
                        tint = if (overloaded || level(health.diskPercent, health.warn.disk) == Level.Bad) Palette.bad else Palette.warn,
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        stringResource(if (diskHigh) R.string.health_alert_disk else R.string.health_alert_overload),
                        style = MaterialTheme.typography.labelSmall,
                        color = Palette.warn,
                        modifier = Modifier.weight(1f),
                    )
                    if (onOpenCleanup != null && diskHigh) {
                        TextButton(onClick = onOpenCleanup) {
                            Text(stringResource(R.string.health_alert_cleanup), color = Palette.accent)
                        }
                    }
                }
            }
            if (cleanup != null && !offline) CleanupRow(cleanup)
        }
    }
}

@Composable
private fun SparklineTile(label: String, values: List<Float>, color: Color, modifier: Modifier = Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        Spacer(Modifier.width(6.dp))
        Canvas(Modifier.weight(1f).height(20.dp)) {
            if (values.size < 2 || size.width <= 0f || size.height <= 0f) return@Canvas
            val min = values.min().coerceAtMost(0f)
            val max = values.max().coerceAtLeast(100f)
            val span = (max - min).coerceAtLeast(1f)
            val stepX = size.width / (values.size - 1)
            val path = Path()
            values.forEachIndexed { index, v ->
                val x = index * stepX
                val y = size.height - ((v - min) / span) * (size.height - 2f) - 1f
                if (index == 0) path.moveTo(x, y) else path.lineTo(x, y)
            }
            drawPath(path, color = color, style = Stroke(width = 3f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

@Composable
private fun CleanupRow(cleanup: CleanupAsk) {
    val message = when (cleanup.state) {
        CleanupState.Sent -> R.string.cleanup_sent
        CleanupState.Already -> R.string.cleanup_already
        CleanupState.Off -> R.string.cleanup_off
        CleanupState.Refused -> R.string.cleanup_refused
        CleanupState.Missing -> R.string.needs_update
        CleanupState.Failed -> R.string.cleanup_failed
        CleanupState.Idle, CleanupState.Sending -> null
    }
    Spacer(Modifier.height(6.dp))
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        message?.let {
            Text(stringResource(it), style = MaterialTheme.typography.bodySmall, color = if (cleanup.state == CleanupState.Sent || cleanup.state == CleanupState.Already) Palette.good else Palette.muted, modifier = Modifier.weight(1f))
        } ?: Spacer(Modifier.weight(1f))
        TextButton(onClick = cleanup.ask, enabled = cleanup.state != CleanupState.Sending) {
            Text(stringResource(R.string.cleanup_ask), color = Palette.accent)
        }
    }
}
