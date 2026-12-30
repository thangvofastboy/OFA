package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/** Pairs each row with a key that stays unique when [key] repeats: a lazy list throws on a repeat. */
internal fun <T> withUniqueKeys(rows: List<T>, key: (T) -> Any?): List<Pair<String, T>> {
    val seen = HashMap<String, Int>()
    return rows.map { row ->
        val base = key(row).toString()
        val nth = seen.merge(base, 1, Int::plus)
        "$nth:$base" to row
    }
}

/** The chosen pane while it is still listed, else the first one (empty when none). */
internal fun keepPaneSelection(current: String, panes: List<String>): String =
    if (current in panes) current else panes.firstOrNull().orEmpty()

/** What an empty list says: still loading, or nothing there. */
@Composable
internal fun emptyListText(loading: Boolean): String =
    stringResource(if (loading) R.string.relay_loading else R.string.devices_no_data)

/** A progress bar while a screen loads, and why the computer sent no data. */
@Composable
internal fun LoadStatus(loading: Boolean, note: String?) {
    if (loading) LinearProgressIndicator(Modifier.fillMaxWidth())
    note?.let {
        Text(it, Modifier.padding(horizontal = 16.dp, vertical = 4.dp), style = MaterialTheme.typography.bodySmall, color = Palette.bad)
    }
}
