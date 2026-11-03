package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.MutableState
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

// A monospace cell is about 0.6 of the font size wide.
private const val CELL_WIDTH = 0.6f
private const val MIN_SP = 5f
private const val MAX_SP = 28f
private const val PLAIN_SP = 12f
private const val SCROLL_STEP = 10

/** How the terminal is shown, chosen in the header's Actions menu. */
data class TermOptions(
    /** Shrink the font so the whole width fits. */
    val fit: Boolean = true,
    /** Only the focused pane, not the whole tab: far closer to a phone's width. */
    val paneOnly: Boolean = true,
    /** Hold the screen still, so text can be selected and copied. */
    val freeze: Boolean = false,
    /** Hide the header and tabs: only the terminal and the keyboard. */
    val zen: Boolean = false,
)

val TermOptionsSaver = listSaver<TermOptions, Boolean>(
    save = { listOf(it.fit, it.paneOnly, it.freeze, it.zen) },
    restore = { TermOptions(it[0], it[1], it[2], it[3]) },
)

/** The header's Actions menu for the terminal tab. */
@Composable
fun TerminalActions(
    expanded: Boolean,
    view: TermOptions,
    dismiss: () -> Unit,
    change: (TermOptions) -> Unit,
    toBottom: () -> Unit,
    keys: () -> Unit,
    switcher: () -> Unit,
) {
    @Composable
    fun item(label: Int, on: Boolean? = null, act: () -> Unit) {
        DropdownMenuItem(
            text = { Text(stringResource(label)) },
            trailingIcon = { if (on == true) Icon(Icons.Default.Check, null, tint = Palette.accent) },
            onClick = {
                act()
                dismiss()
            },
        )
    }
    DropdownMenu(expanded = expanded, onDismissRequest = dismiss) {
        item(R.string.all_keys, act = keys)
        item(R.string.quick_switch, act = switcher)
        HorizontalDivider()
        item(R.string.fit, view.fit) { change(view.copy(fit = !view.fit)) }
        item(R.string.pane_only, view.paneOnly) { change(view.copy(paneOnly = !view.paneOnly)) }
        item(R.string.freeze, view.freeze) { change(view.copy(freeze = !view.freeze)) }
        item(R.string.zen, view.zen) { change(view.copy(zen = !view.zen)) }
        HorizontalDivider()
        item(R.string.scroll_bottom, act = toBottom)
    }
}

/** The prepared frame, built off the UI thread. */
private data class Frame(val rows: List<AnnotatedString>, val cols: Int, val background: Color)

