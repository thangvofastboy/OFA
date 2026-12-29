package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue

/** The longest tab name the computer takes, in characters: the same bound as OFA's `/api/tabs/rename`. */
const val MAX_TAB_NAME = 64

/** `input` as the name to send: trimmed, or null when OFA would refuse it (empty, a control character, too long). */
fun tabName(input: String): String? {
    val name = input.trim()
    val fits = name.isNotEmpty() &&
        name.none { Character.isISOControl(it) } &&
        name.codePointCount(0, name.length) <= MAX_TAB_NAME
    return name.takeIf { fits }
}

/** The tab `agent` sits in, to rename; null when the computer listed none for it. */
fun tabOf(agent: Agent, tabs: List<Tab>): Tab? =
    tabs.firstOrNull { it.id.isNotEmpty() && it.id == agent.tabId && it.hostId == agent.hostId }

/** `workspace` as the [Tab] the rename dialog edits: its id and host, and its name. */
fun renamable(workspace: Workspace): Tab? = workspace.id?.takeIf { it.isNotEmpty() }?.let { id ->
    Tab(id, id, 0, workspace.label, workspace.status, workspace.focused, workspace.hostId)
}

/** Whether `input`, trimmed, is longer than OFA takes, to say so instead of only refusing it. */
fun tabNameTooLong(input: String): Boolean = input.trim().let { it.codePointCount(0, it.length) > MAX_TAB_NAME }

/**
 * Validates an optional tab name entered when creating a tab.
 * Blank input is valid (`null`, meaning OFA's default tab name); non-blank input follows [tabName].
 */
sealed interface OptionalTabName {
    data class Valid(val name: String?) : OptionalTabName
    data object Invalid : OptionalTabName
}

fun optionalTabName(input: String): OptionalTabName {
    if (input.trim().isEmpty()) return OptionalTabName.Valid(null)
    val checked = tabName(input) ?: return OptionalTabName.Invalid
    return OptionalTabName.Valid(checked)
}

/** Holds the tab being renamed: call the result with a tab to ask for its name; Save passes the checked name to `rename`. */
@Composable
fun rememberTabRenamer(rename: (Tab, String) -> Unit, title: Int = R.string.tab_rename_title): (Tab) -> Unit {
    var renaming by remember { mutableStateOf<Tab?>(null) }
    renaming?.let { tab ->
        TabRenameDialog(tab, title, dismiss = { renaming = null }) { name ->
            renaming = null
            rename(tab, name)
        }
    }
    return { renaming = it }
}

/** The agents along the top of the terminal; holding a chip asks for a new name for its tab. */
@Composable
fun RenamableAgentStrip(
    agents: List<Agent>,
    tabs: List<Tab>,
    open: (Agent) -> Unit,
    rename: (tabId: String, name: String) -> Unit,
) {
    val ask = rememberTabRenamer({ tab, name -> rename(tab.id, name) })
    AgentStrip(
        agents,
        tabs,
        open,
        holdLabel = stringResource(R.string.tab_rename_title),
        hold = { agent -> tabOf(agent, tabs)?.let(ask) },
    )
}

/**
 * Asks for `tab`'s new name, starting from its current one, whole: a name over the limit stays as it is, with
 * Save off and a hint, rather than being cut without being asked.
 */
@Composable
fun TabRenameDialog(tab: Tab, title: Int = R.string.tab_rename_title, dismiss: () -> Unit, save: (String) -> Unit) {
    // Starts with the whole name selected, so typing replaces it.
    var field by remember(tab.id) { mutableStateOf(TextFieldValue(tab.label, TextRange(0, tab.label.length))) }
    val focus = remember { FocusRequester() }
    val text = field.text
    val name = tabName(text)
    val tooLong = tabNameTooLong(text)
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(title)) },
        text = {
            OutlinedTextField(
                field,
                { field = if (it.text.length > MAX_TAB_INPUT) it.copy(text = it.text.clip(MAX_TAB_INPUT)) else it },
                Modifier.fillMaxWidth().focusRequester(focus),
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { name?.let(save) }),
                isError = tooLong,
                supportingText = if (tooLong) {
                    { Text(stringResource(R.string.tab_rename_limit, MAX_TAB_NAME)) }
                } else {
                    null
                },
            )
            // Here, in the dialog's own window and after the field, so the requester is attached;
            // runCatching still spares a crash if it is not, as the keyboard is only a convenience.
            LaunchedEffect(tab.id) { runCatching { focus.requestFocus() } }
        },
        dismissButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = { Button(onClick = { name?.let(save) }, enabled = name != null) { Text(stringResource(R.string.save)) } },
    )
}

/**
 * Asks for an optional name before creating a new tab. Leaving it blank uses OFA's default tab name;
 * entering a valid name sends it along so the tab is named on creation and opened right away.
 */
@Composable
fun NewTabDialog(dismiss: () -> Unit, create: (String?) -> Unit) {
    var field by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    val parsed = optionalTabName(field)
    val tooLong = tabNameTooLong(field)
    val validName = parsed as? OptionalTabName.Valid
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.new_tab_dialog_title)) },
        text = {
            OutlinedTextField(
                field,
                { field = if (it.length > MAX_TAB_INPUT) it.clip(MAX_TAB_INPUT) else it },
                Modifier.fillMaxWidth().focusRequester(focus),
                placeholder = { Text(stringResource(R.string.new_tab_name_hint)) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { validName?.let { create(it.name) } }),
                isError = tooLong,
                supportingText = if (tooLong) {
                    { Text(stringResource(R.string.tab_rename_limit, MAX_TAB_NAME)) }
                } else {
                    null
                },
            )
            LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
        },
        dismissButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = {
            Button(
                onClick = { validName?.let { create(it.name) } },
                enabled = validName != null,
            ) { Text(stringResource(R.string.new_tab_create)) }
        },
    )
}

/** What the field holds at most, so a pasted wall of text cannot swell it; well past [MAX_TAB_NAME] so the hint can show. */
private const val MAX_TAB_INPUT = 256
