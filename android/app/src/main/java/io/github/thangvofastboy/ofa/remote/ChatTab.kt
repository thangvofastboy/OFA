package io.github.thangvofastboy.ofa.remote

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.Bookmarks
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

@Composable
fun ChatTab(
    api: Api,
    secret: MutableState<String?>,
    refused: ApiError?,
    agents: List<Agent>,
    tabs: List<Tab>,
    claude: String?,
    online: Boolean,
    inputs: Mutex,
    outbox: Outbox,
    // Home's, so a send or upload still going when the tab is left is not cancelled halfway.
    work: CoroutineScope,
    promptQueueState: MutableState<PromptQueueState>,
    inFlightState: MutableState<ChatInFlight?>,
    onOpenAgent: (Agent) -> Unit,
    onOpenTerminal: () -> Unit,
    onOpenActivity: (() -> Unit)? = null,
    onOpenAllKeys: (() -> Unit)? = null,
    onSay: (String) -> Unit,
    onSignedOut: () -> Unit,
    workspaces: List<Workspace> = emptyList(),
    showHost: Boolean = false,
    hostIds: List<String> = emptyList(),
    onFocusTab: (Tab) -> Unit = {},
    onRenameTab: (Tab, String) -> Unit = { _, _ -> },
    onNewTab: (() -> Unit)? = null,
    onDuplicateTab: ((Tab) -> Unit)? = null,
    onCloseTab: ((Tab) -> Unit)? = null,
    onDuplicateAgent: ((Agent) -> Unit)? = null,
    onCloseAgent: ((Agent) -> Unit)? = null,
    seenDone: Set<String> = emptySet(),
    onMarkSeenDone: (String) -> Unit = {},
    onToggleFavoriteAgent: (Agent) -> Unit = {},
    origin: String = "",
    keys: List<Quick> = emptyList(),
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val listState = rememberLazyListState()
    val snippetStore = remember { SnippetStore(context) }
    var snippets by remember { mutableStateOf(snippetStore.load()) }
    var snippetsOpen by remember { mutableStateOf(false) }

    val focusedAgent = remember(agents) {
        agents.firstOrNull { it.focused } ?: agents.firstOrNull()
    }
    var draft by rememberSaveable(focusedAgent?.paneId) { mutableStateOf("") }
    var lastDraftPane by remember { mutableStateOf<String?>(null) }
    var lastSavedDraft by remember(focusedAgent?.paneId) { mutableStateOf("") }
    var feed by remember(focusedAgent?.paneId) { mutableStateOf<ChatFeed?>(null) }
    var unavailable by remember(focusedAgent?.paneId) { mutableStateOf(false) }
    var inFlight by inFlightState
    val sending = inFlight?.landed == false
    val localSent = remember(focusedAgent?.paneId) { mutableStateListOf<String>() }
    val drafts = remember(api) { Drafts(context.applicationContext, api.origin) }
    // A focus change or leaving the tab cancels the debounced save below: the text so far is kept here.
    // The captured state is the old pane's, as `draft` is keyed by the pane.
    DisposableEffect(drafts, focusedAgent?.paneId) {
        val pane = focusedAgent?.paneId
        onDispose { if (pane != null && draft != lastSavedDraft) drafts.save(pane, draft) }
    }

    LaunchedEffect(focusedAgent?.paneId) {
        val pane = focusedAgent?.paneId ?: return@LaunchedEffect
        if (pane != lastDraftPane) {
            val restored = drafts.load(pane)
            lastSavedDraft = restored
            if (lastDraftPane != null || draft.isEmpty()) draft = restored
            lastDraftPane = pane
        }
    }
    LaunchedEffect(draft, focusedAgent?.paneId) {
        val pane = focusedAgent?.paneId ?: return@LaunchedEffect
        if (draft == lastSavedDraft) return@LaunchedEffect
        delay(400)
        drafts.save(pane, draft)
        lastSavedDraft = draft
    }
    // A landed send empties the field here, not in its own closure: the tab may have been left and
    // come back meanwhile, and then only this composition's field is the one shown.
    LaunchedEffect(inFlight) {
        val sent = inFlight?.takeIf { it.landed } ?: return@LaunchedEffect
        if (clearsField(focusedAgent?.paneId, draft, sent)) draft = ""
        inFlight = null
    }

    val copiedText = stringResource(R.string.copied)
    val voicePrompt = stringResource(R.string.voice_prompt)
    val voiceUnavailable = stringResource(R.string.voice_unavailable)
    val attachSending = stringResource(R.string.image_sending)
    val noApp = stringResource(R.string.no_app)
    val tooLarge = stringResource(R.string.file_too_large)
    val queuedToast = stringResource(R.string.chat_prompt_queued)
    var attachMenu by remember { mutableStateOf(false) }
    var promptQueue by promptQueueState
    var lastPaneId by remember { mutableStateOf<String?>(null) }
    var lastAgentStatus by remember { mutableStateOf<String?>(null) }
    var keysShown by rememberSaveable { mutableStateOf(false) }
    val keyStore = remember { KeyStore(context) }
    val quickKeys = remember(keys) { keys.ifEmpty { keyStore.load() } }
    val haptics = LocalHapticFeedback.current
    var searchOpen by rememberSaveable { mutableStateOf(false) }
    var chatQuery by rememberSaveable { mutableStateOf("") }

    fun copyToClipboard(label: String, text: String) {
        val cm = context.getSystemService(ClipboardManager::class.java)
        cm?.setPrimaryClip(ClipData.newPlainText(label, text))
        onSay(copiedText)
    }

    val voiceLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            val text = result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()
            if (!text.isNullOrBlank()) draft = if (draft.isBlank()) text else "$draft $text"
        }
    }

    val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        onSay(attachSending)
        work.launch {
            try {
                val jpeg = withContext(Dispatchers.Default) { shrink(context, uri) }
                api.sendImage(jpeg, "image/jpeg", focusedAgent?.paneId, secret.value)
            } catch (c: CancellationException) {
                throw c
            } catch (e: ApiError) {
                if (e.status == 401) onSignedOut() else onSay(e.message ?: "Error")
            } catch (e: Exception) {
                onSay(e.message ?: "Error")
            }
        }
    }

    val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        onSay(attachSending)
        work.launch {
            try {
                val (name, bytes) = withContext(Dispatchers.IO) { readFile(context, uri) }
                if (bytes == null) onSay(tooLarge) else api.sendFile(bytes, name, focusedAgent?.paneId, secret.value)
            } catch (c: CancellationException) {
                throw c
            } catch (e: ApiError) {
                if (e.status == 401) onSignedOut() else onSay(e.message ?: "Error")
            } catch (e: Exception) {
                onSay(e.message ?: "Error")
            }
        }
    }


    val latestStatus by rememberUpdatedState(focusedAgent?.status)

    // The chat's own refusal: without the terminal open (narrow Chat tab) Home's feed never asks for the secret.
    var chatRefused by remember { mutableStateOf<ApiError?>(null) }
    var pollError by remember(focusedAgent?.paneId) { mutableStateOf<String?>(null) }
    var pollRetry by remember { mutableIntStateOf(0) }
    val messages = Messages.current()

    // Poll structured chat transcript only while actively resumed and online.
    LaunchedEffect(api, focusedAgent?.paneId, secret.value, online, refused, pollRetry) {
        val paneId = focusedAgent?.paneId ?: return@LaunchedEffect
        if (!online || refused != null) {
            pollError = null
            return@LaunchedEffect
        }
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var rev: String? = feed?.revision
            var failures = 0
            while (true) {
                try {
                    when (val result = api.agentChat(paneId, rev, secret.value)) {
                        is ChatResult.Updated -> {
                            rev = result.feed.revision
                            feed = result.feed
                            unavailable = false
                        }
                        ChatResult.Unchanged -> unavailable = false
                        ChatResult.Unavailable -> {
                            unavailable = true
                            rev = null
                        }
                    }
                    failures = 0
                    pollError = null
                    chatRefused = null
                } catch (c: CancellationException) {
                    throw c
                } catch (e: Exception) {
                    if (signsOut(e)) {
                        onSignedOut()
                        return@repeatOnLifecycle
                    }
                    if (e is ApiError && e.code == "terminal_secret") {
                        chatRefused = e
                        secret.value = null
                        return@repeatOnLifecycle
                    }
                    failures += 1
                    if (failures >= CHAT_ERROR_AFTER) pollError = messages.describe(e)
                }
                delay(chatPollDelayMs(latestStatus, unavailable, Prefs.chatPollMode, failures))
            }
        }
    }

    val showTools = Prefs.chatShowTools
    val showNotes = Prefs.chatShowNotes
    val displayedItems: List<ChatItem> = remember(feed, unavailable, localSent.size, showTools, showNotes, searchOpen, chatQuery) {
        val current = feed
        val raw = if (!unavailable && current != null) current.messages else localSent.map { ChatItem.User(it) }
        filterChatItems(raw, showTools = showTools, query = if (searchOpen) chatQuery else "", showNotes = showNotes)
    }

    val itemKeys = remember(displayedItems) { chatItemKeys(displayedItems) }

    // Keyed on the last message, not the count: at the desktop's 60-message cap the count stops changing.
    LaunchedEffect(displayedItems.lastOrNull(), Prefs.chatAutoScroll) {
        if (Prefs.chatAutoScroll && displayedItems.isNotEmpty() && (!listState.canScrollForward || displayedItems.size <= 2)) {
            listState.animateScrollToItem(displayedItems.size - 1)
        }
    }

    fun sendText(text: String) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        val target = focusedAgent
        if (!online && target != null) {
            try {
                outbox.queue(trimmed, target)
                draft = ""
                drafts.save(target.paneId, "")
            } catch (e: QueueRefused) {
                onSay(e.message ?: "Error")
            }
            return
        }
        val sent = ChatInFlight(target?.paneId, text)
        inFlight = sent
        work.launch {
            var landed = false
            try {
                inputs.withLock {
                    val steps = typing(trimmed, enter = true)
                    if (target != null) api.typeInto(target.paneId, steps, secret.value)
                    else api.type(steps, secret.value)
                }
                localSent += trimmed
                if (target != null && clearsStoredDraft(drafts.load(target.paneId), sent)) drafts.save(target.paneId, "")
                landed = true
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                if (signsOut(e)) onSignedOut() else onSay(e.message ?: "Error")
            } finally {
                inFlight = if (landed) sent.copy(landed = true) else null
            }
        }
    }

    fun sendKey(input: Input) {
        work.launch {
            try {
                inputs.withLock {
                    if (focusedAgent != null) api.typeInto(focusedAgent.paneId, input, secret.value)
                    else api.type(input, secret.value)
                }
            } catch (c: CancellationException) {
                throw c
            } catch (e: ApiError) {
                if (e.status == 401) onSignedOut() else onSay(e.message ?: "Error")
            } catch (e: Exception) {
                onSay(e.message ?: "Error")
            }
        }
    }

    LaunchedEffect(focusedAgent?.paneId, focusedAgent?.status, online, refused) {
        val paneId = focusedAgent?.paneId
        val nextStatus = focusedAgent?.status
        if (paneId != lastPaneId) {
            lastPaneId = paneId
            lastAgentStatus = nextStatus
            return@LaunchedEffect
        }
        val prevStatus = lastAgentStatus
        lastAgentStatus = nextStatus
        if (paneId != null && online && refused == null && PromptQueueState.shouldAutoDispatch(prevStatus, nextStatus)) {
            val (nextPrompt, nextQueue) = promptQueue.popNext(paneId)
            if (nextPrompt != null) {
                promptQueue = nextQueue
                sendText(nextPrompt.text)
            }
        }
    }

    Column(Modifier.fillMaxSize().imePadding()) {
        // Unified compact header matching Terminal (tab dropdown + tools toggle + quick actions)
        Row(
            Modifier.fillMaxWidth().padding(end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TerminalTabDropdown(
                agents = agents,
                tabs = tabs,
                workspaces = workspaces,
                showHost = showHost,
                hostIds = hostIds,
                termBg = Palette.surfaceContainer,
                termInk = Palette.text,
                termMuted = Palette.muted,
                termBorder = Palette.outlineVariant,
                openAgent = onOpenAgent,
                focusTab = onFocusTab,
                renameTab = onRenameTab,
                newTab = onNewTab ?: {},
                modifier = Modifier.weight(1f),
                origin = origin.ifEmpty { api.origin },
                seenDone = seenDone,
                onMarkSeenDone = onMarkSeenDone,
                onToggleFavoriteAgent = onToggleFavoriteAgent,
                onDuplicateTab = onDuplicateTab,
                onCloseTab = onCloseTab,
                onDuplicateAgent = onDuplicateAgent,
                onCloseAgent = onCloseAgent,
            )
            DenseTouch {
                GlassIconButton(
                    Icons.Rounded.Build,
                    stringResource(if (showTools) R.string.chat_hide_tools else R.string.chat_show_tools),
                    { Prefs.setChatShowTools(context, !showTools) },
                    accent = showTools,
                    size = 30.dp,
                )
                GlassIconButton(
                    Icons.Rounded.Search,
                    stringResource(R.string.chat_search_action),
                    {
                        searchOpen = !searchOpen
                        if (!searchOpen) chatQuery = ""
                    },
                    accent = searchOpen,
                    size = 30.dp,
                )
                if (onOpenActivity != null) {
                    GlassIconButton(Icons.Rounded.Checklist, stringResource(R.string.dev_section_activity), onOpenActivity, size = 30.dp)
                }
                if (onNewTab != null) {
                    GlassIconButton(Icons.Rounded.Add, stringResource(R.string.new_tab_action), onNewTab, size = 30.dp)
                }
            }
        }

        if (searchOpen) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                OutlinedTextField(
                    value = chatQuery,
                    onValueChange = { chatQuery = it.take(120) },
                    modifier = Modifier.weight(1f),
                    placeholder = { Text(stringResource(R.string.chat_search_hint), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    leadingIcon = { Icon(Icons.Rounded.Search, null, tint = Palette.muted) },
                    trailingIcon = if (chatQuery.isNotEmpty()) {
                        { IconButton(onClick = { chatQuery = "" }) { Icon(Icons.Rounded.Close, stringResource(R.string.close), tint = Palette.muted) } }
                    } else null,
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    textStyle = MaterialTheme.typography.bodySmall,
                )
            }
        }

        val refusal = refused ?: chatRefused
        if (refusal != null) {
            if (refusal.code == "terminal_secret") {
                SecretForm { secret.value = it }
            } else {
                Box(Modifier.padding(12.dp)) { Banner(refusal.message ?: stringResource(R.string.not_answering)) }
            }
            return@Column
        }

        pollError?.let { error ->
            Box(Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) { Banner(error, retry = { pollRetry++ }) }
        }

        if (unavailable) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 4.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(Palette.surfaceContainer)
                    .border(Hairline, RoundedCornerShape(12.dp))
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    stringResource(R.string.chat_no_transcript),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = onOpenTerminal) {
                    Text(stringResource(R.string.open_terminal), color = Palette.accent)
                }
            }
        }

        // Conversation list + Jump-to-bottom button
        val canScrollDown by remember { derivedStateOf { listState.canScrollForward } }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (displayedItems.isEmpty()) {
                    item(key = "chat_empty") {
                        Empty(stringResource(R.string.chat_empty))
                    }
                }
                itemsIndexed(displayedItems, key = { index, _ -> itemKeys[index] }) { _, item ->
                    when (item) {
                        is ChatItem.User -> UserBubble(
                            text = item.text,
                            onResend = { draft = item.text },
                        )
                        is ChatItem.Assistant -> AssistantBubble(
                            text = item.text,
                            onCopy = { copyToClipboard("OFA Reply", item.text) },
                            onCopyCode = { code -> copyToClipboard("OFA Code", code) },
                        )
                        is ChatItem.Tool -> ToolPill(item)
                        is ChatItem.Note -> NotePill(item.text)
                    }
                }
            }
            if (canScrollDown && displayedItems.isNotEmpty()) {
                GlassIconButton(
                    icon = Icons.Rounded.ArrowDownward,
                    description = stringResource(R.string.chat_jump_bottom),
                    onClick = { scope.launch { listState.animateScrollToItem(displayedItems.lastIndex) } },
                    modifier = Modifier.align(Alignment.BottomEnd).padding(12.dp),
                    accent = true,
                    size = 38.dp,
                )
            }
        }

        // Quick action bar when agent is working or waiting for input
        when (focusedAgent?.status) {
            "working" -> {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 4.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Palette.good.copy(alpha = 0.12f))
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp, color = Palette.good)
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.chat_agent_working), style = MaterialTheme.typography.labelSmall, color = Palette.good, modifier = Modifier.weight(1f))
                    GlassChip(
                        stringResource(R.string.stop),
                        onClick = { sendKey(Input.Ctrl('c')) },
                        leading = { Icon(Icons.Rounded.Stop, null, Modifier.size(14.dp), tint = Palette.bad) },
                    )
                }
            }
            "blocked" -> {
                QuestionArea(
                    api,
                    secret.value,
                    focusedAgent.paneId,
                    asking = true,
                    revision = null,
                    answer = { failed, act ->
                        work.launch {
                            try {
                                inputs.withLock { act() }
                            } catch (c: CancellationException) {
                                throw c
                            } catch (e: ApiError) {
                                failed()
                                if (e.status == 401) onSignedOut() else onSay(e.message ?: "Error")
                            } catch (e: Exception) {
                                failed()
                                onSay(e.message ?: "Error")
                            }
                        }
                    },
                ) {}
            }
        }

        // Slash commands autocomplete when typing `/`
        val commands = remember(draft, Prefs.chatSlashSuggestions) {
            if (Prefs.chatSlashSuggestions) slashCommands(draft) else emptyList()
        }
        if (commands.isNotEmpty()) {
            LazyColumn(
                Modifier.fillMaxWidth().heightIn(max = 200.dp).padding(horizontal = 10.dp, vertical = 2.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                items(commands, key = { it.first }) { (command, about) ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .glass(MaterialTheme.shapes.small, Palette.raised, 2.dp)
                            .clickable { draft = "$command " }
                            .padding(horizontal = 12.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(command, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold, color = Palette.accent, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 140.dp))
                        Spacer(Modifier.width(10.dp))
                        Text(about, style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        IconButton(
                            onClick = { if (!sending) { sendText(command); draft = "" } },
                            modifier = Modifier.size(28.dp),
                        ) {
                            Icon(Icons.AutoMirrored.Filled.Send, stringResource(R.string.send), Modifier.size(14.dp), tint = Palette.accent)
                        }
                    }
                }
            }
        }

        // Compact separator-divided special keys opened by holding Send
        if (keysShown) {
            CompactKeysStrip(
                keys = quickKeys,
                ink = Palette.text,
                muted = Palette.muted,
                onClose = { keysShown = false },
                onExpandAll = onOpenAllKeys,
                onPress = { quick ->
                    if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    work.launch {
                        try {
                            inputs.withLock {
                                if (focusedAgent != null) api.typeInto(focusedAgent.paneId, quick.inputs(), secret.value)
                                else api.type(quick.inputs(), secret.value)
                            }
                        } catch (c: CancellationException) {
                            throw c
                        } catch (e: Exception) {
                            if (signsOut(e)) onSignedOut() else onSay(e.message ?: "Error")
                        }
                    }
                },
            )
        }

        val queued = promptQueue.items(focusedAgent?.paneId)
        if (queued.isNotEmpty() && focusedAgent != null) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 12.dp, vertical = 2.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(stringResource(R.string.chat_queue_label), style = MaterialTheme.typography.labelSmall, color = Palette.accent)
                queued.forEachIndexed { idx, entry ->
                    GlassChip(
                        label = entry.text.take(28),
                        onClick = { promptQueue = promptQueue.removeAt(focusedAgent.paneId, idx) },
                        leading = { Icon(Icons.Rounded.Close, null, Modifier.size(13.dp), tint = Palette.muted) },
                    )
                }
            }
        }

        HorizontalDivider(thickness = 1.dp, color = Palette.outlineVariant.copy(alpha = 0.4f))

        val fieldSource = remember { MutableInteractionSource() }
        val fieldFocused by fieldSource.collectIsFocusedAsState()
        val boxShape = MaterialTheme.shapes.medium
        val boxBorder = if (fieldFocused) Palette.accent.copy(alpha = 0.78f) else Palette.outlineVariant

        // Terminal-style composer: `+` and action icons sit inside the input box.
        Row(
            Modifier
                .fillMaxWidth()
                .padding(start = 8.dp, end = 8.dp, top = 6.dp, bottom = 6.dp + bottomClearance()),
            verticalAlignment = Alignment.Bottom,
        ) {
            Column(
                Modifier
                    .weight(1f)
                    .clip(boxShape)
                    .background(Palette.surfaceContainer)
                    .border(1.dp, boxBorder, boxShape),
            ) {
                BasicTextField(
                    value = draft,
                    onValueChange = { draft = it },
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 4.dp)
                        .heightIn(min = 42.dp),
                    minLines = if (Prefs.enterSends) 1 else 2,
                    maxLines = if (Prefs.enterSends) 1 else 6,
                    singleLine = Prefs.enterSends,
                    textStyle = MaterialTheme.typography.bodyMedium.copy(color = Palette.text),
                    cursorBrush = SolidColor(Palette.accent),
                    interactionSource = fieldSource,
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.Sentences,
                        imeAction = if (Prefs.enterSends) ImeAction.Send else ImeAction.Default,
                    ),
                    keyboardActions = KeyboardActions(onSend = { if (!sending) sendText(draft) }),
                    decorationBox = { inner ->
                        Box(Modifier.fillMaxWidth()) {
                            if (draft.isEmpty()) {
                                Text(
                                    text = stringResource(R.string.chat_input_hint),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = Palette.muted,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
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
                            Icon(Icons.Rounded.Add, stringResource(R.string.attach), Modifier.size(20.dp), tint = Palette.muted)
                        }
                        SaasMenu(expanded = attachMenu, onDismissRequest = { attachMenu = false }) {
                            DropdownMenuItem(
                                text = { Text(stringResource(if (Prefs.voiceLoop) R.string.voice_loop_on else R.string.voice_loop)) },
                                leadingIcon = { Icon(Icons.Rounded.GraphicEq, null, tint = if (Prefs.voiceLoop) Palette.accent else Palette.muted) },
                                onClick = {
                                    attachMenu = false
                                    val next = !Prefs.voiceLoop
                                    Prefs.setVoiceLoop(context, next)
                                    if (next && !Prefs.readAloud) Prefs.setReadAloud(context, true)
                                },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.snippets)) },
                                leadingIcon = { Icon(Icons.Rounded.Bookmarks, null, tint = Palette.muted) },
                                onClick = { attachMenu = false; snippetsOpen = true },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.send_image)) },
                                leadingIcon = { Icon(Icons.Rounded.Image, null, tint = Palette.muted) },
                                onClick = {
                                    attachMenu = false
                                    imagePicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                                },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.send_file)) },
                                leadingIcon = { Icon(Icons.Rounded.Description, null, tint = Palette.muted) },
                                onClick = {
                                    attachMenu = false
                                    try { filePicker.launch(arrayOf("*/*")) } catch (_: ActivityNotFoundException) { onSay(noApp) }
                                },
                            )
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    // Not while a send is going: the field may show its text again, which would go twice.
                    if (focusedAgent?.status == "working" && draft.isNotBlank() && !sending) {
                        IconButton(
                            onClick = {
                                val paneId = focusedAgent.paneId
                                val next = promptQueue.enqueue(paneId, draft)
                                if (next != promptQueue) {
                                    promptQueue = next
                                    draft = ""
                                    drafts.save(paneId, "")
                                    onSay(queuedToast)
                                }
                            },
                            modifier = Modifier.size(32.dp),
                        ) {
                            Icon(Icons.AutoMirrored.Rounded.PlaylistAdd, stringResource(R.string.chat_queue_action), Modifier.size(18.dp), tint = Palette.accent)
                        }
                    }
                    IconButton(
                        onClick = {
                            val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
                                putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                                putExtra(RecognizerIntent.EXTRA_PROMPT, voicePrompt)
                            }
                            try {
                                voiceLauncher.launch(intent)
                            } catch (_: ActivityNotFoundException) {
                                onSay(voiceUnavailable)
                            }
                        },
                        modifier = Modifier.size(32.dp),
                    ) {
                        Icon(Icons.Rounded.Mic, stringResource(R.string.voice_input), Modifier.size(18.dp), tint = Palette.muted)
                    }
                }
            }
            Spacer(Modifier.width(6.dp))
            GlassIconButton(
                icon = Icons.AutoMirrored.Filled.Send,
                description = stringResource(R.string.send),
                onClick = { if (!sending) sendText(draft) },
                onLongClick = {
                    if (Prefs.haptics) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    keysShown = !keysShown
                },
                accent = draft.isNotBlank(),
                size = 40.dp,
            )
        }
    }

    if (snippetsOpen) {
        SnippetsSheet(
            snippets = snippets,
            current = draft,
            fill = { draft = it; snippetsOpen = false },
            send = { if (!sending) sendText(it); snippetsOpen = false },
            change = {
                snippets = it
                snippetStore.save(it)
            },
            dismiss = { snippetsOpen = false },
        )
    }
}

