package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** `at`, the computer's UTC time, in this phone's zone and style; as sent when it does not parse. */
internal fun autoLocalTime(at: String, zone: ZoneId = ZoneId.systemDefault()): String =
    runCatching {
        DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT).withZone(zone).format(Instant.parse(at))
    }.getOrDefault(at)

/** Automatic clean up on the computer: what is on, what ran, run now and cancel. */
@Composable
internal fun AutoCleanupCard(
    auto: CleanupAuto,
    busy: Boolean,
    started: AutoStarted?,
    onAfterScan: (Boolean) -> Unit,
    onInterval: () -> Unit,
    onRunNow: () -> Unit,
    onCancel: (Long) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .glass(RoundedCornerShape(16.dp), tint = Palette.surfaceContainer)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            FeatureIcon(Icons.Rounded.Schedule, FeatureHue.Cleanup, null, size = 28.dp)
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.auto_title), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold)
        }
        if (auto.stateOtherVersion) {
            Text(stringResource(R.string.auto_state_file_other_version), style = MaterialTheme.typography.bodySmall, color = Palette.bad)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.auto_after_scan), style = MaterialTheme.typography.bodyMedium)
                ScopeLine(auto.consentAfterScan)
            }
            Switch(checked = auto.afterScan, onCheckedChange = onAfterScan, enabled = !busy)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.auto_schedule), style = MaterialTheme.typography.bodyMedium)
                Text(intervalText(AutoInterval.of(auto.everyHours)), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                if (auto.everyHours > 0) ScopeLine(auto.consentSchedule)
                if (auto.everyHours > 0 && auto.delaySecs > 0) {
                    Text(stringResource(R.string.auto_schedule_delay, auto.delaySecs.toInt()), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                }
                auto.next?.let { Text(nextText(it), style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
            }
            TextButton(onClick = onInterval, enabled = !busy) { Text(stringResource(R.string.auto_change)) }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Lock, null, tint = Palette.muted, modifier = Modifier.size(16.dp))
            Spacer(Modifier.size(6.dp))
            val state = stringResource(if (auto.ssh) R.string.auto_state_on else R.string.auto_state_off)
            Text(stringResource(R.string.auto_ssh_note, state), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        auto.lastSkip?.let {
            Text(
                stringResource(R.string.auto_last_skip, autoLocalTime(it.at), skipText(it.reason)),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
            )
        }
        val running = auto.running
        if (running != null) {
            RunningLine(running, busy) { onCancel(running.run) }
        } else {
            Button(onClick = onRunNow, enabled = autoCanRunNow(auto) && !busy, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.auto_run_now))
            }
            if (auto.maxGib > 0) {
                Text(stringResource(R.string.auto_run_cap, auto.maxGib.toInt()), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        }
        started?.let {
            Text(
                if (it.afterScanAndPick) stringResource(R.string.auto_started_after_pick, it.startsIn)
                else stringResource(R.string.auto_started, it.startsIn),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.good,
            )
        }
        if (auto.history.isNotEmpty()) HistoryRows(auto.history)
    }
}

@Composable
private fun ScopeLine(state: AutoScopeState) {
    val (text, color) = when (state) {
        AutoScopeState.On -> R.string.auto_state_on to Palette.good
        AutoScopeState.NotConfirmed -> R.string.auto_state_not_confirmed to Palette.bad
        AutoScopeState.Off, AutoScopeState.Unknown -> R.string.auto_state_off to Palette.muted
    }
    Text(stringResource(text), style = MaterialTheme.typography.bodySmall, color = color)
}

@Composable
private fun RunningLine(running: AutoRunning, busy: Boolean, onCancel: () -> Unit) {
    val phase = when (running.phase) {
        "scanning" -> stringResource(R.string.auto_phase_scanning)
        "countdown" -> stringResource(R.string.auto_phase_countdown)
        "removing" -> stringResource(R.string.auto_phase_removing)
        "worktrees" -> stringResource(R.string.auto_phase_worktrees)
        else -> running.phase
    }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(stringResource(R.string.auto_running, phase), style = MaterialTheme.typography.bodyMedium, color = Palette.text)
        running.countdownLeft?.let {
            Text(stringResource(R.string.auto_running_countdown, it.toInt()), style = MaterialTheme.typography.bodySmall, color = Palette.bad)
        }
        OutlinedButton(onClick = onCancel, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.auto_cancel_run), color = Palette.bad)
        }
    }
}

