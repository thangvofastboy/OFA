package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import org.json.JSONArray

/** A key or a saved command the phone can send with one tap. */
sealed interface Quick {
    val id: String
    val label: String

    data class Key(override val id: String, override val label: String, val input: Input) : Quick

    /** Typed as a line, then Enter. Built in or added by the user. */
    data class Line(override val id: String, override val label: String, val text: String) : Quick
}

/** Navigation, cursor motion, and terminal editing keys. */
val NAVIGATION_EDIT_KEYS: List<Quick.Key> = listOf(
    Quick.Key("left", "←", Input.Key("left")),
    Quick.Key("up", "↑", Input.Key("up")),
    Quick.Key("down", "↓", Input.Key("down")),
    Quick.Key("right", "→", Input.Key("right")),
    Quick.Key("home", "Home", Input.Key("home")),
    Quick.Key("end", "End", Input.Key("end")),
    Quick.Key("pageup", "PgUp", Input.Key("pageup")),
    Quick.Key("pagedown", "PgDn", Input.Key("pagedown")),
    Quick.Key("esc", "Esc", Input.Key("esc")),
    Quick.Key("tab", "Tab", Input.Key("tab")),
    Quick.Key("backtab", "⇤Tab", Input.Key("backtab")),
    Quick.Key("enter", "⏎", Input.Key("enter")),
    Quick.Key("space", "Space", Input.Text(" ")),
    Quick.Key("backspace", "⌫", Input.Key("backspace")),
    Quick.Key("delete", "Del", Input.Key("delete")),
    Quick.Key("insert", "Ins", Input.Key("insert")),
)

/** Function keys F1 through F12. */
val FUNCTION_KEYS: List<Quick.Key> = (1..12).map { n ->
    Quick.Key("f$n", "F$n", Input.Key("f$n"))
}

/** Control shortcuts sent via `{"key":"char","char":"x","ctrl":true}`. */
val CTRL_KEYS: List<Quick.Key> = listOf(
    Quick.Key("ctrl-c", "^C", Input.Ctrl('c')),
    Quick.Key("ctrl-d", "^D", Input.Ctrl('d')),
    Quick.Key("ctrl-z", "^Z", Input.Ctrl('z')),
    Quick.Key("ctrl-l", "^L", Input.Ctrl('l')),
    Quick.Key("ctrl-a", "^A", Input.Ctrl('a')),
    Quick.Key("ctrl-e", "^E", Input.Ctrl('e')),
    Quick.Key("ctrl-u", "^U", Input.Ctrl('u')),
    Quick.Key("ctrl-k", "^K", Input.Ctrl('k')),
    Quick.Key("ctrl-w", "^W", Input.Ctrl('w')),
    Quick.Key("ctrl-r", "^R", Input.Ctrl('r')),
    Quick.Key("ctrl-o", "^O", Input.Ctrl('o')),
    Quick.Key("ctrl-x", "^X", Input.Ctrl('x')),
    Quick.Key("ctrl-y", "^Y", Input.Ctrl('y')),
    Quick.Key("ctrl-b", "^B", Input.Ctrl('b')),
    Quick.Key("ctrl-p", "^P", Input.Ctrl('p')),
    Quick.Key("ctrl-n", "^N", Input.Ctrl('n')),
    Quick.Key("ctrl-g", "^G", Input.Ctrl('g')),
    Quick.Key("ctrl-t", "^T", Input.Ctrl('t')),
    Quick.Key("ctrl-v", "^V", Input.Ctrl('v')),
)

