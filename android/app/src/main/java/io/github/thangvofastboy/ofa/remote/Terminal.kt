package io.github.thangvofastboy.ofa.remote

import androidx.compose.material.icons.rounded.Add
import kotlinx.coroutines.CoroutineScope
import androidx.core.content.edit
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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.material.icons.rounded.CenterFocusStrong
import androidx.compose.material.icons.rounded.FitScreen
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.PauseCircle
import androidx.compose.material.icons.rounded.SelfImprovement
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.VerticalAlignBottom
import androidx.compose.material.icons.rounded.VerticalAlignTop
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.input.ImeAction
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Bitmap
import android.speech.RecognizerIntent
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bookmarks
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.PhotoCamera
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.SupportAgent
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.IconButton
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.runtime.snapshotFlow
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.VisualTransformation
import androidx.core.graphics.scale
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.vector.ImageVector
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
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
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
private const val SWIPE_BATCH_MS = 60L
private const val FOLLOW_SLACK_PX = 24
// The server's limit per request, which also reaches the top of a long history.
private const val MAX_HISTORY = 5_000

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
    /** Hide the agent's own input box; the phone's input replaces it. */
    val hideInput: Boolean = true,
    /** Show the find bar over the terminal. */
    val find: Boolean = false,
)

val TermOptionsSaver = listSaver<TermOptions, Boolean>(
    save = { listOf(it.fit, it.paneOnly, it.freeze, it.zen, it.hideInput, it.find) },
    restore = { TermOptions(it[0], it[1], it[2], it[3], it.getOrElse(4) { true }, it.getOrElse(5) { false }) },
)

/** The header's Actions menu for the terminal tab. */
@Composable
fun TerminalActions(
    expanded: Boolean,
    view: TermOptions,
    dismiss: () -> Unit,
    change: (TermOptions) -> Unit,
    toBottom: () -> Unit,
    toTop: () -> Unit,
    keys: () -> Unit,
    switcher: () -> Unit,
) {
    @Composable
    fun item(label: Int, icon: ImageVector, on: Boolean? = null, act: () -> Unit) {
        DropdownMenuItem(
            text = { Text(stringResource(label)) },
            leadingIcon = { Icon(icon, null, tint = Palette.muted) },
            trailingIcon = { if (on == true) Icon(Icons.Default.Check, null, tint = Palette.accent) },
            onClick = {
                act()
                dismiss()
            },
        )
    }
    DropdownMenu(expanded = expanded, onDismissRequest = dismiss) {
        item(R.string.all_keys, Icons.Rounded.Keyboard, act = keys)
        item(R.string.quick_switch, Icons.Rounded.SwapHoriz, act = switcher)
        item(R.string.find, Icons.Rounded.Search, view.find) { change(view.copy(find = !view.find)) }
        HorizontalDivider()
        item(R.string.fit, Icons.Rounded.FitScreen, view.fit) { change(view.copy(fit = !view.fit)) }
        item(R.string.pane_only, Icons.Rounded.CenterFocusStrong, view.paneOnly) { change(view.copy(paneOnly = !view.paneOnly)) }
        item(R.string.freeze, Icons.Rounded.PauseCircle, view.freeze) { change(view.copy(freeze = !view.freeze)) }
        item(R.string.zen, Icons.Rounded.SelfImprovement, view.zen) { change(view.copy(zen = !view.zen)) }
        item(R.string.hide_input, Icons.Rounded.VisibilityOff, view.hideInput) { change(view.copy(hideInput = !view.hideInput)) }
        HorizontalDivider()
        item(R.string.scroll_top, Icons.Rounded.VerticalAlignTop, act = toTop)
        item(R.string.scroll_bottom, Icons.Rounded.VerticalAlignBottom, act = toBottom)
    }
}

/** Where `query` appears in `text`, ignoring case; nothing for an empty query. */
fun findAll(text: String, query: String): List<IntRange> {
    if (query.isEmpty()) return emptyList()
    val found = mutableListOf<IntRange>()
    var from = text.indexOf(query, ignoreCase = true)
    while (from >= 0) {
        found += from until from + query.length
        from = text.indexOf(query, from + query.length, ignoreCase = true)
    }
    return found
}

private fun highlight(row: AnnotatedString, query: String): AnnotatedString {
    val found = findAll(row.text, query)
    if (found.isEmpty()) return row
    return buildAnnotatedString {
        append(row)
        found.forEach { addStyle(SpanStyle(background = Color(0xFFFACC15), color = Color.Black), it.first, it.last + 1) }
    }
}

