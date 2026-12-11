package io.github.thangvofastboy.ofa.remote

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.rounded.Bookmarks
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

private const val CHAT_POLL_MS = 1_500L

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
    onOpenAgent: (Agent) -> Unit,
    onOpenTerminal: () -> Unit,
    onSay: (String) -> Unit,
    onSignedOut: () -> Unit,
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
    var feed by remember(focusedAgent?.paneId) { mutableStateOf<ChatFeed?>(null) }
    var unavailable by remember(focusedAgent?.paneId) { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    val localSent = remember(focusedAgent?.paneId) { mutableStateListOf<String>() }

    LaunchedEffect(focusedAgent?.paneId) {
        val pane = focusedAgent?.paneId ?: return@LaunchedEffect
        if (pane != lastDraftPane) {
            val restored = Drafts.get(api.origin, pane)
            if (lastDraftPane != null || draft.isEmpty()) draft = restored
            lastDraftPane = pane
        }
    }
    LaunchedEffect(draft, focusedAgent?.paneId) {
        val pane = focusedAgent?.paneId ?: return@LaunchedEffect
        delay(400)
        Drafts.save(context.applicationContext, api.origin, pane, draft)
    }

    val copiedText = stringResource(R.string.copied)
    val voicePrompt = stringResource(R.string.voice_prompt)
    val voiceUnavailable = stringResource(R.string.voice_unavailable)
    val voiceLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            val text = result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()
            if (!text.isNullOrBlank()) draft = if (draft.isBlank()) text else "$draft $text"
        }
    }

    var structuredPrompt by remember { mutableStateOf<AgentPrompt?>(null) }
    var promptBusy by remember { mutableStateOf(false) }
    var promptUnsupported by remember(api.origin) { mutableStateOf(false) }

    // Poll structured chat transcript while screen is visible and online.
    LaunchedEffect(api, focusedAgent?.paneId, secret.value, online, refused) {
        val paneId = focusedAgent?.paneId ?: return@LaunchedEffect
        if (!online || refused != null) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            var rev: String? = feed?.revision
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
                } catch (c: CancellationException) {
                    throw c
                } catch (e: ApiError) {
                    if (e.status == 401) {
                        onSignedOut()
                        return@repeatOnLifecycle
                    }
                    if (e.code == "terminal_secret") {
                        secret.value = null
                        return@repeatOnLifecycle
                    }
                } catch (_: Exception) {
                }
                delay(CHAT_POLL_MS)
            }
        }
    }

    LaunchedEffect(api, focusedAgent?.paneId, focusedAgent?.status, secret.value, online, refused, promptUnsupported) {
        if (refused != null || !shouldPollPrompt(focusedAgent, online, promptUnsupported)) {
            structuredPrompt = null
            return@LaunchedEffect
        }
        val paneId = focusedAgent?.paneId ?: return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                try {
                    when (val result = api.prompt(paneId, secret.value)) {
                        PromptResult.Unsupported -> {
                            promptUnsupported = true
                            structuredPrompt = null
                            return@repeatOnLifecycle
                        }
                        is PromptResult.Found -> structuredPrompt = result.prompt
                    }
                } catch (c: CancellationException) {
                    throw c
                } catch (e: ApiError) {
                    if (e.status == 401) {
                        onSignedOut()
                        return@repeatOnLifecycle
                    }
                    if (e.code == "terminal_secret") {
                        secret.value = null
                        return@repeatOnLifecycle
                    }
                } catch (_: Exception) {
                }
                delay(CHAT_POLL_MS)
            }
        }
    }

    val displayedItems: List<ChatItem> = remember(feed, unavailable, localSent.size) {
        val current = feed
        if (!unavailable && current != null) current.messages
        else localSent.map { ChatItem.User(it) }
    }

    LaunchedEffect(displayedItems.size) {
        if (displayedItems.isNotEmpty()) {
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
                Drafts.clear(context.applicationContext, api.origin, target.paneId)
            } catch (e: QueueRefused) {
                onSay(e.message ?: "Error")
            }
            return
        }
        sending = true
        scope.launch {
            try {
                inputs.withLock {
                    val steps = typing(trimmed, enter = true)
                    if (target != null) steps.forEach { api.typeInto(target.paneId, it, secret.value) }
                    else steps.forEach { api.type(it, secret.value) }
                }
                localSent += trimmed
                if (text == draft) {
                    draft = ""
                    if (target != null) Drafts.clear(context.applicationContext, api.origin, target.paneId)
                }
            } catch (c: CancellationException) {
                throw c
            } catch (e: ApiError) {
                if (e.status == 401) onSignedOut() else onSay(e.message ?: "Error")
            } catch (e: Exception) {
                onSay(e.message ?: "Error")
            } finally {
                sending = false
            }
        }
    }

    fun sendKey(input: Input) {
        scope.launch {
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

    Column(Modifier.fillMaxSize().imePadding()) {
        // Agent strip + Terminal switch pill
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f)) {
                AgentStrip(agents, tabs, open = onOpenAgent, origin = api.origin)
            }
            Spacer(Modifier.width(6.dp))
            GlassChip(
                stringResource(R.string.tab_terminal),
                onClick = onOpenTerminal,
                leading = { Icon(Icons.Rounded.Terminal, null, Modifier.size(15.dp), tint = Palette.accent) },
            )
        }

        // Focused agent telemetry bar
        focusedAgent?.let { agent ->
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                StatusPill(agent.status.uppercase(), statusColor(agent.status), dot = true)
                Text(
                    agent.title ?: agent.label,
                    style = MaterialTheme.typography.labelSmall,
                    color = Palette.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                claude?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        color = Palette.accent,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        if (refused != null) {
            if (refused.code == "terminal_secret") {
                SecretForm { secret.value = it }
            } else {
                Box(Modifier.padding(12.dp)) { Banner(refused.message ?: stringResource(R.string.not_answering)) }
            }
            return@Column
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

        // Conversation list
        LazyColumn(
            state = listState,
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (displayedItems.isEmpty()) {
                item(key = "chat_empty") {
                    Empty(stringResource(R.string.chat_empty))
                }
            }
            itemsIndexed(displayedItems, key = { index, item -> "$index:${item.hashCode()}" }) { _, item ->
                when (item) {
                    is ChatItem.User -> UserBubble(item.text)
                    is ChatItem.Assistant -> AssistantBubble(item.text) {
                        val cm = context.getSystemService(ClipboardManager::class.java)
                        cm?.setPrimaryClip(ClipData.newPlainText("OFA Reply", item.text))
                        onSay(copiedText)
                    }
                    is ChatItem.Tool -> ToolPill(item)
                    is ChatItem.Note -> NotePill(item.text)
                }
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
                val activePrompt = structuredPrompt
                val activePane = focusedAgent.paneId
                if (activePrompt != null) {
                    QuestionCard(
                        prompt = activePrompt,
                        busy = promptBusy,
                        onChoose = { choice, text ->
                            promptBusy = true
                            scope.launch {
                                try {
                                    inputs.withLock {
                                        api.answerPrompt(activePane, activePrompt, choice, text, secret.value)
                                    }
                                    structuredPrompt = null
                                } catch (c: CancellationException) {
                                    throw c
                                } catch (e: ApiError) {
                                    if (e.status == 401) onSignedOut() else onSay(e.message ?: "Error")
                                } catch (e: Exception) {
                                    onSay(e.message ?: "Error")
                                } finally {
                                    promptBusy = false
                                }
                            }
                        },
                    )
                } else {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 12.dp, vertical = 4.dp),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        listOf("Yes", "No", "1", "2", "Continue").forEach { choice ->
                            GlassChip(choice, onClick = { sendText(choice) })
                        }
                        GlassChip("Esc", onClick = { sendKey(Input.Key("escape")) })
                    }
                }
            }
        }

        // Slash commands & quick controls strip
        Row(
            Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 12.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf("/clear", "/compact", "/status", "/model").forEach { cmd ->
                GlassChip(cmd, onClick = { sendText(cmd) }, monospace = true)
            }
            GlassChip("Ctrl+C", onClick = { sendKey(Input.Ctrl('c')) }, monospace = true)
            GlassChip("Esc", onClick = { sendKey(Input.Key("escape")) }, monospace = true)
        }

        // Composer row (kept clear of floating GlassTabs via bottomClearance())
        Row(
            Modifier
                .fillMaxWidth()
                .padding(start = 10.dp, end = 10.dp, top = 4.dp, bottom = 6.dp + bottomClearance()),
            verticalAlignment = Alignment.Bottom,
        ) {
            IconButton(onClick = { snippetsOpen = true }, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.Bookmarks, stringResource(R.string.snippets), tint = Palette.muted)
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
                modifier = Modifier.size(40.dp),
            ) {
                Icon(Icons.Rounded.Mic, stringResource(R.string.voice_input), tint = Palette.muted)
            }
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                modifier = Modifier.weight(1f),
                placeholder = { Text(stringResource(R.string.chat_input_hint), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                maxLines = 4,
                shape = RoundedCornerShape(18.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = Palette.accent,
                    unfocusedBorderColor = Palette.outlineVariant,
                    focusedContainerColor = Palette.surfaceContainer,
                    unfocusedContainerColor = Palette.surfaceContainer,
                ),
            )
            Spacer(Modifier.width(6.dp))
            GlassIconButton(
                icon = Icons.AutoMirrored.Filled.Send,
                description = stringResource(R.string.send),
                onClick = { if (!sending) sendText(draft) },
                accent = draft.isNotBlank(),
                size = 42.dp,
            )
        }
    }

    if (snippetsOpen) {
        SnippetsSheet(
            snippets = snippets,
            current = draft,
            fill = { draft = it; snippetsOpen = false },
            send = { sendText(it); snippetsOpen = false },
            change = {
                snippets = it
                snippetStore.save(it)
            },
            dismiss = { snippetsOpen = false },
        )
    }
}

@Composable
private fun UserBubble(text: String) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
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
    }
}

@Composable
private fun AssistantBubble(text: String, onCopy: () -> Unit) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Start) {
        HudCard(
            modifier = Modifier.widthIn(max = 340.dp),
            accentEdge = Palette.accent,
        ) {
            SelectionContainer {
                Text(text, style = MaterialTheme.typography.bodyMedium, color = Palette.text)
            }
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
    val color = when (tool.outcome) {
        "done" -> Palette.good
        "failed" -> Palette.bad
        else -> Palette.warn
    }
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(Palette.surfaceContainerLow)
            .border(Hairline, RoundedCornerShape(10.dp))
            .padding(horizontal = 10.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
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
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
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