/** Printable punctuation and shell symbols typed directly into the pane. */
val SYMBOL_KEYS: List<Quick.Key> = listOf(
    Quick.Key("pipe", "|", Input.Text("|")),
    Quick.Key("tilde", "~", Input.Text("~")),
    Quick.Key("slash", "/", Input.Text("/")),
    Quick.Key("backslash", "\\", Input.Text("\\")),
    Quick.Key("dash", "-", Input.Text("-")),
    Quick.Key("underscore", "_", Input.Text("_")),
    Quick.Key("gt", ">", Input.Text(">")),
    Quick.Key("lt", "<", Input.Text("<")),
    Quick.Key("amp", "&", Input.Text("&")),
    Quick.Key("star", "*", Input.Text("*")),
    Quick.Key("question", "?", Input.Text("?")),
    Quick.Key("dollar", "$", Input.Text("$")),
    Quick.Key("bang", "!", Input.Text("!")),
    Quick.Key("backtick", "`", Input.Text("`")),
    Quick.Key("quote", "'", Input.Text("'")),
    Quick.Key("dquote", "\"", Input.Text("\"")),
    Quick.Key("lparen", "(", Input.Text("(")),
    Quick.Key("rparen", ")", Input.Text(")")),
    Quick.Key("lbracket", "[", Input.Text("[")),
    Quick.Key("rbracket", "]", Input.Text("]")),
    Quick.Key("lbrace", "{", Input.Text("{")),
    Quick.Key("rbrace", "}", Input.Text("}")),
    Quick.Key("colon", ":", Input.Text(":")),
    Quick.Key("semi", ";", Input.Text(";")),
    Quick.Key("eq", "=", Input.Text("=")),
    Quick.Key("at", "@", Input.Text("@")),
    Quick.Key("hash", "#", Input.Text("#")),
    Quick.Key("percent", "%", Input.Text("%")),
    Quick.Key("caret", "^", Input.Text("^")),
    Quick.Key("plus", "+", Input.Text("+")),
)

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
    Quick.Key("ctrl-x", "^X", Input.Ctrl('x')),
    Quick.Key("ctrl-o", "^O", Input.Ctrl('o')),
    Quick.Key("ctrl-y", "^Y", Input.Ctrl('y')),
    Quick.Key("ctrl-k", "^K", Input.Ctrl('k')),
    Quick.Line("slash-clear", "/clear", "/clear"),
    Quick.Line("slash-compact", "/compact", "/compact"),
    Quick.Line("slash-status", "/status", "/status"),
    Quick.Line("slash-model", "/model", "/model"),
    Quick.Line("slash-plan", "/plan", "/plan"),
    Quick.Line("slash-cost", "/cost", "/cost"),
    Quick.Line("git-diff", "git diff", "git diff"),
    Quick.Line("git-status", "git status", "git status"),
    Quick.Line("clear", "clear", "clear"),
    Quick.Line("claude", "claude", "claude"),
)

private val ARROW_KEY_IDS = setOf("left", "up", "down", "right")

internal fun isEmphasizedSpecialKey(id: String): Boolean = id in ARROW_KEY_IDS

internal fun specialKeyFontSp(label: String): Int = if (label.length == 1) 20 else 16

internal fun compactStripKeyFontSp(label: String): Int = if (label.length == 1) 16 else 14

/**
 * Compact, borderless special-keys bar opened by holding Send.
 * Keys sit in one scrollable strip separated by subtle `|` dividers; when [onExpandAll]
 * is provided, a pinned action opens the complete categorized keyboard sheet on tap.
 */