/**
 * The focused terminal. Its screens come from Home's live feed; this tab only
 * draws them, sends keys, and asks for the secret when the computer wants one.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TerminalTab(
    api: Api,
    secret: MutableState<String?>,
    screen: Screen?,
    refused: ApiError?,
    view: TermOptions,
    keys: List<Quick>,
    leaveZen: () -> Unit,
    say: (String?) -> Unit,
    expired: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val messages = Messages.current()
    val needsUpdate = stringResource(R.string.needs_update)
    val onExpired by rememberUpdatedState(expired)
    val onSay by rememberUpdatedState(say)
    var frame by remember { mutableStateOf<Frame?>(null) }
    var line by rememberSaveable { mutableStateOf("") }
    // Inputs reach the pane in the order typed: one request at a time.
    val inputs = remember { Mutex() }

    // Held still, the screen keeps what is selected; it catches up when released.
    LaunchedEffect(screen, view.freeze) {
        if (view.freeze) return@LaunchedEffect
        screen?.let { frame = withContext(Dispatchers.Default) { render(it) } }
    }

    fun call(act: suspend () -> Unit) {
        scope.launch {
            inputs.withLock {
                try {
                    act()
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: Exception) {
                    when {
                        failure is ApiError && failure.status == 401 -> onExpired()
                        failure is ApiError && failure.status == 404 -> onSay(needsUpdate)
                        else -> onSay(messages.describe(failure))
                    }
                }
            }
        }
    }

    fun send(list: List<Input>) = call { list.forEach { api.type(it, secret.value) } }

    // Above the floating tabs, or above the keyboard when it is open (which covers them).
    val clearance = if (WindowInsets.isImeVisible) 0.dp else LocalBarInset.current
    Column(Modifier.fillMaxSize().padding(bottom = clearance).navigationBarsPadding().imePadding()) {
        when {
            refused?.code == "terminal_secret" -> SecretForm { secret.value = it }
            refused != null -> Column(Modifier.padding(16.dp)) { Banner(refused.message ?: "") }
            else -> Box(Modifier.weight(1f)) {
                TermCanvas(frame, view.fit, Modifier.fillMaxSize())
                // History is the pane's own, on the computer: these ask it to scroll.
                Column(
                    Modifier.align(Alignment.CenterEnd).padding(end = 6.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    FilledTonalIconButton(onClick = { call { api.scroll(SCROLL_STEP, secret.value) } }, modifier = Modifier.size(36.dp)) {
                        Icon(Icons.Default.KeyboardArrowUp, stringResource(R.string.scroll_up))
                    }
                    FilledTonalIconButton(onClick = { call { api.scroll(-SCROLL_STEP, secret.value) } }, modifier = Modifier.size(36.dp)) {
                        Icon(Icons.Default.KeyboardArrowDown, stringResource(R.string.scroll_down))
                    }
                }
                if (view.zen) {
                    FilledTonalIconButton(onClick = leaveZen, modifier = Modifier.align(Alignment.TopEnd).padding(6.dp)) {
                        Icon(Icons.Default.Close, stringResource(R.string.zen_leave))
                    }
                }
                if (view.freeze) {
                    Text(
                        stringResource(R.string.frozen),
                        style = MaterialTheme.typography.labelSmall,
                        color = Palette.canvas,
                        modifier = Modifier.align(Alignment.TopStart).padding(6.dp)
                            .background(Palette.warn, MaterialTheme.shapes.small)
                            .padding(horizontal = 8.dp, vertical = 2.dp),
                    )
                }
            }
        }
        if (refused == null) {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.padding(top = 4.dp),
            ) {
                items(keys, key = { it.id }) { quick ->
                    AssistChip(
                        onClick = { send(quick.inputs()) },
                        label = { Text(quick.label, fontFamily = FontFamily.Monospace) },
                        colors = AssistChipDefaults.assistChipColors(containerColor = Palette.raised),
                    )
                }
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                fun submit() {
                    if (line.isEmpty()) return send(listOf(Input.Key("enter")))
                    send(typing(line, enter = true))
                    line = ""
                }
                // Sent as a whole line once submitted, never per keystroke: a
                // Vietnamese keyboard (Telex, VNI) rewrites the word it is
                // composing, and only the finished text is what the user meant.
                OutlinedTextField(
                    line, { line = it }, Modifier.weight(1f),
                    placeholder = { Text(stringResource(R.string.type_command)) },
                    singleLine = true,
                    textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.None,
                        autoCorrectEnabled = false,
                        imeAction = ImeAction.Send,
                    ),
                    keyboardActions = KeyboardActions(onSend = { submit() }),
                )
                Spacer(Modifier.size(8.dp))
                FilledIconButton(onClick = ::submit, Modifier.size(52.dp)) {
                    Icon(Icons.AutoMirrored.Filled.Send, stringResource(R.string.send))
                }
            }
        }
    }
}

/** The pinch zoom, kept per phone: a factor on the fitted or plain size. */
private fun savedZoom(context: Context) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).getFloat("zoom", 1f)

private fun saveZoom(context: Context, zoom: Float) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).edit().putFloat("zoom", zoom).apply()

/**
 * The screen. Two fingers zoom the font; past the size that fits the width,
 * rows wrap rather than run off the screen, so every character stays in view.
 */