/** The prepared frame, built off the UI thread. */
private data class Frame(val rows: List<AnnotatedString>, val cols: Int, val background: Color) {
    /** Each row's text, for finding the agent's input box and its numbered answers. */
    val lines: List<String> = rows.map { it.text }
}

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
    agents: List<Agent>,
    openAgent: (Agent) -> Unit,
    claude: String?,
    leaveZen: () -> Unit,
    closeFind: () -> Unit,
    say: (String?) -> Unit,
    /** The home screen's scope: sends and uploads outlive a switch to another tab. */
    work: CoroutineScope,
    /** Held by each send, so inputs reach the pane in the order typed, across tab switches too. */
    inputs: Mutex,
    expired: () -> Unit,
) {
    val messages = Messages.current()
    val needsUpdate = stringResource(R.string.needs_update)
    val onExpired by rememberUpdatedState(expired)
    val onSay by rememberUpdatedState(say)
    var frame by remember { mutableStateOf<Frame?>(null) }
    var line by rememberSaveable { mutableStateOf("") }
    var keysShown by rememberSaveable { mutableStateOf(false) }
    var modelMenu by remember { mutableStateOf(false) }
    var attachMenu by remember { mutableStateOf(false) }
    var snippetsShown by remember { mutableStateOf(false) }
    val app = LocalContext.current.applicationContext
    val snippetStore = remember { SnippetStore(app) }
    var snippets by remember { mutableStateOf(snippetStore.load()) }


    // Held still, the screen keeps what is selected; it catches up when released.
    LaunchedEffect(screen, view.freeze) {
        if (view.freeze) return@LaunchedEffect
        screen?.let { frame = withContext(Dispatchers.Default) { render(it) } }
    }

    fun call(failed: () -> Unit = {}, act: suspend () -> Unit) {
        work.launch {
            inputs.withLock {
                try {
                    act()
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: Exception) {
                    failed()
                    when {
                        failure is ApiError && failure.status == 401 -> onExpired()
                        failure is ApiError && failure.status == 404 -> onSay(needsUpdate)
                        else -> onSay(messages.describe(failure))
                    }
                }
            }
        }
    }

    fun send(list: List<Input>, failed: () -> Unit = {}) = call(failed) { list.forEach { api.type(it, secret.value) } }

    val context = LocalContext.current
    val sending = stringResource(R.string.image_sending)
    // The system photo picker: no storage permission, only the picture chosen.
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        onSay(sending)
        call {
            val jpeg = withContext(Dispatchers.Default) { shrink(context, uri) }
            api.sendImage(jpeg, "image/jpeg", null, secret.value)
        }
    }

    fun pickImage() = picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))

    // Camera capture: quick snapshot to send to the agent without saving to gallery.
    val cameraLauncher = rememberLauncherForActivityResult(ActivityResultContracts.TakePicturePreview()) { bitmap ->
        bitmap ?: return@rememberLauncherForActivityResult
        onSay(sending)
        call {
            val jpeg = withContext(Dispatchers.Default) { compressBitmap(bitmap) }
            api.sendImage(jpeg, "image/jpeg", null, secret.value)
        }
    }

    val voiceLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            val text = result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()
            if (!text.isNullOrBlank()) {
                line = if (line.isBlank()) text else "$line $text"
            }
        }
    }

    val noApp = stringResource(R.string.no_app)
    val voicePrompt = stringResource(R.string.voice_prompt)
    val voiceUnavailable = stringResource(R.string.voice_unavailable)
    fun startVoiceInput() {
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_PROMPT, voicePrompt)
        }
        try {
            voiceLauncher.launch(intent)
        } catch (_: ActivityNotFoundException) {
            onSay(voiceUnavailable)
        }
    }

    val tooLarge = stringResource(R.string.file_too_large)
    // Any file, through the system's document picker; it reaches the agent as a path.
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        onSay(sending)
        call {
            val (name, bytes) = withContext(Dispatchers.IO) { readFile(context, uri) }
            if (bytes == null) onSay(tooLarge) else api.sendFile(bytes, name, null, secret.value)
        }
    }

    val hostView = LocalView.current
    val haptics = LocalHapticFeedback.current
    // Keep the screen on while the terminal shows, when the user asked for it.
    DisposableEffect(Prefs.keepAwake) {
        hostView.keepScreenOn = Prefs.keepAwake
        onDispose { hostView.keepScreenOn = false }
    }

    // Swipes past the screen's edge scroll the pane's history on the computer.
    // A swipe yields many small steps; they are summed and sent a few times a
    // second rather than one request per step.
    val swipes = remember { Channel<Int>(Channel.UNLIMITED) }
    LaunchedEffect(swipes) {
        while (true) {
            var lines = swipes.receive()
            delay(SWIPE_BATCH_MS)
            while (true) lines += swipes.tryReceive().getOrNull() ?: break
            if (lines != 0) call { api.scroll(lines.coerceIn(-MAX_HISTORY, MAX_HISTORY), secret.value) }
        }
    }

    // Above the floating tabs, or above the keyboard when it is open (which covers them).
    val clearance = if (WindowInsets.isImeVisible) 0.dp else LocalBarInset.current
    Column(Modifier.fillMaxSize().padding(bottom = clearance).navigationBarsPadding().imePadding()) {
        when {
            refused?.code == "terminal_secret" -> SecretForm { secret.value = it }
            refused != null -> Column(Modifier.padding(16.dp)) { Banner(refused.message ?: "") }
            else -> Box(Modifier.weight(1f)) {
                Column(Modifier.fillMaxSize()) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) { AgentStrip(agents, openAgent) }
                    // Claude's model, effort and advisor; its menu opens Claude's own pickers.
                    Box(Modifier.padding(end = 8.dp)) {
                        GlassChip(
                            claude ?: stringResource(R.string.model),
                            { modelMenu = true },
                            leading = { Icon(Icons.Rounded.Tune, null, Modifier.size(16.dp), tint = Palette.accent) },
                        )
                        DropdownMenu(expanded = modelMenu, onDismissRequest = { modelMenu = false }) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.change_model)) },
                                leadingIcon = { Icon(Icons.Rounded.Psychology, null, tint = Palette.muted) },
                                onClick = {
                                    modelMenu = false
                                    send(typing("/model", enter = true))
                                },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.change_advisor)) },
                                leadingIcon = { Icon(Icons.Rounded.SupportAgent, null, tint = Palette.muted) },
                                onClick = {
                                    modelMenu = false
                                    send(typing("/advisor", enter = true))
                                },
                            )
                        }
                    }
                }
                var query by rememberSaveable { mutableStateOf("") }
                if (view.find) {
                    val count = remember(frame, query) { frame?.lines?.sumOf { findAll(it, query).size } ?: 0 }
                    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        OutlinedTextField(
                            query, { query = it.take(200) }, Modifier.weight(1f),
                            placeholder = { Text(stringResource(R.string.find_hint)) },
                            leadingIcon = { Icon(Icons.Rounded.Search, null, tint = Palette.muted) },
                            suffix = { if (query.isNotEmpty()) Text("$count", color = if (count > 0) Palette.accent else Palette.bad) },
                            singleLine = true,
                            textStyle = MaterialTheme.typography.bodySmall,
                        )
                        Spacer(Modifier.size(6.dp))
                        GlassIconButton(Icons.Default.Close, stringResource(R.string.close), { query = ""; closeFind() }, size = 36.dp)
                    }
                }
                TermCanvas(frame, view.fit, view.hideInput, if (view.find) query else "", Modifier.weight(1f).fillMaxWidth()) { swipes.trySend(it) }
                }
                if (view.zen) {
                    GlassIconButton(Icons.Default.Close, stringResource(R.string.zen_leave), leaveZen, Modifier.align(Alignment.TopEnd).padding(8.dp))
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
                GlassIconButton(
                    Icons.Rounded.VerticalAlignBottom,
                    stringResource(R.string.scroll_bottom),
                    { call { api.scroll(-MAX_HISTORY, secret.value) } },
                    Modifier.align(Alignment.BottomEnd).padding(8.dp),
                    size = 36.dp,
                )
            }
        }
        if (refused == null) {
            // An agent's numbered question: tap an answer instead of typing it.
            val answers = remember(frame) { frame?.let { choices(it.lines) }.orEmpty() }
            if (answers.isNotEmpty()) {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.padding(top = 6.dp, bottom = 2.dp),
                ) {
                    items(answers, key = { it.number }) { choice ->
                        GlassChip("${choice.number}. ${choice.label}", {
                            if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            send(listOf(Input.Text("${choice.number}")))
                        }, selected = choice.number == 1)
                    }
                }
            }
            // Typing `/` lists Claude's commands; tapping one puts it in the input.
            val commands = remember(line) { slashCommands(line) }
            if (commands.isNotEmpty()) {
                LazyColumn(
                    Modifier.fillMaxWidth().heightIn(max = 220.dp).padding(horizontal = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    items(commands, key = { it.first }) { (command, about) ->
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .glass(MaterialTheme.shapes.small, Palette.raised, 2.dp)
                                .clickable { line = "$command " }
                                .padding(horizontal = 12.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(command, fontFamily = FontFamily.Monospace, color = Palette.accent)
                            Spacer(Modifier.size(10.dp))
                            Text(about, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 1)
                        }
                    }
                }
            }
            // The special keys, opened by holding Send; they stay until closed.
            if (keysShown) {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.padding(top = 6.dp, bottom = 2.dp),
                ) {
                    item(key = "close") {
                        GlassIconButton(Icons.Default.Close, stringResource(R.string.close), { keysShown = false }, size = 36.dp)
                    }
                    items(keys, key = { it.id }) { quick ->
                        GlassChip(quick.label, {
                            if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            send(quick.inputs())
                        }, monospace = true)
                    }
                }
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 6.dp), verticalAlignment = Alignment.Bottom) {
                fun submit() {
                    if (line.isEmpty()) return send(listOf(Input.Key("enter")))
                    // Cleared at once; put back if it never reached the pane and
                    // nothing new was typed meanwhile.
                    val typed = line
                    line = ""
                    send(typing(typed, enter = true)) { if (line.isEmpty()) line = typed }
                }
                // One button for everything that is not typing, so the field
                // gets the row's width: attachments and the saved texts.
                Box {
                    GlassIconButton(Icons.Rounded.Add, stringResource(R.string.attach), { attachMenu = true }, Modifier.padding(bottom = 2.dp), size = 40.dp)
                    DropdownMenu(expanded = attachMenu, onDismissRequest = { attachMenu = false }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.snippets)) },
                            leadingIcon = { Icon(Icons.Rounded.Bookmarks, null, tint = Palette.muted) },
                            onClick = { attachMenu = false; snippetsShown = true },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.take_photo)) },
                            leadingIcon = { Icon(Icons.Rounded.PhotoCamera, null, tint = Palette.muted) },
                            onClick = {
                                attachMenu = false
                                // A tablet or work profile may have no camera app.
                                try { cameraLauncher.launch(null) } catch (_: ActivityNotFoundException) { onSay(noApp) }
                            },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.send_image)) },
                            leadingIcon = { Icon(Icons.Rounded.Image, null, tint = Palette.muted) },
                            onClick = { attachMenu = false; pickImage() },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.send_file)) },
                            leadingIcon = { Icon(Icons.Rounded.Description, null, tint = Palette.muted) },
                            onClick = {
                                attachMenu = false
                                try { files.launch(arrayOf("*/*")) } catch (_: ActivityNotFoundException) { onSay(noApp) }
                            },
                        )
                    }
                }
                if (snippetsShown) {
                    SnippetsSheet(
                        snippets,
                        current = line,
                        fill = { line = it; snippetsShown = false },
                        send = { send(typing(it, enter = true)); snippetsShown = false },
                        change = { snippets = it; snippetStore.save(it) },
                        dismiss = { snippetsShown = false },
                    )
                }
                Spacer(Modifier.size(4.dp))
                // Sent as a whole line once submitted, never per keystroke: a
                // Vietnamese keyboard (Telex, VNI) rewrites the word it is
                // composing, and only the finished text is what the user meant.
                // A text area: it grows with the text up to five lines, then scrolls.
                // What the agent's own (hidden) input box suggests, shown as the
                // placeholder, with a small action to take it into the input.
                val suggestion = remember(frame) { frame?.let { inputSuggestion(it.lines) } }
                // A compact field: Material's own pads 16 dp above and below the text.
                val field = remember { MutableInteractionSource() }
                BasicTextField(
                    line, { line = it }, Modifier.weight(1f),
                    minLines = 1,
                    maxLines = if (Prefs.enterSends) 1 else 5,
                    singleLine = Prefs.enterSends,
                    textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace, color = Palette.text),
                    cursorBrush = SolidColor(Palette.accent),
                    interactionSource = field,
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.None,
                        autoCorrectEnabled = false,
                        // With "Enter sends" on, the keyboard's Enter sends instead of adding a line.
                        imeAction = if (Prefs.enterSends) ImeAction.Send else ImeAction.Default,
                    ),
                    keyboardActions = KeyboardActions(onSend = { submit() }),
                ) { inner ->
                    OutlinedTextFieldDefaults.DecorationBox(
                        value = line,
                        innerTextField = inner,
                        enabled = true,
                        singleLine = Prefs.enterSends,
                        visualTransformation = VisualTransformation.None,
                        interactionSource = field,
                        placeholder = { Text(suggestion ?: stringResource(R.string.type_command), maxLines = 2) },
                        trailingIcon = {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (suggestion != null && line.isEmpty()) {
                                    IconButton(onClick = { line = suggestion }, Modifier.size(36.dp)) {
                                        Icon(Icons.Rounded.AutoAwesome, stringResource(R.string.use_suggestion), tint = Palette.accent)
                                    }
                                }
                                IconButton(onClick = ::startVoiceInput, Modifier.size(36.dp)) {
                                    Icon(Icons.Rounded.Mic, stringResource(R.string.voice_input), tint = Palette.muted)
                                }
                            }
                        },
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 9.dp),
                        container = {
                            OutlinedTextFieldDefaults.Container(enabled = true, isError = false, interactionSource = field, shape = MaterialTheme.shapes.medium)
                        },
                    )
                }
                Spacer(Modifier.size(4.dp))
                // Tap sends; hold to bring up the special keys.
                GlassIconButton(
                    Icons.AutoMirrored.Filled.Send,
                    stringResource(R.string.send),
                    ::submit,
                    Modifier.padding(bottom = 1.dp),
                    size = 44.dp,
                    accent = true,
                    onLongClick = {
                        if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        keysShown = true
                    },
                )
            }
        }
    }
}