@Composable
private fun HistoryRows(history: List<AutoRecord>) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.History, null, tint = Palette.muted, modifier = Modifier.size(16.dp))
            Spacer(Modifier.size(6.dp))
            Text(stringResource(R.string.auto_history), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
        }
        history.forEach { record ->
            val time = autoLocalTime(record.at)
            Text(
                if (record.cancelled) stringResource(R.string.auto_history_cancelled, time)
                else stringResource(R.string.auto_history_done, time, record.removed, sizeText(CleanupSize(record.freed, true))),
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

@Composable
private fun intervalText(interval: AutoInterval): String = when (interval) {
    AutoInterval.Off -> stringResource(R.string.auto_interval_off)
    AutoInterval.Daily -> stringResource(R.string.auto_interval_daily)
    AutoInterval.ThreeDays -> stringResource(R.string.auto_interval_3days)
    AutoInterval.Weekly -> stringResource(R.string.auto_interval_weekly)
    is AutoInterval.Custom -> stringResource(R.string.auto_interval_hours, interval.hours.toInt())
}

@Composable
private fun nextText(next: AutoNext): String = when (next) {
    AutoNext.Off -> stringResource(R.string.auto_next_off)
    AutoNext.Now -> stringResource(R.string.auto_next_now)
    is AutoNext.At -> stringResource(if (next.grace) R.string.auto_next_grace else R.string.auto_next_at, autoLocalTime(next.at))
}

@Composable
internal fun skipText(reason: String): String = when (reason) {
    "busy" -> stringResource(R.string.auto_err_busy)
    "countdown" -> stringResource(R.string.auto_err_countdown)
    "drawer_open" -> stringResource(R.string.auto_err_drawer_open)
    "no_local_peer" -> stringResource(R.string.auto_err_not_local)
    "not_confirmed" -> stringResource(R.string.auto_err_not_confirmed)
    "on_battery" -> stringResource(R.string.auto_skip_on_battery)
    "other_process" -> stringResource(R.string.auto_err_other_process)
    "runs_as_root" -> stringResource(R.string.junk_err_root)
    "unsupported" -> stringResource(R.string.junk_err_unsupported)
    else -> reason
}

/** Picks how often the schedule runs: off, a preset, or custom hours the computer accepts. */
@Composable
internal fun AutoIntervalDialog(current: Long, onPick: (Long) -> Unit, onDismiss: () -> Unit) {
    val now = AutoInterval.of(current)
    var choice by remember { mutableStateOf(now) }
    var typed by remember { mutableStateOf(if (now is AutoInterval.Custom) now.hours.toString() else "") }
    val custom = choice is AutoInterval.Custom
    val hours = if (custom) autoCustomHours(typed) else choice.hours
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.auto_interval_title)) },
        text = {
            Column {
                (AutoInterval.presets + AutoInterval.Custom(0)).forEach { option ->
                    val selected = if (option is AutoInterval.Custom) custom else choice == option
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(selected = selected, role = Role.RadioButton, onClick = { choice = option }),
                    ) {
                        RadioButton(selected = selected, onClick = null)
                        Spacer(Modifier.size(8.dp))
                        Text(
                            if (option is AutoInterval.Custom) stringResource(R.string.auto_interval_custom) else intervalText(option),
                            modifier = Modifier.padding(vertical = 10.dp),
                        )
                    }
                }
                if (custom) {
                    OutlinedTextField(
                        value = typed,
                        onValueChange = { typed = it.filter(Char::isDigit).take(4) },
                        label = { Text(stringResource(R.string.auto_interval_custom_hint)) },
                        isError = typed.isNotEmpty() && hours == null,
                        supportingText = if (typed.isNotEmpty() && hours == null) {
                            { Text(stringResource(R.string.auto_interval_invalid)) }
                        } else {
                            null
                        },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(onClick = { hours?.let(onPick) }, enabled = hours != null && hours != current) {
                Text(stringResource(R.string.auto_save))
            }
        },
    )
}

/** The computer's own words for what turning a scope on may delete, and the button that sends its nonce back. */
@Composable
internal fun AutoConfirmDialog(
    confirm: AutoConfirm,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    onExpired: () -> Unit,
    doesTitle: Int = R.string.auto_confirm_deletes,
    neverTitle: Int = R.string.auto_confirm_never,
) {
    // The computer forgets the nonce after `expires_in`: close then, rather than send a stale one.
    var left by remember(confirm) { mutableIntStateOf(confirm.expiresIn) }
    val expired by rememberUpdatedState(onExpired)
    LaunchedEffect(confirm) {
        if (confirm.expiresIn <= 0) return@LaunchedEffect
        while (left > 0) {
            delay(1_000)
            left -= 1
        }
        expired()
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(confirm.title.ifBlank { stringResource(R.string.auto_confirm_title) }) },
        text = {
            Column(
                Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (confirm.deletes.isNotEmpty()) {
                    Text(stringResource(doesTitle), fontWeight = FontWeight.Bold)
                    confirm.deletes.forEach { Text("\u2022 $it", style = MaterialTheme.typography.bodyMedium) }
                }
                if (confirm.never.isNotEmpty()) {
                    Text(stringResource(neverTitle), fontWeight = FontWeight.Bold, color = Palette.good)
                    confirm.never.forEach { Text("\u2022 $it", style = MaterialTheme.typography.bodyMedium) }
                }
                if (confirm.expiresIn > 0) {
                    Text(stringResource(R.string.auto_confirm_expires, left), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(
                onClick = onConfirm,
                colors = ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)),
            ) { Text(stringResource(R.string.auto_confirm_turn_on)) }
        },
    )
}

/** Before a run now: what it may delete, and that its countdown can be cancelled. */
@Composable
internal fun AutoRunNowDialog(maxGib: Long, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.auto_run_confirm_title)) },
        text = { Text(stringResource(R.string.auto_run_confirm_text, maxGib.toInt())) },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(
                onClick = onConfirm,
                colors = ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)),
            ) { Text(stringResource(R.string.auto_run_now)) }
        },
    )
}
