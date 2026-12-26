package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.activity.compose.BackHandler
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.text.Normalizer

/** The agent a command is typed into: the focused Claude pane, on the selected computer when it has one. */
fun commandTarget(agents: Agents): Agent? {
    val claude = agents.agents.filter { it.focused && it.kind == "claude" }
    return claude.firstOrNull { it.hostId == agents.selectedHostId } ?: claude.firstOrNull()
}

/** Lower case without Vietnamese marks, so "thu muc" finds "Thư mục". */
private fun plain(text: String): String =
    Normalizer.normalize(text.lowercase().replace('đ', 'd'), Normalizer.Form.NFD).filterNot { Character.getType(it) == Character.NON_SPACING_MARK.toInt() }

/** The rows whose label, section or template holds every word of `query`, in the catalog's order. */
fun matchingRows(rows: List<CommandRow>, query: String): List<CommandRow> {
    val words = plain(query).split(' ').filter(String::isNotEmpty)
    if (words.isEmpty()) return rows
    return rows.filter { row ->
        val haystack = plain("${row.label} ${row.section} ${row.template}")
        words.all { it in haystack }
    }
}

/** Rows in runs of one section each, as the sheet heads them. */
fun commandSections(rows: List<CommandRow>): List<Pair<String, List<CommandRow>>> {
    val sections = mutableListOf<Pair<String, MutableList<CommandRow>>>()
    for (row in rows) {
        val last = sections.lastOrNull()
        if (last != null && last.first == row.section) last.second.add(row) else sections.add(row.section to mutableListOf(row))
    }
    return sections
}

/** What the sheet shows: the list, one row's form, or the confirm of a preview. */
private sealed interface CommandStep {
    data object List : CommandStep
    data class Form(val row: CommandRow, val values: kotlin.collections.List<String>) : CommandStep
    data class Confirm(val row: CommandRow, val values: kotlin.collections.List<String>, val preview: CommandPreview) : CommandStep
}