/** The pinch zoom, kept per phone: a factor on the fitted or plain size. */
private fun savedZoom(context: Context) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).getFloat("zoom", 1f)

private fun saveZoom(context: Context, zoom: Float) =
    context.getSharedPreferences("look", Context.MODE_PRIVATE).edit { putFloat("zoom", zoom) }

/**
 * The screen. Two fingers zoom the font; past the size that fits the width,
 * rows wrap rather than run off the screen, so every character stays in view.
 */
@Composable
private fun TermCanvas(frame: Frame?, fit: Boolean, hideInput: Boolean, query: String, modifier: Modifier, scrollHistory: (Int) -> Unit) {
    val context = LocalContext.current
    val onHistory by rememberUpdatedState(scrollHistory)
    var zoom by remember(Prefs.zoomResets) { mutableFloatStateOf(savedZoom(context)) }
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .background(frame?.background ?: Color.Black)
            // Restarted with the zoom state a Settings reset makes, so a pinch
            // after the reset moves the new state rather than the old one.
            .pointerInput(Prefs.zoomResets) {
                // Seen before scrolling and selection, so a pinch is not also a drag.
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    val before = zoom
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
                    // Taps, scrolls and selections end here too; only a pinch is saved.
                    if (zoom != before) saveZoom(context, zoom)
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
        // The newest lines are at the bottom: follow them as the screen grows,
        // unless the user has scrolled up to read, until they come back down.
        val rows = rememberScrollState()
        var following by remember { mutableStateOf(true) }
        LaunchedEffect(rows) {
            snapshotFlow { rows.isScrollInProgress }.collect { moving ->
                if (!moving) following = rows.value >= rows.maxValue - FOLLOW_SLACK_PX
            }
        }
        LaunchedEffect(rows) {
            snapshotFlow { rows.maxValue }.collect { if (following) rows.scrollTo(it) }
        }
        // What the screen's own scroll did not use, past its top or bottom, goes
        // to the computer as lines: down the screen is up into history.
        val linePx = with(density) { (size * 1.2f).sp.toPx() }.coerceAtLeast(1f)
        val history = remember(linePx) {
            object : NestedScrollConnection {
                var carried = 0f

                override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                    if (source != NestedScrollSource.UserInput || available.y == 0f) return Offset.Zero
                    carried += available.y
                    val lines = (carried / linePx).toInt()
                    if (lines != 0) {
                        carried -= lines * linePx
                        onHistory(lines)
                    }
                    return Offset(0f, available.y)
                }
            }
        }
        // Long-press selects across rows and offers Copy; hold the screen
        // (Actions) first so a new frame does not drop the selection.
        Box(Modifier.nestedScroll(history)) {
        SelectionContainer {
            val shown = remember(frame, hideInput, query) {
                val box = if (hideInput) inputBox(frame.lines) else null
                val kept = if (box == null) frame.rows else frame.rows.filterIndexed { index, _ -> index !in box }
                if (query.isEmpty()) kept else kept.map { highlight(it, query) }
            }
            // A new search shows its first match, roughly where its row sits.
            LaunchedEffect(query) {
                val first = shown.indexOfFirst { findAll(it.text, query).isNotEmpty() }
                if (query.isNotEmpty() && first >= 0) {
                    following = false
                    rows.scrollTo(rows.maxValue * first / shown.size.coerceAtLeast(1))
                }
            }
            Column(Modifier.verticalScroll(rows).then(if (wrap || fit) Modifier else Modifier.horizontalScroll(rememberScrollState()))) {
                shown.forEach { row -> Text(row, style = style, softWrap = wrap, maxLines = if (wrap) Int.MAX_VALUE else 1) }
            }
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
            // Bounded by the grid: the position comes from the computer's escape codes.
            val column = cursor.second.coerceIn(0, maxOf(screen.cols - 1, 0))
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

/** The longest side a sent picture keeps, as the computer's paste would shrink it anyway. */
private const val IMAGE_SIDE = 2048

/** Shrink an in-memory bitmap down to [IMAGE_SIDE] and compress to JPEG bytes. */
private fun compressBitmap(bitmap: Bitmap): ByteArray {
    val scale = IMAGE_SIDE.toFloat() / maxOf(bitmap.width, bitmap.height)
    val scaled = if (scale < 1f) {
        bitmap.scale((bitmap.width * scale).toInt(), (bitmap.height * scale).toInt())
    } else {
        bitmap
    }
    return java.io.ByteArrayOutputStream().use { out ->
        scaled.compress(Bitmap.CompressFormat.JPEG, 85, out)
        out.toByteArray()
    }
}

/** The picture at `uri` as JPEG, no wider or taller than [IMAGE_SIDE]. */
private fun shrink(context: Context, uri: android.net.Uri): ByteArray {
    val resolver = context.contentResolver
    val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
    resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, bounds) }
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= IMAGE_SIDE) sample *= 2
    val options = android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }
    val decoded = resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, options) }
        ?: throw java.io.IOException("unreadable picture")
    val scale = IMAGE_SIDE.toFloat() / maxOf(decoded.width, decoded.height)
    val scaled = if (scale < 1f) {
        decoded.scale((decoded.width * scale).toInt(), (decoded.height * scale).toInt())
    } else {
        decoded
    }
    val bitmap = upright(scaled, resolver.openInputStream(uri)?.use(::exifRotation) ?: 0f)
    return java.io.ByteArrayOutputStream().use { out ->
        bitmap.compress(android.graphics.Bitmap.CompressFormat.JPEG, 85, out)
        out.toByteArray()
    }
}

