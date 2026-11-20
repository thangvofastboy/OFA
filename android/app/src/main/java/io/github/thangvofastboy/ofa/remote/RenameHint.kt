package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/** Only worth saying while there is a tab to hold and the user has not dismissed it. */
internal fun showRenameHint(seen: Boolean, tabCount: Int): Boolean = !seen && tabCount > 0

/** One line telling that a tab's name can be held to rename it; dismissed for good with a tap. */
@Composable
fun RenameHint(tabCount: Int) {
    if (!showRenameHint(Prefs.renameHintSeen, tabCount)) return
    val context = LocalContext.current
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(
            stringResource(R.string.rename_hint),
            Modifier.weight(1f),
            style = MaterialTheme.typography.bodySmall,
            color = Palette.muted,
        )
        TextButton(onClick = { Prefs.markRenameHintSeen(context) }) { Text(stringResource(R.string.got_it)) }
    }
}