/**
 * One plugin's commands for the focused Claude pane. A row is previewed by the computer, which renders and
 * checks it; a row that changes or spends something is confirmed here, naming the host, the tab and the exact
 * text, before it is sent. A send is never repeated: a lost answer says to look at the pane instead.
 *
 * `failed` turns a failure into words for the sheet, or null when the phone was signed out.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ClaudeCommandsSheet(
    groupId: String,
    catalog: CommandCatalog?,
    target: Agent?,
    profileNames: List<String>,
    load: suspend () -> Unit,
    preview: suspend (CommandRow, List<String>) -> CommandPreview,
    /** Types the preview; `confirmed` is true only after the user confirmed it here. */
    send: suspend (CommandPreview, Boolean) -> Unit,
    failed: (Exception) -> String?,
    sent: (CommandRow, CommandPreview) -> Unit,
    dismiss: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var step by remember { mutableStateOf<CommandStep>(CommandStep.List) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var query by remember { mutableStateOf("") }
    val group = catalog?.groups?.firstOrNull { it.id == groupId }
    val resources = LocalContext.current.resources

    /** Words for a failure; a send whose answer was lost says the command may be in the pane already. */
    fun describe(failure: Exception, sending: Boolean): String? = when {
        sending && failure is ApiError && failure.code == "partly_typed" -> resources.getString(R.string.claude_cmd_partly_typed)
        sending && commandMayHaveTyped(failure) -> resources.getString(R.string.claude_cmd_maybe_typed)
        failure is ApiError -> commandFailureText(failure)?.let(resources::getString) ?: failed(failure)
        else -> failed(failure)
    }

    // A cached catalog shows at once; a fresh one replaces it when its version differs.
    LaunchedEffect(groupId) {
        try {
            load()
        } catch (failure: CancellationException) {
            throw failure
        } catch (failure: Exception) {
            if (catalog == null) error = describe(failure, sending = false) ?: return@LaunchedEffect dismiss()
        }
    }

    // `busy` is set before the coroutine starts, so a second tap in the same frame finds it set.
    fun ask(row: CommandRow, values: List<String>) {
        if (busy || target == null) return
        busy = true
        error = null
        scope.launch {
            var sending = false
            try {
                val answer = preview(row, values)
                if (confirmationOf(row, answer) == CommandConfirmation.None) {
                    sending = true
                    send(answer, false)
                    sent(row, answer)
                } else {
                    step = CommandStep.Confirm(row, values, answer)
                }
            } catch (failure: CancellationException) {
                throw failure
            } catch (failure: Exception) {
                error = describe(failure, sending) ?: return@launch dismiss()
                if (row.slots.isNotEmpty()) step = CommandStep.Form(row, values)
            } finally {
                busy = false
            }
        }
    }

    fun confirm(confirming: CommandStep.Confirm) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            try {
                send(confirming.preview, true)
                sent(confirming.row, confirming.preview)
            } catch (failure: CancellationException) {
                throw failure
            } catch (failure: Exception) {
                error = describe(failure, sending = true) ?: return@launch dismiss()
                // Back to where the command was chosen; nothing is sent again without the user.
                step = if (confirming.row.slots.isEmpty()) CommandStep.List else CommandStep.Form(confirming.row, confirming.values)
            } finally {
                busy = false
            }
        }
    }

    // Not closed while a preview or send runs, so its outcome (typed, or may already be typed) is always shown.
    val stillBusy by rememberUpdatedState(busy)
    val sheet = rememberModalBottomSheetState(confirmValueChange = { it != SheetValue.Hidden || !stillBusy })
    ModalBottomSheet(
        onDismissRequest = { if (!busy) dismiss() },
        sheetState = sheet,
        containerColor = Popup.sheetColor,
        shape = Popup.sheetShape,
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = false),
    ) {
        BackHandler { if (!busy) dismiss() }
        Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(group?.label ?: groupId, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(
                target?.let { stringResource(R.string.claude_cmd_target, it.label, it.hostLabel ?: it.hostId.orEmpty()) }
                    ?: stringResource(R.string.claude_cmd_no_target),
                style = MaterialTheme.typography.bodySmall,
                color = if (target == null) Palette.warn else Palette.muted,
            )
            error?.let { Text(it, color = Palette.bad, style = MaterialTheme.typography.bodySmall) }
            when (val current = step) {
                CommandStep.List -> {
                    OutlinedTextField(
                        value = query,
                        onValueChange = { query = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text(stringResource(R.string.claude_cmd_search)) },
                        singleLine = true,
                    )
                    when {
                        group == null -> Text(stringResource(R.string.claude_cmd_loading), color = Palette.muted)
                        else -> CommandList(matchingRows(group.rows, query), enabled = target != null && !busy) { row ->
                            if (row.slots.isEmpty()) ask(row, emptyList()) else {
                                error = null
                                step = CommandStep.Form(row, row.slots.map { "" })
                            }
                        }
                    }
                }
                is CommandStep.Form -> CommandForm(
                    row = current.row,
                    initial = current.values,
                    profileNames = profileNames,
                    enabled = target != null && !busy,
                    back = { error = null; step = CommandStep.List },
                    submit = { values -> ask(current.row, values) },
                )
                is CommandStep.Confirm -> CommandConfirm(
                    row = current.row,
                    preview = current.preview,
                    busy = busy,
                    cancel = {
                        step = if (current.row.slots.isEmpty()) CommandStep.List else CommandStep.Form(current.row, current.values)
                    },
                    confirm = { confirm(current) },
                )
            }
        }
    }
}

@Composable
private fun CommandList(rows: List<CommandRow>, enabled: Boolean, pick: (CommandRow) -> Unit) {
    if (rows.isEmpty()) {
        Text(stringResource(R.string.claude_cmd_empty), color = Palette.muted)
        return
    }
    LazyColumn(Modifier.heightIn(max = 520.dp)) {
        // A section can come back after another, so its heading's key carries its run's place.
        commandSections(rows).forEachIndexed { run, (section, inSection) ->
            if (section.isNotEmpty()) item(key = "section_${run}_$section") {
                Text(
                    section.uppercase(),
                    Modifier.padding(top = 10.dp, bottom = 2.dp),
                    style = MaterialTheme.typography.labelMedium,
                    color = Palette.muted,
                )
            }
            items(inSection, key = { it.id }) { row -> CommandRowItem(row, enabled) { pick(row) } }
        }
    }
}

@Composable
private fun CommandRowItem(row: CommandRow, enabled: Boolean, pick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).clickable(enabled = enabled, onClick = pick)
            .padding(horizontal = 6.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(row.label, fontWeight = FontWeight.SemiBold, color = if (enabled) Palette.text else Palette.muted)
            Text(
                row.template,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
                color = Palette.muted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (row.opensInPane) {
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.claude_cmd_opens_in_pane), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        }
        if (row.danger != CommandDanger.None) {
            Spacer(Modifier.size(8.dp))
            Text(
                if (row.danger == CommandDanger.Destructive) "!" else "?",
                fontWeight = FontWeight.Bold,
                color = if (row.danger == CommandDanger.Destructive) Palette.bad else Palette.warn,
            )
        }
    }
}