/**
 * How far a camera photo is turned, from its EXIF tag: a portrait photo is
 * often stored sideways with a tag saying so, and the JPEG made from the
 * bitmap carries no tag, so the turn is applied to the pixels instead.
 */
private fun exifRotation(stream: java.io.InputStream): Float =
    when (
        runCatching { androidx.exifinterface.media.ExifInterface(stream) }.getOrNull()
            ?.getAttributeInt(androidx.exifinterface.media.ExifInterface.TAG_ORIENTATION, androidx.exifinterface.media.ExifInterface.ORIENTATION_NORMAL)
    ) {
        androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_90 -> 90f
        androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_180 -> 180f
        androidx.exifinterface.media.ExifInterface.ORIENTATION_ROTATE_270 -> 270f
        else -> 0f
    }

private fun upright(bitmap: android.graphics.Bitmap, degrees: Float): android.graphics.Bitmap {
    if (degrees == 0f) return bitmap
    val turn = android.graphics.Matrix().apply { postRotate(degrees) }
    return android.graphics.Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, turn, true)
}

/** The file at `uri`: its display name, and its bytes, or null past [MAX_UPLOAD]. */
private fun readFile(context: Context, uri: android.net.Uri): Pair<String, ByteArray?> {
    val resolver = context.contentResolver
    val name = resolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    } ?: "file"
    val bytes = resolver.openInputStream(uri)?.use { input ->
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val read = input.read(buffer)
            if (read < 0) break
            if (out.size() + read > MAX_UPLOAD) return name to null
            out.write(buffer, 0, read)
        }
        out.toByteArray()
    } ?: throw java.io.IOException("unreadable file")
    return name to bytes
}
