package io.github.thangvofastboy.ofa.remote

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bookmarks
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.PhotoCamera
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

private const val SWIPE_BATCH_MS = 20L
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
    /** Long rows wrap to the screen's width instead of panning sideways; a TUI's boxes then break. */
    val wrap: Boolean = false,
    /** A row of arrow, Enter, Esc and Tab keys above the input. */
    val navKeys: Boolean = false,
    /** Overlays pane-only + Zen for now; the user's own choices are kept and come back. */
    val focus: Boolean = false,
)

val TermOptionsSaver = listSaver<TermOptions, Boolean>(
    save = { listOf(it.fit, it.paneOnly, it.freeze, it.zen, it.hideInput, it.find, it.wrap, it.navKeys, it.focus) },
    restore = {
        TermOptions(it[0], it[1], it[2], it[3], it.getOrElse(4) { true }, it.getOrElse(5) { false }, it.getOrElse(6) { false }, it.getOrElse(7) { false }, it.getOrElse(8) { false })
    },
)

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
    tabs: List<Tab>,
    workspaces: List<Workspace> = emptyList(),
    openAgent: (Agent) -> Unit,
    focusTab: (Tab) -> Unit = {},
    showHost: Boolean = false,
    hostIds: List<String> = emptyList(),
    claude: String?,
    leaveZen: () -> Unit,
    closeFind: () -> Unit,
    say: (String?) -> Unit,
    /** The home screen's scope: sends and uploads outlive a switch to another tab. */
    work: CoroutineScope,
    /** Held by each send, so inputs reach the pane in the order typed, across tab switches too. */
    inputs: Mutex,
    /** Where the Actions menu reads the frame shown, to copy or share it. */
    capture: TermCapture,
    /** Text prompts typed while the computer cannot be reached wait here. */
    outbox: Outbox,
    online: Boolean,
    retry: () -> Unit = {},
    /** Opens a new tab on the computer, from the button beside Claude's menu. */
    newTab: () -> Unit,
    openActivity: (() -> Unit)? = null,
    openAllKeys: () -> Unit = {},
    seenDone: Set<String> = emptySet(),
    onMarkSeenDone: (String) -> Unit = {},
    onToggleFavoriteAgent: (Agent) -> Unit = {},
    onDuplicateTab: ((Tab) -> Unit)? = null,
    onCloseTab: ((Tab) -> Unit)? = null,
    onDuplicateAgent: ((Agent) -> Unit)? = null,
    onCloseAgent: ((Agent) -> Unit)? = null,
    expired: () -> Unit,
) {
    val messages = Messages.current()
    val needsUpdate = stringResource(R.string.needs_update)
    val onExpired by rememberUpdatedState(expired)
    val onSay by rememberUpdatedState(say)
    var frame by remember { mutableStateOf<Frame?>(null) }
    var line by rememberSaveable { mutableStateOf("") }
    var keysShown by rememberSaveable { mutableStateOf(Prefs.terminalKeysDefault) }
    var modelMenu by remember { mutableStateOf(false) }
    var attachMenu by remember { mutableStateOf(false) }
    var snippetsShown by remember { mutableStateOf(false) }
    val app = LocalContext.current.applicationContext
    val snippetStore = remember { SnippetStore(app) }
    var snippets by remember { mutableStateOf(snippetStore.load()) }
    val latestAgents by rememberUpdatedState(agents)
    val drafts = remember(api) { Drafts(app, api.origin) }
    // The agent whose draft the line holds, with its computer's store, so a switch of computer or
    // pane never saves the line under, or sends it to, another agent.
    var draftOf by remember { mutableStateOf<Pair<Drafts, String>?>(null) }
    val focusedPane = agents.firstOrNull { it.focused }?.paneId
    LaunchedEffect(drafts, focusedPane) {
        val next = focusedPane?.let { drafts to it }
        val old = draftOf
        if (next == old) return@LaunchedEffect
        old?.let { (store, pane) -> store.save(pane, line) }
        // A pane that is not an agent gets an empty line. A line typed while no agent held it stays,
        // and becomes this agent's draft.
        if (old != null || line.isEmpty()) line = next?.let { (store, pane) -> store.load(pane) }.orEmpty()
        draftOf = next
    }
    // Saved once typing pauses, so a killed app finds the line again.
    LaunchedEffect(line, draftOf) {
        val (store, pane) = draftOf ?: return@LaunchedEffect
        delay(DRAFT_SAVE_DELAY_MS)
        store.save(pane, line)
    }

    // A selection holds the screen and history: new output would move or replace the selected rows.
    // A new state once the canvas has left, so a selection that went with it cannot hold the next one.
    val selection = remember(refused == null) { SelectionState() }
    val selecting by remember(selection) { derivedStateOf { selection.holds } }
    val currentSelection by rememberUpdatedState(selection)
    LaunchedEffect(focusedPane) { selection.clear() }

    val scrollCache = remember(api) { TermScrollCache() }
    var historyVersion by remember { mutableIntStateOf(0) }
    val historyState = remember(focusedPane, historyVersion) { scrollCache.stateOf(focusedPane) }
    var shownPane by remember { mutableStateOf<String?>(null) }
    var shownBottom by remember { mutableStateOf(emptyList<String>()) }
    SideEffect {
        capture.frame = frame
        capture.bottom = shownBottom
        // A frozen frame stays the old pane's across a switch: this pane's history is not its own.
        capture.history = if (!view.freeze || shownPane == focusedPane) historyState.historyRows else emptyList()
        capture.release = selection::clear
    }
    var loadingHistoryPane by remember { mutableStateOf<String?>(null) }
    val currentScreen by rememberUpdatedState(screen)
    val currentFreeze by rememberUpdatedState(view.freeze)
    val currentPane by rememberUpdatedState(focusedPane)

    // Render screens off the UI thread with .conflate() so fast scrolling never cancels mid-frame renders.
    LaunchedEffect(api) {
        snapshotFlow { Triple(currentScreen, currentFreeze, currentSelection.holds) }
            .conflate()
            .collect { (nextScreen, frozen) ->
                if (!frozen && nextScreen != null) {
                    val pane = currentPane
                    val rendered = withContext(Dispatchers.Default) { render(nextScreen) }
                    if (pane != currentPane) return@collect
                    val previous = scrollCache.stateOf(pane)
                    val history = scrollCache.recordLiveFrame(pane, rendered)
                    // Rows that scroll off while held are still recorded, and shown on release.
                    if (currentSelection.holds) return@collect
                    frame = rendered
                    shownPane = pane
                    shownBottom = bottomRows(rendered.lines, rendered.scrollOffset, history.lastLiveTexts)
                    if (history.historyRows !== previous.historyRows) historyVersion++
                }
            }
    }

    // What the hold kept from the screen: recorded rows and a prefetch that answered meanwhile.
    LaunchedEffect(selecting) { if (!selecting) historyVersion++ }

    suspend fun prefetchHistory(pane: String, initial: Boolean) {
        val state = scrollCache.stateOf(pane)
        if (!state.supported || loadingHistoryPane == pane) return
        if (initial && state.prefetched) return
        if (!initial && !state.hasMoreRemote) return
        loadingHistoryPane = pane
        try {
            val chunk = api.terminalScrollback(
                lines = SCROLLBACK_PREFETCH_LINES,
                beforeRow = if (initial) null else state.earliestRow,
                secret = secret.value,
            )
            val fg = frame?.foreground ?: Palette.text
            scrollCache.mergePrefetched(pane, chunk, fg)
            if (!currentSelection.holds) historyVersion++
        } catch (c: CancellationException) {
            throw c
        } catch (e: ApiError) {
            if (e.status == 401) onExpired()
        } catch (_: Exception) {
        } finally {
            if (loadingHistoryPane == pane) loadingHistoryPane = null
        }
    }

    LaunchedEffect(focusedPane, frame?.scrollMax, online, refused) {
        val pane = focusedPane ?: return@LaunchedEffect
        if (!online || refused != null) return@LaunchedEffect
        if ((frame?.scrollMax ?: 0) > 0 && !scrollCache.stateOf(pane).prefetched) {
            prefetchHistory(pane, initial = true)
        }
    }

    fun call(failed: () -> Unit = {}, act: suspend () -> Unit) =
        work.launch {
            inputs.withLock {
                try {
                    act()
                } catch (failure: CancellationException) {
                    throw failure
                } catch (failure: Exception) {
                    failed()
                    when {
                        signsOut(failure) -> onExpired()
                        failure is ApiError && failure.status == 404 -> onSay(needsUpdate)
                        else -> onSay(messages.describe(failure))
                    }
                }
            }
        }

    fun send(list: List<Input>, failed: () -> Unit = {}) {
        // The user typed: show the answer rather than the held screen.
        selection.clear()
        call(failed) { api.type(list, secret.value) }
    }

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

    // Dedicated swipe dispatcher independent of `inputs` Mutex so typing/key sends never block scrolling.
    val swipes = remember { Channel<Int>(Channel.UNLIMITED) }
    LaunchedEffect(swipes, api) {
        while (true) {
            var lines = swipes.receive()
            delay(SWIPE_BATCH_MS)
            while (true) lines += swipes.tryReceive().getOrNull() ?: break
            if (lines != 0) {
                try {
                    api.scroll(lines.coerceIn(-MAX_HISTORY, MAX_HISTORY), secret.value)
                } catch (c: CancellationException) {
                    throw c
                } catch (e: ApiError) {
                    if (e.status == 401) onExpired()
                } catch (_: Exception) {
                }
            }
        }
    }

    // A tap clicks that character on the computer, for programs that read the mouse.
    val noMouse = stringResource(R.string.click_no_mouse)
    val changed = stringResource(R.string.click_changed)
    val popup = stringResource(R.string.click_popup)
    // Said once while this screen shows: a plain shell would say it at every tap.
    val toldNoMouse = remember { booleanArrayOf(false) }
    fun click(row: Int, offset: Int, text: String) {
        // A held screen may be far behind the computer's.
        if (view.freeze || selection.holds) return
        val revision = frame?.revision ?: return
        call {
            when (api.click(row, offset, text, revision, view.paneOnly, secret.value)) {
                ClickRefusal.NoMouse -> if (!toldNoMouse[0]) {
                    toldNoMouse[0] = true
                    onSay(noMouse)
                }
                ClickRefusal.Changed -> onSay(changed)
                ClickRefusal.Popup -> onSay(popup)
                // Buzz only for a click the computer took: a plain shell's taps stay quiet.
                null -> if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                ClickRefusal.Outside -> {}
            }
        }
    }

    val targetTermBg = frame?.background ?: Palette.canvas
    val termBg by animateColorAsState(targetTermBg, label = "term_bg")
    val darkTerm = termBg.luminance() < 0.45f
    val termInk = if (darkTerm) Color(0xFFF1F5F9) else Color(0xFF0F172A)
    val termMuted = termInk.copy(alpha = 0.56f)
    val termBorder = termInk.copy(alpha = 0.16f)

    // Above the floating tabs, or above the keyboard when it is open (which covers them).
    val clearance = if (WindowInsets.isImeVisible) 0.dp else LocalBarInset.current
    Column(Modifier.fillMaxSize().background(termBg).padding(bottom = clearance).navigationBarsPadding().imePadding()) {
        when {
            refused?.code == "terminal_secret" -> SecretForm { secret.value = it }
            refused != null -> Column(Modifier.padding(16.dp)) { Banner(refused.message ?: "") }
            else -> Box(Modifier.weight(1f)) {
                Column(Modifier.fillMaxSize()) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    TerminalTabDropdown(
                        agents = agents,
                        tabs = tabs,
                        workspaces = workspaces,
                        showHost = showHost,
                        hostIds = hostIds,
                        termBg = termBg,
                        termInk = termInk,
                        termMuted = termMuted,
                        termBorder = termBorder,
                        openAgent = openAgent,
                        focusTab = focusTab,
                        renameTab = { tab, name -> call { api.renameTab(tab.id, name, secret.value, tab.hostId) } },
                        newTab = newTab,
                        modifier = Modifier.weight(1f),
                        origin = api.origin,
                        seenDone = seenDone,
                        onMarkSeenDone = onMarkSeenDone,
                        onToggleFavoriteAgent = onToggleFavoriteAgent,
                        onDuplicateTab = onDuplicateTab,
                        onCloseTab = onCloseTab,
                        onDuplicateAgent = onDuplicateAgent,
                        onCloseAgent = onCloseAgent,
                    )
                    DenseTouch {
                        if (openActivity != null) {
                            GlassIconButton(Icons.Rounded.Checklist, stringResource(R.string.dev_section_activity), openActivity, size = 30.dp)
                        }
                        GlassIconButton(Icons.Rounded.Add, stringResource(R.string.new_tab_action), newTab, size = 30.dp)
                        // Claude's model, effort and advisor behind one icon; its menu shows them and opens Claude's own pickers.
                        ClaudeMenu(claude, modelMenu, { modelMenu = it }, size = 30.dp, endPadding = 4.dp) { command -> send(typing(command, enter = true)) }
                    }
                }
                var query by rememberSaveable { mutableStateOf("") }
                if (view.find) {
                    val historyCount = remember(historyState.historyRows, query) { historyMatches(historyState.historyRows, query) }
                    val count = historyCount + remember(frame, view.hideInput, query) { liveMatches(frame, view.hideInput, query) }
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
                TermCanvas(
                    frame,
                    view.fit,
                    view.wrap,
                    view.hideInput,
                    if (view.find) query else "",
                    Modifier.weight(1f).fillMaxWidth(),
                    scrollHistory = { swipes.trySend(it) },
                    historyState = historyState,
                    selection = selection,
                    onNeedMoreHistory = {
                        focusedPane?.let { pane -> work.launch { prefetchHistory(pane, initial = false) } }
                    },
                    paneKey = focusedPane,
                    topClearance = if (view.zen) 48.dp else 4.dp,
                    onJumpToBottom = { swipes.trySend(-MAX_HISTORY) },
                    tap = ::click,
                )
                }
                if (view.zen) {
                    GlassIconButton(Icons.Default.Close, stringResource(R.string.zen_leave), leaveZen, Modifier.align(Alignment.TopEnd).padding(8.dp))
                }
                if (view.freeze || selecting) {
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
            // An agent's numbered question: tap an answer instead of typing it.
            val answers = remember(frame) { frame?.let { choices(it.lines) }.orEmpty() }
            // A computer that reads the menu shows it whole, with its question; the chips are the fallback.
            val focusedAgent = agents.firstOrNull { it.focused }
            QuestionArea(
                api,
                secret.value,
                focusedAgent?.paneId,
                asking = focusedAgent?.status == "blocked" || answers.isNotEmpty(),
                revision = frame?.revision,
                answer = { failed, act -> call(failed, act) },
            ) {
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
            }
            // Typing `/` lists Claude's commands; tapping one puts it in the input.
            val commands = remember(line, Prefs.chatSlashSuggestions) {
                if (Prefs.chatSlashSuggestions) slashCommands(line) else emptyList()
            }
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
                            Text(about, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
            // The special keys, opened by holding Send; they stay until closed.
            if (keysShown) {
                CompactKeysStrip(
                    keys = keys,
                    ink = termInk,
                    muted = termMuted,
                    onClose = { keysShown = false },
                    onExpandAll = openAllKeys,
                    onPress = { quick ->
                        if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        send(quick.inputs())
                    },
                )
            }
            if (view.navKeys) {
                NavKeysRow { inputs ->
                    if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    send(inputs)
                }
            }
            OutboxBar(outbox, online, retry) {
                call { outbox.flush({ latestAgents }) { pane, inputs -> api.typeInto(pane, inputs, secret.value) } }
            }
            Row(Modifier.fillMaxWidth().background(termBg).padding(horizontal = 8.dp, vertical = 6.dp), verticalAlignment = Alignment.Bottom) {
                fun submit() {
                    if (line.isEmpty()) { send(listOf(Input.Key("enter"))); return }
                    // Cleared at once; put back if it never reached the pane and
                    // nothing new was typed meanwhile for the same agent. Its draft
                    // stays until the line is typed (or queued in the outbox).
                    val typed = line
                    val holder = draftOf
                    line = ""
                    selection.clear()
                    val target = agents.firstOrNull { it.focused }
                    call({ if (line.isEmpty() && draftOf == holder) line = typed }) {
                        (holder?.first ?: drafts).send(holder?.second, typed) {
                            outbox.type(typing(typed, enter = true), typed, target) { api.type(it, secret.value) }
                        }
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
                // Sent as a whole line once submitted, never per keystroke: a
                // Vietnamese keyboard (Telex, VNI) rewrites the word it is
                // composing, and only the finished text is what the user meant.
                // A text area: it grows with the text up to five lines, then scrolls.
                // What the agent's own (hidden) input box suggests, shown as the
                // placeholder, with a small action to take it into the input.
                val suggestion = remember(frame) { frame?.let { inputSuggestion(it.lines) } }
                val field = remember { MutableInteractionSource() }
                val fieldFocused by field.collectIsFocusedAsState()
                val boxShape = MaterialTheme.shapes.medium
                val boxBorder = if (fieldFocused) Palette.accent.copy(alpha = 0.78f) else termBorder
                Column(
                    Modifier
                        .weight(1f)
                        .clip(boxShape)
                        .background(termBg)
                        .border(1.dp, boxBorder, boxShape),
                ) {
                    BasicTextField(
                        value = line,
                        onValueChange = { line = it },
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 4.dp)
                            .heightIn(min = 42.dp),
                        minLines = if (Prefs.enterSends) 1 else 2,
                        maxLines = if (Prefs.enterSends) 1 else 6,
                        singleLine = Prefs.enterSends,
                        textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace, color = termInk),
                        cursorBrush = SolidColor(Palette.accent),
                        interactionSource = field,
                        keyboardOptions = KeyboardOptions(
                            capitalization = KeyboardCapitalization.None,
                            autoCorrectEnabled = false,
                            // With "Enter sends" on, the keyboard's Enter sends instead of adding a line.
                            imeAction = if (Prefs.enterSends) ImeAction.Send else ImeAction.Default,
                        ),
                        keyboardActions = KeyboardActions(onSend = { submit() }),
                        decorationBox = { inner ->
                            Box(Modifier.fillMaxWidth()) {
                                if (line.isEmpty()) {
                                    Text(
                                        text = suggestion ?: stringResource(R.string.type_command),
                                        style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                                        color = termMuted,
                                        maxLines = 2,
                                    )
                                }
                                inner()
                            }
                        },
                    )
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .padding(start = 0.dp, end = 2.dp, bottom = 0.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box {
                            Box(
                                Modifier
                                    .defaultMinSize(minWidth = 40.dp, minHeight = 36.dp)
                                    .clip(RoundedCornerShape(bottomStart = 10.dp, topEnd = 8.dp))
                                    .clickable { attachMenu = true }
                                    .padding(start = 6.dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(Icons.Rounded.Add, stringResource(R.string.attach), Modifier.size(20.dp), tint = termMuted)
                            }
                            SaasMenu(expanded = attachMenu, onDismissRequest = { attachMenu = false }) {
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
                        Spacer(Modifier.weight(1f))
                        if (suggestion != null && line.isEmpty()) {
                            IconButton(onClick = { line = suggestion }, Modifier.size(32.dp)) {
                                Icon(Icons.Rounded.AutoAwesome, stringResource(R.string.use_suggestion), Modifier.size(18.dp), tint = Palette.accent)
                            }
                        }
                        IconButton(onClick = ::startVoiceInput, Modifier.size(32.dp)) {
                            Icon(Icons.Rounded.Mic, stringResource(R.string.voice_input), Modifier.size(18.dp), tint = termMuted)
                        }
                    }
                }
                Spacer(Modifier.width(6.dp))
                // Tap sends; hold toggles the special-keys bar.
                GlassIconButton(
                    Icons.AutoMirrored.Filled.Send,
                    stringResource(R.string.send),
                    ::submit,
                    size = 40.dp,
                    accent = true,
                    onLongClick = {
                        if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        keysShown = !keysShown
                    },
                )
            }
        }
    }
}
