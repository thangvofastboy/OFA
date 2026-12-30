package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

internal const val MAX_CONTROL_OUTPUT_CHARS = 4_000
private const val MAX_SESSION_NAME_CHARS = 64

data class RemoteWindowInfo(
    val id: Long,
    val title: String,
    val active: Boolean,
    val fullscreen: Boolean,
    val width: Int,
    val height: Int,
    val workspace: String?,
    val hosts: List<String>,
)

/** Parses the JSON returned by `ofa window list` (top-level array or `{windows: [...]}`). */
internal fun parseWindowList(reply: Relayed.Ran): List<RemoteWindowInfo> {
    val array: JSONArray = reply.list ?: reply.output.optJSONArray("windows") ?: return emptyList()
    return buildList {
        for (i in 0 until array.length()) {
            val item = array.optJSONObject(i) ?: continue
            val id = item.optLong("id", 0L)
            if (id <= 0L) continue
            val hostsArray = item.optJSONArray("hosts")
            val hosts = if (hostsArray == null) {
                emptyList()
            } else {
                buildList {
                    for (j in 0 until hostsArray.length()) {
                        val host = hostsArray.optJSONObject(j) ?: continue
                        val label = host.optString("label").ifBlank { host.optString("id") }
                        val status = host.optString("status")
                        if (label.isNotBlank()) {
                            add(if (status.isNotBlank()) "$label ($status)" else label)
                        }
                    }
                }
            }
            add(
                RemoteWindowInfo(
                    id = id,
                    title = item.optString("title").ifBlank { "Window $id" },
                    active = item.optBoolean("active", false),
                    fullscreen = item.optBoolean("fullscreen", false),
                    width = item.optDouble("width", 0.0).let { if (it.isNaN()) 0 else it.toInt() },
                    height = item.optDouble("height", 0.0).let { if (it.isNaN()) 0 else it.toInt() },
                    workspace = item.optString("workspace").takeIf { it.isNotBlank() && it != "null" },
                    hosts = hosts,
                ),
            )
        }
    }
}

internal fun windowNewArgs(session: String): List<String>? {
    val clean = session.trim()
    if (clean.isEmpty()) return listOf("window", "new")
    if (clean.length > MAX_SESSION_NAME_CHARS || clean.any { it.isISOControl() }) return null
    return listOf("window", "new", "--session", clean)
}

internal fun windowFocusArgs(id: Long): List<String>? =
    if (id > 0L) listOf("window", "focus", id.toString()) else null

internal fun windowCloseArgs(id: Long): List<String>? =
    if (id > 0L) listOf("window", "close", id.toString()) else null

/**
 * Splits a user-typed `ofa` command line into argv words with simple single/double quotes and
 * backslash escapes. Returns null for empty input, control chars, unclosed quotes, or over-limit.
 */
internal fun parseCommandWords(input: String): List<String>? {
    if (input.any { it.isISOControl() }) return null
    val words = mutableListOf<String>()
    val current = StringBuilder()
    var inWord = false
    var quote: Char? = null
    var escaped = false
    for (ch in input) {
        when {
            escaped -> {
                current.append(ch)
                inWord = true
                escaped = false
            }
            ch == '\\' && quote != '\'' -> {
                escaped = true
                inWord = true
            }
            quote != null -> {
                if (ch == quote) quote = null else current.append(ch)
            }
            ch == '\'' || ch == '"' -> {
                quote = ch
                inWord = true
            }
            ch.isWhitespace() -> {
                if (inWord) {
                    words.add(current.toString())
                    current.clear()
                    inWord = false
                }
            }
            else -> {
                current.append(ch)
                inWord = true
            }
        }
    }
    if (escaped || quote != null) return null
    if (inWord) words.add(current.toString())
    if (words.isEmpty() || words.size > MAX_CONTROL_WORDS) return null
    return words
}

internal fun formatControlOutput(reply: Relayed.Ran): String {
    val raw = when {
        reply.list != null -> reply.list.toString(2)
        reply.output.length() > 0 -> reply.output.toString(2)
        else -> "OK"
    }
    return if (raw.length <= MAX_CONTROL_OUTPUT_CHARS) raw
    else raw.take(MAX_CONTROL_OUTPUT_CHARS) + "\n…"
}

