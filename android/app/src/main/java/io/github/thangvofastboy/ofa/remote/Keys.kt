package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import org.json.JSONArray

/** A key or a saved command the phone can send with one tap. */
sealed interface Quick {
    val id: String
    val label: String

    data class Key(override val id: String, override val label: String, val input: Input) : Quick

    /** Typed as a line, then Enter. Built in or added by the user. */
    data class Line(override val id: String, override val label: String, val text: String) : Quick
}

/** Every built-in key, in the default order. Ids are saved, so they never change. */
val BUILT_IN: List<Quick> = listOf(
    Quick.Key("esc", "Esc", Input.Key("esc")),
    Quick.Key("tab", "Tab", Input.Key("tab")),
    Quick.Key("ctrl-c", "^C", Input.Ctrl('c')),
    Quick.Key("up", "↑", Input.Key("up")),
    Quick.Key("down", "↓", Input.Key("down")),
    Quick.Key("enter", "⏎", Input.Key("enter")),
    Quick.Key("ctrl-d", "^D", Input.Ctrl('d')),
    Quick.Key("ctrl-z", "^Z", Input.Ctrl('z')),
    Quick.Key("ctrl-l", "^L", Input.Ctrl('l')),
    Quick.Key("ctrl-r", "^R", Input.Ctrl('r')),
    Quick.Key("ctrl-a", "^A", Input.Ctrl('a')),
    Quick.Key("ctrl-e", "^E", Input.Ctrl('e')),
    Quick.Key("ctrl-u", "^U", Input.Ctrl('u')),
    Quick.Key("ctrl-w", "^W", Input.Ctrl('w')),
    Quick.Key("left", "←", Input.Key("left")),
    Quick.Key("right", "→", Input.Key("right")),
    Quick.Key("backspace", "⌫", Input.Key("backspace")),
    Quick.Key("delete", "Del", Input.Key("delete")),
    Quick.Key("backtab", "⇤Tab", Input.Key("backtab")),
    Quick.Key("pageup", "PgUp", Input.Key("pageup")),
    Quick.Key("pagedown", "PgDn", Input.Key("pagedown")),
    Quick.Key("home", "Home", Input.Key("home")),
    Quick.Key("end", "End", Input.Key("end")),
    Quick.Key("pipe", "|", Input.Text("|")),
    Quick.Key("tilde", "~", Input.Text("~")),
    Quick.Key("slash", "/", Input.Text("/")),
    Quick.Key("dash", "-", Input.Text("-")),
    Quick.Line("git-status", "git status", "git status"),
    Quick.Line("clear", "clear", "clear"),
    Quick.Line("claude", "claude", "claude"),
)

/** The user's order of keys, and the commands they added, kept on this phone. */
class KeyStore(context: Context) {
    private val prefs = context.getSharedPreferences("keys", Context.MODE_PRIVATE)

    /** Saved order first; built-ins added since then go at the end. */
    fun load(): List<Quick> {
        val custom = readArray("custom").map { text -> Quick.Line("cmd:$text", text, text) }
        val all = (BUILT_IN + custom).associateBy { it.id }
        val ordered = readArray("order").mapNotNull { all[it] }
        return ordered + (BUILT_IN + custom).filter { it.id !in ordered.map(Quick::id) }
    }

    fun save(keys: List<Quick>) {
        val custom = keys.filterIsInstance<Quick.Line>().filter { it.id.startsWith("cmd:") }.map { it.text }
        prefs.edit()
            .putString("order", JSONArray(keys.map { it.id }).toString())
            .putString("custom", JSONArray(custom).toString())
            .apply()
    }

    private fun readArray(key: String): List<String> {
        val array = runCatching { JSONArray(prefs.getString(key, "[]")) }.getOrElse { JSONArray() }
        return List(array.length()) { array.optString(it) }.filter { it.isNotEmpty() }
    }
}

/** What a tap on `quick` sends. */
fun Quick.inputs(): List<Input> = when (this) {
    is Quick.Key -> listOf(input)
    is Quick.Line -> typing(text, enter = true)
}

/**
 * Every key at once, to send with a tap; in Arrange, reorder them (the bar
 * under the terminal follows the same order) and add or remove commands.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun KeysSheet(keys: List<Quick>, send: (Quick) -> Unit, change: (List<Quick>) -> Unit, dismiss: () -> Unit) {
    var arranging by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf("") }
    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Palette.card) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding().verticalScroll(rememberScrollState())) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.keys_title), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                FilterChip(selected = arranging, onClick = { arranging = !arranging }, label = { Text(stringResource(R.string.arrange)) })
            }
            Spacer(Modifier.size(12.dp))
            if (!arranging) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    keys.forEach { quick ->
                        AssistChip(
                            onClick = { send(quick) },
                            label = { Text(quick.label, fontFamily = FontFamily.Monospace) },
                            colors = AssistChipDefaults.assistChipColors(containerColor = Palette.raised),
                        )
                    }
                }
            } else {
                keys.forEachIndexed { index, quick ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(quick.label, fontFamily = FontFamily.Monospace, modifier = Modifier.weight(1f))
                        IconButton(onClick = { change(keys.moved(index, index - 1)) }, enabled = index > 0) {
                            Icon(Icons.Default.KeyboardArrowUp, stringResource(R.string.move_up))
                        }
                        IconButton(onClick = { change(keys.moved(index, index + 1)) }, enabled = index < keys.lastIndex) {
                            Icon(Icons.Default.KeyboardArrowDown, stringResource(R.string.move_down))
                        }
                        // Only commands the user added can be removed; built-in keys stay.
                        IconButton(onClick = { change(keys - quick) }, enabled = quick.id.startsWith("cmd:")) {
                            Icon(Icons.Default.Delete, stringResource(R.string.remove))
                        }
                    }
                }
                Spacer(Modifier.size(8.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        adding, { adding = it.take(256) }, Modifier.weight(1f),
                        placeholder = { Text(stringResource(R.string.add_command)) },
                        singleLine = true,
                    )
                    IconButton(
                        onClick = {
                            val text = adding.trim()
                            if (text.isNotEmpty() && keys.none { it.id == "cmd:$text" }) {
                                change(keys + Quick.Line("cmd:$text", text, text))
                            }
                            adding = ""
                        },
                    ) { Icon(Icons.Default.Add, stringResource(R.string.add_command)) }
                }
            }
            Spacer(Modifier.size(16.dp))
        }
    }
}

/** This list with the item at `from` moved to `to`, both clamped to the list. */
fun <T> List<T>.moved(from: Int, to: Int): List<T> {
    if (from !in indices) return this
    val list = toMutableList()
    val item = list.removeAt(from)
    list.add(to.coerceIn(0, list.size), item)
    return list
}
