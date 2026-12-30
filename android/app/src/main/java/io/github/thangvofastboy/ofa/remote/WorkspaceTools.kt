package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

private const val MAX_NOTE_BYTES = 16 * 1024

/** Represents `agent` as a [Tab] target so [TabRenameDialog] can be reused for pane rename. */
fun renamablePane(agent: Agent): Tab? = agent.paneId.takeIf { it.isNotEmpty() }?.let { id ->
    Tab(id, id, 0, agent.label, agent.status, agent.focused, agent.hostId)
}

internal fun noteGetArgs(workspaceId: String): List<String>? {
    val id = workspaceId.trim()
    if (id.isEmpty() || id.any { it.isISOControl() }) return null
    return listOf("notes", "get", "--workspace", id)
}

internal fun noteSetArgs(workspaceId: String, text: String): List<String>? {
    val id = workspaceId.trim()
    if (id.isEmpty() || id.any { it.isISOControl() }) return null
    if (text.isBlank()) return null
    if (!noteFits(text)) return null
    return listOf("notes", "set", text, "--workspace", id)
}

/** The computer bounds a note by its UTF-8 bytes, not its characters. */
internal fun noteFits(text: String): Boolean = text.toByteArray(Charsets.UTF_8).size <= MAX_NOTE_BYTES

internal fun noteClearArgs(workspaceId: String): List<String>? {
    val id = workspaceId.trim()
    if (id.isEmpty() || id.any { it.isISOControl() }) return null
    return listOf("notes", "clear", "--workspace", id)
}

internal fun parseWorkspaceNote(reply: Relayed.Ran): String =
    reply.output.optJSONObject("note")?.optString("text")?.takeIf { it != "null" }.orEmpty()

/** Views, edits, and clears the worktree note stored on the computer for [workspace]. */
@Composable
fun WorktreeNotesDialog(
    workspace: Workspace,
    api: Api,
    secret: String?,
    say: (String) -> Unit,
    dismiss: () -> Unit,
) {
    val workspaceId = workspace.id.orEmpty()
    val scope = rememberCoroutineScope()
    var text by remember(workspaceId) { mutableStateOf("") }
    var loading by remember(workspaceId) { mutableStateOf(true) }
    var busy by remember(workspaceId) { mutableStateOf(false) }
    var loaded by remember(workspaceId) { mutableStateOf(false) }
    var errorText by remember(workspaceId) { mutableStateOf<String?>(null) }
    val savedText = stringResource(R.string.notes_saved)
    val clearedText = stringResource(R.string.notes_cleared)
    val loadFailedText = stringResource(R.string.notes_load_failed)

    LaunchedEffect(workspaceId, api.origin, secret) {
        val args = noteGetArgs(workspaceId)
        if (args == null) {
            loading = false
            return@LaunchedEffect
        }
        try {
            when (val reply = runControl(api, args, secret)) {
                is Relayed.Ran -> {
                    text = parseWorkspaceNote(reply)
                    loaded = true
                }
                else -> errorText = relayedNote(reply) ?: loadFailedText
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            errorText = error.message ?: loadFailedText
        } finally {
            loading = false
        }
    }

    fun send(words: List<String>, doneMessage: String) {
        if (busy) return
        busy = true
        errorText = null
        scope.launch {
            try {
                when (val reply = runControl(api, words, secret)) {
                    is Relayed.Ran -> {
                        say(doneMessage)
                        dismiss()
                    }
                    else -> errorText = relayedNote(reply)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                errorText = error.message
            } finally {
                busy = false
            }
        }
    }

    AlertDialog(
        onDismissRequest = { if (!busy) dismiss() },
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.notes_dialog_title, workspace.label)) },
        text = {
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it.take(MAX_NOTE_BYTES) },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = loaded && !busy,
                    isError = !noteFits(text),
                    minLines = 3,
                    maxLines = 8,
                    placeholder = { Text(stringResource(if (loading) R.string.notes_loading else R.string.notes_hint)) },
                )
                if (!noteFits(text)) {
                    Text(stringResource(R.string.notes_too_long), style = MaterialTheme.typography.bodySmall, color = Palette.bad)
                }
                errorText?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.bad)
                }
            }
        },
        dismissButton = {
            TextButton(onClick = dismiss, enabled = !busy) { Text(stringResource(R.string.cancel)) }
        },
        confirmButton = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Button(
                    onClick = {
                        val args = if (text.isBlank()) noteClearArgs(workspaceId) else noteSetArgs(workspaceId, text)
                        val msg = if (text.isBlank()) clearedText else savedText
                        args?.let { send(it, msg) }
                    },
                    enabled = loaded && !busy && noteFits(text),
                ) {
                    Text(stringResource(if (text.isBlank()) R.string.notes_clear else R.string.save))
                }
            }
        },
    )
}