/** Remote windows/sessions picker (list, focus, new with optional session, confirmed close). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PcSessionsSection(
    api: Api,
    secret: String?,
    say: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var windows by remember { mutableStateOf<List<RemoteWindowInfo>>(emptyList()) }
    var sessionName by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var loaded by remember { mutableStateOf(false) }
    var loadError by remember { mutableStateOf<String?>(null) }
    var confirmStep by remember { mutableStateOf<ConfirmStep>(ConfirmStep.Idle) }

    suspend fun loadWindows() {
        loadError = null
        try {
            when (val reply = runControl(api, listOf("window", "list"), secret)) {
                is Relayed.Ran -> {
                    windows = parseWindowList(reply)
                    loaded = true
                }
                else -> relayedNote(reply)?.let {
                    loadError = it
                    say(it)
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            loadError = error.message ?: error.javaClass.simpleName
            error.message?.let(say)
        }
    }

    fun run(words: List<String>, ticket: String? = null, refreshAfter: Boolean = false) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val reply = runControl(api, words, secret, ticket)
                if (reply is Relayed.Ran) {
                    if (refreshAfter) loadWindows()
                } else {
                    val (next, note) = nextConfirmStep(words, reply)
                    confirmStep = next
                    note?.let(say)
                    if (reply is Relayed.Started && refreshAfter) loadWindows()
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                error.message?.let(say)
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(api.origin, secret) {
        loadWindows()
    }

    HudCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.pc_sessions_title),
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            IconButton(
                onClick = {
                    if (!busy) {
                        busy = true
                        scope.launch {
                            try {
                                loadWindows()
                            } finally {
                                busy = false
                            }
                        }
                    }
                },
                enabled = !busy,
            ) {
                Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh), tint = Palette.muted)
            }
        }
        Spacer(Modifier.height(6.dp))
        loadError?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.bad) }
        if (!loaded) {
            if (loadError == null) {
                Text(stringResource(R.string.pc_sessions_loading), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        } else if (windows.isEmpty()) {
            Text(stringResource(R.string.pc_sessions_empty), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                windows.forEach { win ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Dot(if (win.active) Palette.good else Palette.muted)
                        Column(Modifier.weight(1f)) {
                            Text(
                                win.title,
                                fontWeight = if (win.active) FontWeight.SemiBold else FontWeight.Medium,
                                color = if (win.active) Palette.accent else Palette.text,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            val detail = buildList {
                                add("#${win.id}")
                                if (win.width > 0 && win.height > 0) add("${win.width}×${win.height}")
                                win.workspace?.let(this::add)
                                if (win.hosts.isNotEmpty()) add(win.hosts.joinToString(", "))
                            }.joinToString(" · ")
                            Text(
                                detail,
                                style = MaterialTheme.typography.labelSmall,
                                color = Palette.muted,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        OutlinedButton(
                            onClick = { windowFocusArgs(win.id)?.let { run(it, refreshAfter = true) } },
                            enabled = !busy,
                        ) {
                            Text(stringResource(R.string.pc_sessions_focus))
                        }
                        IconButton(
                            onClick = { windowCloseArgs(win.id)?.let { run(it, refreshAfter = true) } },
                            enabled = !busy,
                        ) {
                            Icon(Icons.Rounded.Close, stringResource(R.string.pc_sessions_close), tint = Palette.bad)
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedTextField(
                value = sessionName,
                onValueChange = { sessionName = it.take(MAX_SESSION_NAME_CHARS) },
                modifier = Modifier.weight(1f),
                singleLine = true,
                placeholder = { Text(stringResource(R.string.pc_sessions_new_hint)) },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = {
                    windowNewArgs(sessionName)?.let {
                        sessionName = ""
                        run(it, refreshAfter = true)
                    }
                }),
            )
            Button(
                onClick = {
                    windowNewArgs(sessionName)?.let {
                        sessionName = ""
                        run(it, refreshAfter = true)
                    }
                },
                enabled = !busy && windowNewArgs(sessionName) != null,
            ) {
                Icon(Icons.Rounded.Add, null, Modifier.size(16.dp))
                Spacer(Modifier.size(4.dp))
                Text(stringResource(R.string.pc_sessions_new))
            }
        }
    }

    RemoteConfirmDialog(
        step = confirmStep,
        busy = busy,
        onConfirm = { ask -> run(ask.words, ticket = ask.confirm.ticket, refreshAfter = true) },
        onReask = { reask -> run(reask.words, refreshAfter = true) },
        onDismiss = { confirmStep = ConfirmStep.Idle },
    )
}

/** Bounded `ofa` command runner relayed through `/api/control`, with remote confirm support. */
@Composable
fun PcCommandRunnerSection(
    api: Api,
    secret: String?,
    say: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var input by remember { mutableStateOf("") }
    var output by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var confirmStep by remember { mutableStateOf<ConfirmStep>(ConfirmStep.Idle) }
    val badCommandText = stringResource(R.string.pc_cmd_invalid)
    val startedText = stringResource(R.string.pc_cmd_started)
    val queuedText = stringResource(R.string.pc_cmd_queued)

    fun execute(words: List<String>, ticket: String? = null) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                when (val reply = runControl(api, words, secret, ticket)) {
                    is Relayed.Ran -> {
                        confirmStep = ConfirmStep.Idle
                        output = formatControlOutput(reply)
                    }
                    is Relayed.Started -> {
                        confirmStep = ConfirmStep.Idle
                        output = if (reply.queued) queuedText else startedText
                    }
                    else -> {
                        val (next, note) = nextConfirmStep(words, reply)
                        confirmStep = next
                        note?.let {
                            output = it
                            say(it)
                        }
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val msg = error.message
                output = msg
                msg?.let(say)
            } finally {
                busy = false
            }
        }
    }

    fun submit() {
        val words = parseCommandWords(input)
        if (words == null) {
            say(badCommandText)
            return
        }
        execute(words)
    }

    HudCard {
        Text(
            stringResource(R.string.pc_cmd_title),
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(Modifier.height(8.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedTextField(
                value = input,
                onValueChange = { input = it.take(512) },
                modifier = Modifier.weight(1f),
                singleLine = true,
                placeholder = { Text(stringResource(R.string.pc_cmd_hint)) },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(onSend = { submit() }),
            )
            Button(onClick = ::submit, enabled = !busy && input.isNotBlank()) {
                Icon(Icons.Rounded.PlayArrow, null, Modifier.size(16.dp))
                Spacer(Modifier.size(4.dp))
                Text(stringResource(R.string.pc_cmd_run))
            }
        }
        output?.let { text ->
            Spacer(Modifier.height(8.dp))
            Text(
                text,
                style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                color = Palette.text,
            )
        }
    }

    RemoteConfirmDialog(
        step = confirmStep,
        busy = busy,
        onConfirm = { ask -> execute(ask.words, ticket = ask.confirm.ticket) },
        onReask = { reask -> execute(reask.words) },
        onDismiss = { confirmStep = ConfirmStep.Idle },
    )
}
