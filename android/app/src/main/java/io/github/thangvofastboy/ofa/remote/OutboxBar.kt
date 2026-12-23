package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/** Discarding one prompt is quick to redo; two or more are worth a confirmation. */
internal fun clearNeedsConfirm(count: Int): Boolean = count >= 2

/**
 * Above the input: how many prompts wait for the computer. While it cannot be
 * reached they only wait; once it answers again the user sends them with a tap,
 * never automatically, because a pane id may now belong to another agent.
 */
@Composable
fun OutboxBar(outbox: Outbox, online: Boolean, retry: () -> Unit = {}, send: () -> Unit) {
    val count = outbox.items.size
    if (count == 0) return
    var confirm by remember { mutableStateOf(false) }
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.outbox_clear)) },
            text = { Text(stringResource(R.string.outbox_clear_body, count)) },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(
                    onClick = { confirm = false; outbox.clear() },
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)),
                ) { Text(stringResource(R.string.outbox_clear_confirm)) }
            },
        )
    }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (online) {
            GlassChip(stringResource(R.string.outbox_send, count), { if (!outbox.busy) send() }, selected = true)
        } else {
            Text(stringResource(R.string.outbox_queued, count), style = MaterialTheme.typography.labelLarge, color = Palette.warn)
            TextButton(onClick = retry) { Text(stringResource(R.string.retry_connection)) }
        }
        // Not while a pass is typing the queue out.
        if (!outbox.busy) GlassIconButton(
            Icons.Default.Close,
            stringResource(R.string.outbox_clear),
            { if (clearNeedsConfirm(count)) confirm = true else outbox.clear() },
            size = 32.dp,
        )
    }
}
