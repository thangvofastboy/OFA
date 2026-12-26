package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

/** Each slot's value as the computer would type it, or the first slot's problem by index. */
fun checkForm(row: CommandRow, values: List<String>): Result<List<String>> = runCatching {
    row.slots.mapIndexed { index, slot ->
        checkSlot(slot, values.getOrElse(index) { "" }).getOrElse { throw FormRefused(index, (it as SlotRefused).problem) }
    }
}

class FormRefused(val index: Int, val problem: SlotProblem) : Exception(problem.name)

/** One row's slots, checked here before the computer renders and checks them again. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun CommandForm(
    row: CommandRow,
    initial: List<String>,
    profileNames: List<String>,
    enabled: Boolean,
    back: () -> Unit,
    submit: (List<String>) -> Unit,
) {
    val values = remember(row.id) { mutableStateListOf(*initial.toTypedArray()) }
    var refused by remember(row.id) { mutableStateOf<FormRefused?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(row.label, fontWeight = FontWeight.SemiBold)
        Text(row.template, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        if (row.opensInPane) {
            Text(stringResource(R.string.claude_cmd_opens_in_pane_long), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        row.slots.forEachIndexed { index, slot ->
            val problem = refused?.takeIf { it.index == index }?.problem
            val set = { value: String -> values[index] = value; refused = null }
            when (slot) {
                is CommandSlot.Choice -> FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    slot.options.forEach { option ->
                        FilterChip(selected = values[index] == option, onClick = { set(option) }, label = { Text(option) })
                    }
                }
                is CommandSlot.Number -> NumberField(slot, values[index], set)
                else -> {
                    OutlinedTextField(
                        value = values[index],
                        onValueChange = set,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text(slot.name) },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.bodyMedium.copy(
                            fontFamily = if (slot is CommandSlot.Prose) FontFamily.Default else FontFamily.Monospace,
                        ),
                    )
                    if (slot is CommandSlot.ProfileName && profileNames.isNotEmpty()) {
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            profileNames.forEach { name ->
                                FilterChip(selected = values[index] == name, onClick = { set(name) }, label = { Text(name) })
                            }
                        }
                    }
                    if (slot is CommandSlot.Custom) {
                        Text(stringResource(R.string.claude_cmd_custom_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                }
            }
            problem?.let { Text(stringResource(it.text), color = Palette.bad, style = MaterialTheme.typography.bodySmall) }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton(onClick = back) { Text(stringResource(R.string.claude_cmd_back)) }
            Spacer(Modifier.size(8.dp))
            Button(enabled = enabled, onClick = {
                checkForm(row, values).fold(onSuccess = submit, onFailure = { refused = it as? FormRefused })
            }) { Text(stringResource(R.string.claude_cmd_continue)) }
        }
    }
}

@Composable
private fun NumberField(slot: CommandSlot.Number, value: String, set: (String) -> Unit) {
    val current = value.toIntOrNull()
    Row(verticalAlignment = Alignment.CenterVertically) {
        TextButton(onClick = { set(((current ?: slot.min) - 1).coerceIn(slot.min, slot.max).toString()) }) { Text("−") }
        OutlinedTextField(
            value = value,
            onValueChange = { typed -> set(typed.filter { it in '0'..'9' }.take(9)) },
            modifier = Modifier.weight(1f),
            label = { Text("${slot.name} (${slot.min}–${slot.max})") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        )
        TextButton(onClick = { set(((current ?: (slot.min - 1)) + 1).coerceIn(slot.min, slot.max).toString()) }) { Text("+") }
    }
}

/**
 * The confirm of a previewed command: the host, the tab and the exact text the computer will type, red when it
 * removes or replaces something or is a Custom command, with what a typed command can catch on its way in.
 */
@Composable
internal fun CommandConfirm(row: CommandRow, preview: CommandPreview, busy: Boolean, cancel: () -> Unit, confirm: () -> Unit) {
    val red = confirmationOf(row, preview) == CommandConfirmation.Red
    val accent = if (red) Palette.bad else Palette.accent
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.claude_cmd_confirm_title), fontWeight = FontWeight.SemiBold)
        Text(stringResource(R.string.claude_cmd_confirm_place, preview.host, preview.tab), style = MaterialTheme.typography.bodySmall)
        Text(
            preview.text,
            Modifier.fillMaxWidth().border(1.dp, accent, RoundedCornerShape(8.dp)).padding(10.dp),
            fontFamily = FontFamily.Monospace,
            color = if (red) Palette.bad else Palette.text,
        )
        if (red) Text(stringResource(R.string.claude_cmd_confirm_destructive), color = Palette.bad, style = MaterialTheme.typography.bodySmall)
        if (row.opensInPane) Text(stringResource(R.string.claude_cmd_opens_in_pane_long), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
        Text(stringResource(R.string.claude_cmd_confirm_draft), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
        Text(stringResource(R.string.claude_cmd_confirm_recheck), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton(onClick = cancel, enabled = !busy) { Text(stringResource(R.string.cancel)) }
            Spacer(Modifier.size(8.dp))
            Button(
                onClick = confirm,
                enabled = !busy,
                colors = if (red) ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)) else ButtonDefaults.buttonColors(),
            ) { Text(stringResource(R.string.claude_cmd_type_it)) }
        }
    }
}
