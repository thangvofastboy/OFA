package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/** What diff scope `ChangesScreen` asks the computer to show. */
enum class ChangesScopeKind { Uncommitted, Against, Commit }

data class ChangesScope(
    val kind: ChangesScopeKind = ChangesScopeKind.Uncommitted,
    val revision: String = "",
)

/** Checks a Git revision entered on the phone before sending it to `/api/changes/scope`. */
internal fun validRevision(input: String): String? {
    if (input.any { it.isISOControl() }) return null
    val trimmed = input.trim()
    if (trimmed.isEmpty() || trimmed.length > 256) return null
    if (trimmed.startsWith('-')) return null
    if (trimmed.any { it.isWhitespace() }) return null
    return trimmed
}

/** Builds `checkpoint restore ID` only for a valid 1..32 digit checkpoint id. */
internal fun checkpointRestoreArgs(id: String): List<String>? {
    val trimmed = id.trim()
    if (trimmed.isEmpty() || trimmed.length > 32 || !trimmed.all { it in '0'..'9' }) return null
    return listOf("checkpoint", "restore", trimmed)
}

/** Builds `lessons edit NUMBER TEXT --repo PATH`. */
internal fun lessonEditArgs(number: Int, text: String, repo: String): List<String>? {
    val trimmedText = text.trim()
    val trimmedRepo = repo.trim()
    if (number < 1 || trimmedText.isEmpty() || trimmedRepo.isEmpty()) return null
    return listOf("lessons", "edit", number.toString(), trimmedText, "--repo", trimmedRepo)
}

/** State machine for actions confirmed on the phone via `/api/control` tickets. */
sealed interface ConfirmStep {
    data object Idle : ConfirmStep
    data class Ask(val words: List<String>, val confirm: Relayed.ConfirmRequired) : ConfirmStep
    data class NeedsReask(val words: List<String>, val reason: String) : ConfirmStep
}

/** Maps a relay reply to the next confirm dialog state and optional toast message. */
internal fun nextConfirmStep(words: List<String>, reply: Relayed): Pair<ConfirmStep, String?> =
    when (reply) {
        is Relayed.ConfirmRequired -> ConfirmStep.Ask(words, reply) to null
        is Relayed.TicketSpent -> ConfirmStep.NeedsReask(words, reply.message) to null
        is Relayed.TargetChanged -> ConfirmStep.NeedsReask(words, reply.message) to null
        is Relayed.Started -> ConfirmStep.Idle to null
        else -> ConfirmStep.Idle to relayedNote(reply)
    }

/** Shows the computer's exact remote-confirm text before resending with the single-use ticket. */
@Composable
fun RemoteConfirmDialog(
    step: ConfirmStep,
    busy: Boolean,
    onConfirm: (ConfirmStep.Ask) -> Unit,
    onReask: (ConfirmStep.NeedsReask) -> Unit,
    onDismiss: () -> Unit,
) {
    when (step) {
        ConfirmStep.Idle -> Unit
        is ConfirmStep.Ask -> AlertDialog(
            onDismissRequest = { if (!busy) onDismiss() },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.remote_confirm_title)) },
            text = {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(step.confirm.text, style = MaterialTheme.typography.bodyMedium, color = Palette.text)
                    Text(
                        stringResource(R.string.remote_confirm_hint, step.confirm.host.ifBlank { "PC" }, step.confirm.expiresIn),
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.muted,
                    )
                }
            },
            dismissButton = {
                TextButton(onClick = onDismiss, enabled = !busy) { Text(stringResource(R.string.cancel)) }
            },
            confirmButton = {
                Button(
                    onClick = { onConfirm(step) },
                    enabled = !busy,
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.bad),
                ) { Text(stringResource(R.string.remote_confirm_yes)) }
            },
        )
        is ConfirmStep.NeedsReask -> AlertDialog(
            onDismissRequest = { if (!busy) onDismiss() },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.remote_confirm_retry_title)) },
            text = {
                Text(step.reason, style = MaterialTheme.typography.bodyMedium, color = Palette.text)
            },
            dismissButton = {
                TextButton(onClick = onDismiss, enabled = !busy) { Text(stringResource(R.string.cancel)) }
            },
            confirmButton = {
                OutlinedButton(onClick = { onReask(step) }, enabled = !busy) {
                    Text(stringResource(R.string.remote_confirm_retry))
                }
            },
        )
    }
}