@Composable
fun CompactKeysStrip(
    keys: List<Quick>,
    ink: Color,
    muted: Color,
    onClose: () -> Unit,
    onPress: (Quick) -> Unit,
    modifier: Modifier = Modifier,
    onExpandAll: (() -> Unit)? = null,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 4.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onClose, modifier = Modifier.size(36.dp)) {
            Icon(Icons.Default.Close, stringResource(R.string.close), Modifier.size(18.dp), tint = muted)
        }
        Text("|", fontFamily = FontFamily.Monospace, fontSize = 13.sp, color = muted.copy(alpha = 0.35f))
        if (onExpandAll != null) {
            Spacer(Modifier.width(3.dp))
            Box(
                Modifier
                    .size(34.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(Palette.accent.copy(alpha = 0.16f))
                    .border(1.dp, Palette.accent.copy(alpha = 0.35f), RoundedCornerShape(8.dp))
                    .clickable(role = Role.Button, onClick = onExpandAll),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.Rounded.Keyboard,
                    stringResource(R.string.keys_more_action),
                    Modifier.size(18.dp),
                    tint = Palette.accent,
                )
            }
            Spacer(Modifier.width(3.dp))
            Text("|", fontFamily = FontFamily.Monospace, fontSize = 13.sp, color = muted.copy(alpha = 0.35f))
        }
        Row(
            Modifier
                .weight(1f)
                .horizontalScroll(rememberScrollState()),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            keys.forEachIndexed { index, quick ->
                Box(
                    modifier = Modifier
                        .defaultMinSize(minWidth = 34.dp, minHeight = 36.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .clickable(role = Role.Button) { onPress(quick) }
                        .padding(horizontal = 9.dp, vertical = 6.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = quick.label,
                        fontFamily = FontFamily.Monospace,
                        fontSize = compactStripKeyFontSp(quick.label).sp,
                        fontWeight = FontWeight.Bold,
                        color = ink,
                        maxLines = 1,
                    )
                }
                if (index < keys.lastIndex) {
                    Text(
                        text = "|",
                        fontFamily = FontFamily.Monospace,
                        fontSize = 13.sp,
                        color = muted.copy(alpha = 0.35f),
                    )
                }
            }
        }
    }
}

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
        prefs.edit {
            putString("order", JSONArray(keys.map { it.id }).toString())
            putString("custom", JSONArray(custom).toString())
        }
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
 * Complete special-keys & command sheet grouped into Navigation/Editing, Function keys (`F1`–`F12`),
 * Control shortcuts, Special characters, and Quick commands; Arrange lets users reorder or add commands
 * for the compact Send-hold strip.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun KeysSheet(keys: List<Quick>, send: (Quick) -> Unit, change: (List<Quick>) -> Unit, dismiss: () -> Unit) {
    var arranging by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf("") }
    val haptics = LocalHapticFeedback.current
    val commands = remember(keys) { keys.filterIsInstance<Quick.Line>() }

    fun fire(quick: Quick) {
        if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        send(quick)
    }

    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding().verticalScroll(rememberScrollState())) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.keys_title),
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.weight(1f),
                )
                FilterChip(selected = arranging, onClick = { arranging = !arranging }, label = { Text(stringResource(R.string.arrange)) })
            }
            Spacer(Modifier.height(10.dp))
            if (!arranging) {
                SectionLabel(stringResource(R.string.keys_section_nav))
                // Tactile arrow cluster + page motion row on top, followed by editing/control keys.
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    NAVIGATION_EDIT_KEYS.take(8).forEach { key ->
                        SpecialKeyCap(key.label, { fire(key) }, emphasized = isEmphasizedSpecialKey(key.id))
                    }
                }
                Spacer(Modifier.height(10.dp))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    NAVIGATION_EDIT_KEYS.drop(8).forEach { key ->
                        SpecialKeyCap(key.label, { fire(key) })
                    }
                }

                SectionSpacerAndDivider()
                SectionLabel(stringResource(R.string.keys_section_fn))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    FUNCTION_KEYS.forEach { key ->
                        SpecialKeyCap(key.label, { fire(key) })
                    }
                }

                SectionSpacerAndDivider()
                SectionLabel(stringResource(R.string.keys_section_ctrl))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    CTRL_KEYS.forEach { key ->
                        SpecialKeyCap(key.label, { fire(key) })
                    }
                }

                SectionSpacerAndDivider()
                SectionLabel(stringResource(R.string.keys_section_symbols))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    SYMBOL_KEYS.forEach { key ->
                        SpecialKeyCap(key.label, { fire(key) })
                    }
                }

                if (commands.isNotEmpty()) {
                    SectionSpacerAndDivider()
                    SectionLabel(stringResource(R.string.keys_section_commands))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        commands.forEach { cmd ->
                            SpecialKeyCap(cmd.label, { fire(cmd) })
                        }
                    }
                }
            } else {
                keys.forEachIndexed { index, quick ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            quick.label,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.weight(1f),
                        )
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
            Spacer(Modifier.size(18.dp))
        }
    }
}

@Composable
internal fun SpecialKeyCap(label: String, onClick: () -> Unit, emphasized: Boolean = false) {
    val shape = RoundedCornerShape(12.dp)
    val fill = if (emphasized) Palette.accentSoft else Palette.surfaceContainerHigh
    val borderColor = if (emphasized) Palette.accent.copy(alpha = 0.65f) else Palette.outlineVariant
    Box(
        modifier = Modifier
            .defaultMinSize(minWidth = 58.dp, minHeight = 50.dp)
            .clip(shape)
            .background(fill)
            .border(1.2.dp, borderColor, shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            fontFamily = FontFamily.Monospace,
            fontSize = specialKeyFontSp(label).sp,
            fontWeight = FontWeight.Bold,
            color = if (emphasized) Palette.accent else Palette.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun SectionLabel(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        fontWeight = FontWeight.SemiBold,
        color = Palette.text.copy(alpha = 0.85f),
        modifier = Modifier.padding(bottom = 8.dp),
    )
}

@Composable
private fun SectionSpacerAndDivider() {
    Spacer(Modifier.height(10.dp))
    HorizontalDivider(thickness = 0.5.dp, color = Palette.outlineVariant.copy(alpha = 0.6f))
    Spacer(Modifier.height(10.dp))
}

/** This list with the item at `from` moved to `to`, both clamped to the list. */
fun <T> List<T>.moved(from: Int, to: Int): List<T> {
    if (from !in indices) return this
    val list = toMutableList()
    val item = list.removeAt(from)
    list.add(to.coerceIn(0, list.size), item)
    return list
}
