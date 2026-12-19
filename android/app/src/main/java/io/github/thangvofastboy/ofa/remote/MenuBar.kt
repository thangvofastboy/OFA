package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** The keys for moving through an agent's menu, in order; they are looked up in [BUILT_IN]. */
private val NAV_KEY_IDS = listOf("up", "down", "left", "right", "enter", "esc", "tab")

val NAV_KEYS: List<Quick.Key> = NAV_KEY_IDS.mapNotNull { id -> BUILT_IN.firstOrNull { it.id == id } as? Quick.Key }

/** What is drawn: Focus overlays pane-only and Zen without touching the user's own choices. */
fun TermOptions.shown(): TermOptions = if (focus) copy(paneOnly = true, zen = true) else this

/**
 * Folds an edit made on the [shown] options back into the user's [raw] ones. Changing
 * pane-only or Zen by hand while Focus is on turns Focus off first, then applies.
 */
fun applyEdit(raw: TermOptions, shown: TermOptions, next: TermOptions): TermOptions {
    if (next.focus != shown.focus) return raw.copy(focus = next.focus)
    if (!shown.focus) return next
    val edited = next.paneOnly != shown.paneOnly || next.zen != shown.zen
    return next.copy(
        paneOnly = if (next.paneOnly != shown.paneOnly) next.paneOnly else raw.paneOnly,
        zen = if (next.zen != shown.zen) next.zen else raw.zen,
        focus = !edited,
    )
}

/** A compact row of arrow, Enter, Esc and Tab keys above the input; shown only when switched on. */
@Composable
fun NavKeysRow(send: (List<Input>) -> Unit) {
    LazyRow(
        contentPadding = PaddingValues(horizontal = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.padding(top = 6.dp, bottom = 2.dp),
    ) {
        items(NAV_KEYS, key = { it.id }) { key ->
            SpecialKeyCap(key.label, { send(key.inputs()) }, emphasized = isEmphasizedSpecialKey(key.id))
        }
    }
}
