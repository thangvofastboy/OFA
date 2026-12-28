package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

/** Junk process clean up on the computer: its schedule, the Docker line, run now, cancel and what ran. */
@Composable
internal fun JunkCleanupCard(
    junk: CleanupJunk,
    busy: Boolean,
    started: JunkStarted?,
    onInterval: () -> Unit,
    onDockerOff: () -> Unit,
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
            FeatureIcon(Icons.Rounded.Memory, FeatureHue.Cleanup, null, size = 28.dp)
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.junk_title), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold)
        }
        if (!junk.supported) {
            Text(stringResource(R.string.junk_unsupported), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            return@Column
        }
        if (junk.stateFile == "other_version") {
            Text(stringResource(R.string.auto_state_file_other_version), style = MaterialTheme.typography.bodySmall, color = Palette.bad)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.junk_schedule), style = MaterialTheme.typography.bodyMedium)
                Text(junkIntervalText(junk.everyMinutes), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                if (junk.everyMinutes > 0) {
                    JunkScopeLine(junk.consentSchedule)
                    if (junk.termSecs > 0) {
                        Text(stringResource(R.string.junk_term, junk.termSecs.toInt()), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                }
                junk.next?.let { Text(junkNextText(it), style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
            }
            TextButton(onClick = onInterval, enabled = !busy) { Text(stringResource(R.string.auto_change)) }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Lock, null, tint = Palette.muted, modifier = Modifier.size(16.dp))
            Spacer(Modifier.size(6.dp))
            Text(
                stringResource(if (junk.docker) R.string.junk_docker_on else R.string.junk_docker_off),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
                modifier = Modifier.weight(1f),
            )
            if (junk.docker) {
                TextButton(onClick = onDockerOff, enabled = !busy) { Text(stringResource(R.string.junk_docker_turn_off)) }
            }
        }
        junk.lastSkip?.let {
            Text(
                stringResource(R.string.auto_last_skip, autoLocalTime(it.at), skipText(it.reason)),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
            )
        }
        junk.lastFinished?.let {
            Text(stringResource(R.string.junk_last_finished, autoLocalTime(it)), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        val running = junk.running
        if (running != null) {
            val phase = when (running.phase) {
                "sampling" -> stringResource(R.string.junk_phase_sampling)
                "stopping" -> stringResource(R.string.junk_phase_stopping)
                else -> running.phase
            }
            Text(stringResource(R.string.auto_running, phase), style = MaterialTheme.typography.bodyMedium, color = Palette.text)
            OutlinedButton(onClick = { onCancel(running.run) }, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.auto_cancel_run), color = Palette.bad)
            }
        } else {
            Button(onClick = onRunNow, enabled = junkCanRunNow(junk) && !busy, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.auto_run_now))
            }
        }
        started?.let {
            Text(stringResource(R.string.junk_started, it.secondLookSecs), style = MaterialTheme.typography.bodySmall, color = Palette.good)
        }
        if (junk.history.isNotEmpty()) JunkHistoryRows(junk.history)
    }
}

@Composable
private fun JunkScopeLine(state: AutoScopeState) {
    val (text, color) = when (state) {
        AutoScopeState.On -> R.string.auto_state_on to Palette.good
        AutoScopeState.NotConfirmed -> R.string.auto_state_not_confirmed to Palette.bad
        AutoScopeState.Off, AutoScopeState.Unknown -> R.string.auto_state_off to Palette.muted
    }
    Text(stringResource(text), style = MaterialTheme.typography.bodySmall, color = color)
}

@Composable
private fun JunkHistoryRows(history: List<JunkRecord>) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.History, null, tint = Palette.muted, modifier = Modifier.size(16.dp))
            Spacer(Modifier.size(6.dp))
            Text(stringResource(R.string.auto_history), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
        }
        history.forEach { record ->
            val time = autoLocalTime(record.at)
            Text(
                when {
                    record.cancelled -> stringResource(R.string.auto_history_cancelled, time)
                    record.left > 0 -> stringResource(R.string.junk_history_left, time, record.stopped, record.left)
                    else -> stringResource(R.string.junk_history_done, time, record.stopped, sizeText(CleanupSize(record.memory, true)))
                },
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

@Composable
private fun junkIntervalText(minutes: Long): String = when (minutes) {
    0L -> stringResource(R.string.auto_interval_off)
    15L -> stringResource(R.string.junk_interval_15)
    60L -> stringResource(R.string.junk_interval_hourly)
    360L -> stringResource(R.string.junk_interval_6h)
    1_440L -> stringResource(R.string.junk_interval_daily)
    else -> stringResource(R.string.junk_interval_minutes, minutes.toInt())
}

@Composable
private fun junkNextText(next: AutoNext): String = when (next) {
    AutoNext.Off -> stringResource(R.string.auto_next_off)
    AutoNext.Now -> stringResource(R.string.auto_next_now)
    is AutoNext.At -> stringResource(if (next.grace) R.string.auto_next_grace else R.string.auto_next_at, autoLocalTime(next.at))
}

/** Picks how often junk processes are looked for: off or a preset; another interval the computer set stays listed. */
@Composable
internal fun JunkIntervalDialog(current: Long, onPick: (Long) -> Unit, onDismiss: () -> Unit) {
    var choice by remember { mutableLongStateOf(current) }
    val options = if (current in JUNK_PRESETS) JUNK_PRESETS else JUNK_PRESETS + current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.junk_interval_title)) },
        text = {
            Column {
                options.forEach { minutes ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(selected = choice == minutes, role = Role.RadioButton, onClick = { choice = minutes }),
                    ) {
                        RadioButton(selected = choice == minutes, onClick = null)
                        Spacer(Modifier.size(8.dp))
                        Text(junkIntervalText(minutes), modifier = Modifier.padding(vertical = 10.dp))
                    }
                }
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(onClick = { onPick(choice) }, enabled = choice != current) { Text(stringResource(R.string.auto_save)) }
        },
    )
}