@Composable
private fun UserBubble(text: String, onResend: () -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
        Column(horizontalAlignment = Alignment.End) {
            Box(
                Modifier
                    .widthIn(max = 310.dp)
                    .clip(RoundedCornerShape(18.dp, 18.dp, 4.dp, 18.dp))
                    .background(Palette.accentSoft)
                    .border(HudBorder, RoundedCornerShape(18.dp, 18.dp, 4.dp, 18.dp))
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            ) {
                SelectionContainer {
                    Text(text, style = MaterialTheme.typography.bodyMedium, color = Palette.text)
                }
            }
            Row(
                Modifier
                    .clip(RoundedCornerShape(8.dp))
                    .clickable(onClick = onResend)
                    .padding(horizontal = 6.dp, vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Replay, null, Modifier.size(12.dp), tint = Palette.muted)
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.chat_reuse_prompt), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
            }
        }
    }
}

@Composable
private fun AssistantBubble(
    text: String,
    onCopy: () -> Unit,
    onCopyCode: (String) -> Unit,
) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Start) {
        HudCard(
            modifier = Modifier.widthIn(max = 340.dp),
            accentEdge = FeatureHue.Chat.color,
        ) {
            MarkdownText(text = text, onCopyCode = onCopyCode)
            Spacer(Modifier.height(4.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                Row(
                    Modifier
                        .clip(RoundedCornerShape(8.dp))
                        .clickable(onClick = onCopy)
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Rounded.ContentCopy, null, Modifier.size(13.dp), tint = Palette.muted)
                    Spacer(Modifier.width(4.dp))
                    Text(stringResource(R.string.copy_text), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                }
            }
        }
    }
}