@Composable
private fun TermCanvas(frame: Frame?, fit: Boolean, modifier: Modifier) {
    val context = LocalContext.current
    var zoom by remember { mutableFloatStateOf(savedZoom(context)) }
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .background(frame?.background ?: Color.Black)
            .pointerInput(Unit) {
                // Seen before scrolling and selection, so a pinch is not also a drag.
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    do {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        if (event.changes.count { it.pressed } >= 2) {
                            val factor = event.calculateZoom()
                            if (factor != 1f) {
                                zoom = (zoom * factor).coerceIn(0.4f, 4f)
                                event.changes.forEach { it.consume() }
                            }
                        }
                    } while (event.changes.any { it.pressed })
                    saveZoom(context, zoom)
                }
            }
            .padding(6.dp),
    ) {
        if (frame == null) return@BoxWithConstraints Empty(stringResource(R.string.terminal_waiting))
        val density = LocalDensity.current
        val fitted = with(density) { (maxWidth.toPx() / (frame.cols.coerceAtLeast(1) * CELL_WIDTH)).toSp() }.value
        val base = if (fit) fitted else PLAIN_SP
        val size = (base * zoom).coerceIn(MIN_SP, MAX_SP)
        // Wider than the screen: wrap, so text always fits. A TUI's boxes then
        // break across lines, which is the price of reading it larger.
        val wrap = size > fitted + 0.01f
        val style = remember(size) {
            TextStyle(fontFamily = FontFamily.Monospace, fontSize = size.sp, lineHeight = (size * 1.2f).sp)
        }
        // Long-press selects across rows and offers Copy; hold the screen
        // (Actions) first so a new frame does not drop the selection.
        SelectionContainer {
            Column(Modifier.verticalScroll(rememberScrollState()).then(if (wrap || fit) Modifier else Modifier.horizontalScroll(rememberScrollState()))) {
                frame.rows.forEach { row -> Text(row, style = style, softWrap = wrap, maxLines = if (wrap) Int.MAX_VALUE else 1) }
            }
        }
    }
}

@Composable
private fun SecretForm(unlock: (String) -> Unit) {
    var key by remember { mutableStateOf("") }
    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Banner(stringResource(R.string.secret_help), Icons.Default.Lock)
        OutlinedTextField(
            key, { key = it }, Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.secret)) },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
        )
        Button(onClick = { unlock(key.trim()) }, enabled = key.isNotBlank(), modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.unlock))
        }
    }
}

/** The screen as styled text; the cursor is drawn reversed in the theme's cursor color. */
private fun render(screen: Screen): Frame {
    val colors = screen.colors
    val grid = parseAnsi(screen.ansi, screen.rows, colors.ansi)
    val rows = grid.rows.mapIndexed { index, runs ->
        buildAnnotatedString {
            runs.forEach { run ->
                pushStyle(span(run.style, colors))
                append(run.text)
                pop()
            }
            val cursor = grid.cursor?.takeIf { it.first == index } ?: return@buildAnnotatedString
            // ponytail: one char per column, so a wide glyph earlier in the row shifts the cursor right.
            val column = cursor.second.coerceAtLeast(0)
            while (length <= column) append(' ')
            addStyle(SpanStyle(color = Color(colors.background), background = Color(colors.cursor)), column, column + 1)
        }
    }
    return Frame(rows, screen.cols, Color(colors.background))
}

private fun span(style: Style, colors: TermColors): SpanStyle {
    var fg = style.fg ?: colors.foreground
    var bg = style.bg
    if (style.reversed) {
        val swapped = bg ?: colors.background
        bg = fg
        fg = swapped
    }
    if (style.hidden) fg = bg ?: colors.background
    val ink = Color(fg).let { if (style.dim) it.copy(alpha = 0.6f) else it }
    val lines = listOfNotNull(
        TextDecoration.Underline.takeIf { style.underline },
        TextDecoration.LineThrough.takeIf { style.strike },
    )
    return SpanStyle(
        color = ink,
        background = bg?.let(::Color) ?: Color.Unspecified,
        fontWeight = if (style.bold) FontWeight.Bold else null,
        fontStyle = if (style.italic) FontStyle.Italic else null,
        textDecoration = if (lines.isEmpty()) null else TextDecoration.combine(lines),
    )
}
