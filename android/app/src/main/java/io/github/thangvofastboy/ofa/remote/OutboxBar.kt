package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/**
 * Above the input: how many prompts wait for the computer. While it cannot be
 * reached they only wait; once it answers again the user sends them with a tap,
 * never automatically, because a pane id may now belong to another agent.
 */
@Composable
fun OutboxBar(outbox: Outbox, online: Boolean, send: () -> Unit) {
    val count = outbox.items.size
    if (count == 0) return
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (online) {
            GlassChip(stringResource(R.string.outbox_send, count), { if (!outbox.busy) send() }, selected = true)
        } else {
            Text(stringResource(R.string.outbox_queued, count), style = MaterialTheme.typography.labelLarge, color = Palette.warn)
        }
        // Not while a pass is typing the queue out.
        if (!outbox.busy) GlassIconButton(Icons.Default.Close, stringResource(R.string.outbox_clear), outbox::clear, size = 32.dp)
    }
}