@Composable
private fun ToolPill(tool: ChatItem.Tool) {
    var expanded by remember(tool) { mutableStateOf(false) }
    val color = when (tool.outcome) {
        "done" -> Palette.good
        "failed" -> Palette.bad
        else -> Palette.warn
    }
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(Palette.surfaceContainerLow)
            .border(Hairline, RoundedCornerShape(10.dp))
            .clickable(enabled = tool.detail.isNotEmpty()) { expanded = !expanded }
            .padding(horizontal = 10.dp, vertical = 6.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Dot(color)
            Spacer(Modifier.width(8.dp))
            Text(
                tool.name,
                style = MaterialTheme.typography.labelSmall,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold,
                color = color,
            )
            if (tool.detail.isNotEmpty()) {
                Spacer(Modifier.width(8.dp))
                Text(
                    tool.detail,
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    color = Palette.muted,
                    maxLines = if (expanded) 8 else 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                    null,
                    Modifier.size(16.dp),
                    tint = Palette.muted,
                )
            }
        }
    }
}

@Composable
private fun NotePill(text: String) {
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Text(
            text,
            style = MaterialTheme.typography.labelSmall,
            fontFamily = FontFamily.Monospace,
            color = Palette.muted,
            modifier = Modifier
                .clip(RoundedCornerShape(50))
                .background(Palette.surfaceContainer)
                .border(Hairline, RoundedCornerShape(50))
                .padding(horizontal = 10.dp, vertical = 4.dp),
        )
    }
}
