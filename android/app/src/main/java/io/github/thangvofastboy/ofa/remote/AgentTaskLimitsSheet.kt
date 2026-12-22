package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

/**
 * Edits a running tree's counts, depth, budget and allowed Claude profiles; never its kinds, which
 * only the computer adds. The phone may widen the profile list (AGENTS.md 2026-12-22): emptying it
 * allows any profile, so that is a raise too.
 * Lowering is sent at once. A raise first lists what grows and asks again (the AGENTS.md exception
 * of 2026-12-22), and is refused here while the root is not running, as the computer refuses it.
 * `was` is the snapshot the sheet opened on, sent back unchanged so the computer can tell whether
 * the limits moved meanwhile.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AgentTaskLimitsSheet(
    was: AgentTaskLimits,
    running: Boolean,
    profiles: List<TaskProfile>,
    busy: Boolean,
    onDismiss: () -> Unit,
    onSave: (AgentTaskLimits) -> Unit,
) {
    var runningText by remember(was) { mutableStateOf(was.maxRunning.toString()) }
    var totalText by remember(was) { mutableStateOf(was.maxTotal.toString()) }
    var depthText by remember(was) { mutableStateOf(was.maxDepth.toString()) }
    var budgetInput by remember(was) { mutableStateOf(budgetField(was.budgetMicroUsd)) }
    var confirming by remember { mutableStateOf(false) }
    val chips = remember(was, profiles) { allowedProfileChips(was.allowedProfiles, profiles) }
    var allowed by remember(was) { mutableStateOf(was.allowedProfiles.toSet()) }
    val parsed = parseLimitsInput(runningText, totalText, depthText, budgetInput, was.allowedKinds, orderedSelection(chips, allowed))
    val raise = parsed != null && limitsRaise(was, parsed)

    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(stringResource(R.string.agent_tasks_edit_limits), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            LimitField(stringResource(R.string.agent_tasks_limit_running), runningText, KeyboardType.Number) { runningText = it }
            LimitField(stringResource(R.string.agent_tasks_limit_total), totalText, KeyboardType.Number) { totalText = it }
            LimitField(stringResource(R.string.agent_tasks_limit_depth), depthText, KeyboardType.Number) { depthText = it }
            LimitField(stringResource(R.string.agent_tasks_limit_budget), budgetInput, KeyboardType.Decimal) { budgetInput = it }
            // Without claude-swap the computer lists no profiles, and every profile control is hidden.
            if (profiles.isNotEmpty()) {
                AllowedProfilesRow(chips, allowed) { name -> allowed = if (name in allowed) allowed - name else allowed + name }
            }
            Text(stringResource(R.string.agent_tasks_err_kinds_on_computer), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
            when {
                parsed == null -> Text(stringResource(R.string.agent_tasks_limits_invalid), style = MaterialTheme.typography.labelSmall, color = Palette.bad)
                raise && !running -> Text(stringResource(R.string.agent_tasks_raise_not_running), style = MaterialTheme.typography.labelSmall, color = Palette.warn)
            }
            Button(
                onClick = { if (raise) confirming = true else parsed?.let(onSave) },
                enabled = parsed != null && parsed != was && (!raise || running) && !busy,
                shape = RoundedCornerShape(14.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.theme.onAccent),
                modifier = Modifier.fillMaxWidth().height(48.dp),
            ) { Text(stringResource(R.string.agent_tasks_limits_save), fontWeight = FontWeight.SemiBold) }
            Spacer(Modifier.height(12.dp))
        }
    }

    if (confirming && parsed != null) {
        val none = stringResource(R.string.agent_tasks_no_budget)
        val budget = { micro: Long? -> micro?.let(::budgetText) ?: none }
        val any = stringResource(R.string.agent_tasks_profile_any)
        val names = { list: List<String> -> list.joinToString(", ").ifEmpty { any } }
        val lines = listOfNotNull(
            Triple(R.string.agent_tasks_limit_running, was.maxRunning.toString(), parsed.maxRunning.toString()).takeIf { parsed.maxRunning != was.maxRunning },
            Triple(R.string.agent_tasks_limit_total, was.maxTotal.toString(), parsed.maxTotal.toString()).takeIf { parsed.maxTotal != was.maxTotal },
            Triple(R.string.agent_tasks_limit_depth, was.maxDepth.toString(), parsed.maxDepth.toString()).takeIf { parsed.maxDepth != was.maxDepth },
            Triple(R.string.agent_tasks_budget, budget(was.budgetMicroUsd), budget(parsed.budgetMicroUsd)).takeIf { parsed.budgetMicroUsd != was.budgetMicroUsd },
            Triple(R.string.agent_tasks_limit_profiles, names(was.allowedProfiles), names(parsed.allowedProfiles)).takeIf { parsed.allowedProfiles != was.allowedProfiles },
        )
        AlertDialog(
            onDismissRequest = { confirming = false },
            title = { Text(stringResource(R.string.agent_tasks_raise_title)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(stringResource(R.string.agent_tasks_raise_body))
                    lines.forEach { (label, from, to) -> Text(stringResource(R.string.agent_tasks_raise_line, stringResource(label), from, to), fontWeight = FontWeight.SemiBold) }
                }
            },
            confirmButton = { TextButton(onClick = { confirming = false; onSave(parsed) }, enabled = !busy) { Text(stringResource(R.string.agent_tasks_raise_confirm)) } },
            dismissButton = { TextButton(onClick = { confirming = false }) { Text(stringResource(R.string.agent_tasks_not_now)) } },
        )
    }
}

@Composable
private fun LimitField(label: String, value: String, type: KeyboardType, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = { onChange(it.take(24)) },
        label = { Text(label) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = type),
        modifier = Modifier.fillMaxWidth(),
    )
}
