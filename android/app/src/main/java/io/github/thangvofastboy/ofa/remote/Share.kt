package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream

/** The most text one share puts into a prompt, in UTF-16 units: sixteen pieces of [MAX_TEXT]. */
internal const val MAX_SHARE_TEXT = 4096

/** What an intent from another app asks for. */
internal enum class ShareKind { Text, Image, Unsupported }

private val IMAGE_TYPES = setOf("image/jpeg", "image/jpg", "image/png", "image/webp", "image/gif", "image/bmp", "image/heic", "image/heif")

/**
 * What `ShareActivity` may do with an intent. It is exported, so another app can start it directly
 * without passing the manifest's filter: the action, type, extras and URI scheme are all checked
 * again here. `streamScheme` is the scheme of `EXTRA_STREAM`; only `content` is read, because
 * `ContentResolver` would also open a `file:` URI, which could name this app's own private files.
 */
internal fun shareKind(action: String?, type: String?, hasText: Boolean, streamScheme: String?): ShareKind {
    if (action != "android.intent.action.SEND") return ShareKind.Unsupported
    val mime = type?.substringBefore(';')?.trim()?.lowercase()
    return when {
        mime == "text/plain" && hasText -> ShareKind.Text
        mime != null && mime in IMAGE_TYPES && streamScheme.equals("content", ignoreCase = true) -> ShareKind.Image
        else -> ShareKind.Unsupported
    }
}

/** Every run of whitespace, line breaks and control characters, which would reach the prompt as keys. */
private val SPACING = Regex("""[\s\p{Cc}  ]+""")

/** `shown` is the cleaned text; `inputs` are the pieces typed, none longer than [MAX_TEXT]. */
internal class SharedText(val shown: String, val inputs: List<Input.Text>, val clipped: Boolean)

/**
 * Shared text as prompt input. A page can put anything in it, so line breaks and every other
 * control character become plain spaces: nothing in it can press Enter or Escape for the user.
 * The length is capped before it is split into pieces. Null when nothing is left to send.
 */
internal fun sharedText(raw: CharSequence?): SharedText? {
    val flat = raw?.toString()?.clip(MAX_SHARE_TEXT * 4)?.replace(SPACING, " ")?.trim().orEmpty()
    if (flat.isEmpty()) return null
    val capped = flat.clip(MAX_SHARE_TEXT).trim()
    val inputs = replyInputs(capped).filterIsInstance<Input.Text>()
    return if (inputs.isEmpty()) null else SharedText(capped, inputs, flat.length > capped.length)
}

/**
 * The computers to offer, the one opened last first and the rest by name. One computer needs no
 * choice, none means nothing is paired.
 */
internal fun shareComputers(servers: List<Server>, lastOrigin: String?): List<Server> =
    servers.sortedWith(compareByDescending<Server> { it.origin == lastOrigin }.thenBy(String.CASE_INSENSITIVE_ORDER) { it.label })

/** A piece failed after it may have left the phone; it counts as delivered, so it is never typed again. */
internal class MaybeTyped(cause: Exception) : Exception(cause.message, cause)

/**
 * Types `chunks` from `from` on, calling `typed` with the count delivered after each, so a retry
 * carries on from it and nothing is typed twice. `check` runs before each piece and its failure
 * types nothing. A piece that fails once it may have left ([mayHaveTyped]), or is cancelled in
 * flight, counts as delivered and `uncertain` is called, so the user can be told to check the
 * prompt even when the screen that asked is gone; the failure comes back as [MaybeTyped]. `stop` is asked before each piece; true ends the run early and the result is false.
 */
internal suspend fun typeChunks(
    chunks: List<Input>,
    from: Int,
    type: suspend (Input) -> Unit,
    stop: () -> Boolean = { false },
    check: suspend () -> Unit = {},
    uncertain: () -> Unit = {},
    typed: (Int) -> Unit,
): Boolean {
    for (index in from until chunks.size) {
        // Asked between pieces only: a piece in flight is always finished, never cut in two.
        if (stop()) return false
        check()
        try {
            type(chunks[index])
        } catch (cancelled: CancellationException) {
            typed(index + 1)
            uncertain()
            throw cancelled
        } catch (failure: Exception) {
            if (!mayHaveTyped(failure)) throw failure
            typed(index + 1)
            uncertain()
            throw MaybeTyped(failure)
        }
        typed(index + 1)
    }
    return true
}

private sealed interface Shared {
    data class Words(val text: SharedText) : Shared
    data class Picture(val uri: Uri) : Shared
    /** A picture whose provider type is still to be read, off the main thread. */
    data class Pending(val action: String?, val uri: Uri, val declared: String?) : Shared
    data class Refused(@StringRes val why: Int) : Shared
}

/** The agent is waiting on a menu, or gone, so a typed key would answer the wrong thing. */
private class AgentBlocked : Exception()

/** A picture that cannot be sent; `why` is its message. */
private class PictureRefused(@StringRes val why: Int) : Exception()

/** The most a shared picture may take from the provider, in bytes, before it is decoded. */
internal const val MAX_SHARE_PICTURE = 20 * 1024 * 1024

/** What an agent's state makes unsafe to type into: a blocked one reads the first key as its menu's answer. */
internal fun shareBlocked(status: String): Boolean = status == "blocked"

/** All of `source`, or null once it holds more than `limit` bytes; never buffers more than `limit` plus one read. */
internal fun readBounded(source: InputStream, limit: Int): ByteArray? {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (true) {
        val read = source.read(buffer)
        if (read < 0) return out.toByteArray()
        if (out.size() + read > limit) return null
        out.write(buffer, 0, read)
    }
}

/** The intent's content, without any blocking call; a picture waits in [Shared.Pending] for its type. */
private fun readShare(intent: Intent): Shared = try {
    val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)
    val uri = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
    val declared = intent.type
    if (uri != null && declared?.startsWith("image/", ignoreCase = true) == true) {
        Shared.Pending(intent.action, uri, declared)
    } else if (shareKind(intent.action, declared, text != null, uri?.scheme) == ShareKind.Text) {
        sharedText(text)?.let(Shared::Words) ?: Shared.Refused(R.string.share_empty)
    } else {
        Shared.Refused(R.string.share_unsupported)
    }
} catch (_: Exception) {
    Shared.Refused(R.string.share_unsupported)
}

/**
 * The provider's own type is the one to trust for a picture, as the sender may only say a wildcard image type.
 * Reads it with a blocking call: run it off the main thread.
 */
private fun settle(context: Context, pending: Shared.Pending): Shared = try {
    val type = runCatching { context.contentResolver.getType(pending.uri) }.getOrNull() ?: pending.declared
    if (shareKind(pending.action, type, false, pending.uri.scheme) == ShareKind.Image) Shared.Picture(pending.uri) else Shared.Refused(R.string.share_unsupported)
} catch (_: Exception) {
    Shared.Refused(R.string.share_unsupported)
}

/** Decodes `bytes` no larger than [IMAGE_SIDE] a side and compresses to JPEG; null when they are not a picture. */
private fun shrinkBytes(bytes: ByteArray): ByteArray? {
    val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
    android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    val options = android.graphics.BitmapFactory.Options().apply { inSampleSize = sampleFor(bounds.outWidth, bounds.outHeight) }
    // The turn is read first, so no bitmap is held while it is.
    val degrees = exifRotation(ByteArrayInputStream(bytes))
    val decoded = android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return null
    return jpegOf(decoded, degrees)
}

/**
 * The picture as a JPEG the computer takes. The provider is read once, through the content
 * resolver, into a buffer of at most [MAX_SHARE_PICTURE]; the decode works from that buffer.
 */
private suspend fun pictureBytes(context: Context, uri: Uri): ByteArray {
    val jpeg = try {
        val source = withContext(Dispatchers.IO) {
            val stream = context.contentResolver.openInputStream(uri) ?: throw PictureRefused(R.string.share_unreadable)
            stream.use { readBounded(it, MAX_SHARE_PICTURE) }
        } ?: throw PictureRefused(R.string.share_too_large)
        withContext(Dispatchers.Default) { shrinkBytes(source) } ?: throw PictureRefused(R.string.share_unreadable)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (refused: PictureRefused) {
        throw refused
    } catch (_: OutOfMemoryError) {
        throw PictureRefused(R.string.share_too_large)
    } catch (_: Exception) {
        // Includes a SecurityException from a URI the sender did not grant.
        throw PictureRefused(R.string.share_unreadable)
    }
    if (jpeg.size > MAX_UPLOAD) throw PictureRefused(R.string.share_too_large)
    return jpeg
}

/** What a send has done so far; it outlives the agent step, so going Back mid-send cannot type a piece twice. */
private class SendState {
    var busy by mutableStateOf(false)
    var delivered by mutableIntStateOf(0)
    /** Cancel was asked: the send ends after the piece in flight. */
    var stopRequested by mutableStateOf(false)
    /** The last piece counted may be in the prompt or not: the send failed or was cancelled while it was in flight. */
    var maybeTyped by mutableStateOf(false)
    var key: Pair<String, String>? = null
}

/**
 * Opened from another app's Share menu: the text or picture goes into an agent's prompt on one of
 * the paired computers. Nothing is sent until the user picks an agent and taps Send, and shared text is typed
 * without Enter.
 */
class ShareActivity : FragmentActivity() {
    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(Language.wrap(newBase))

    // The manifest keeps uiMode changes in-process, so Follow system repaints here.
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        Palette.followSystem(newConfig)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // A system restore inside the sender's task (Exit cannot remove it) is not the user opening OFA.
        if (savedInstanceState != null && AppExit.exited(this)) {
            finish()
            return
        }
        AppExit.resume(this)
        Palette.load(applicationContext)
        Palette.followSystem(resources.configuration)
        enableEdgeToEdge(statusBarStyle = followingBars(), navigationBarStyle = followingBars())
        Prefs.load(applicationContext)
        val store = Store(applicationContext)
        val first = readShare(intent)
        setContent {
            OfaTheme {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    Locked { ShareScreen(store, first, close = ::finish, openApp = {
                        // Its own task: opened inside the sender's, Back would return into the sender's app.
                        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                        finish()
                    }) }
                }
            }
        }
    }

    // Left in the sender's task across Exit, it closes when the user comes back to it.
    override fun onResume() {
        super.onResume()
        if (AppExit.exited(this)) finish()
    }

    // Exit while it is shown comes from the notification shade, which takes the focus and gives it back.
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && AppExit.exited(this)) finish()
    }
}

@Composable
private fun ShareScreen(store: Store, first: Shared, close: () -> Unit, openApp: () -> Unit) {
    val context = LocalContext.current
    var shared by remember { mutableStateOf(first) }
    // Reading a provider's type blocks, so it waits for a background thread.
    LaunchedEffect(first) {
        if (first is Shared.Pending) shared = withContext(Dispatchers.IO) { settle(context, first) }
    }
    val sending = remember { SendState() }
    // Keystore may stall, so the pairings are read off the main thread.
    val loaded by produceState<List<Server>?>(null) {
        value = withContext(Dispatchers.IO) { shareComputers(store.load(), store.last()?.origin) }
    }
    val servers = loaded.orEmpty()
    var picked by remember { mutableStateOf<Server?>(null) }
    val server = servers.singleOrNull() ?: picked
    BackHandler(picked != null && servers.size > 1 && !sending.busy) { picked = null }
    // Back mid-send stops it after the piece in flight, which is the only clean cut; a picture is one request.
    val canStop = sending.busy && shared is Shared.Words
    BackHandler(sending.busy) { if (canStop) sending.stopRequested = true }
    Column(
        Modifier.fillMaxSize().background(Palette.canvas).safeDrawingPadding().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(stringResource(R.string.share_title), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
        when {
            shared is Shared.Refused -> Banner(stringResource((shared as Shared.Refused).why))
            shared is Shared.Pending || loaded == null -> Loading()
            servers.isEmpty() -> {
                Banner(stringResource(R.string.share_no_computer))
                Button(onClick = openApp, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.share_open_app)) }
            }
            server == null -> {
                Text(stringResource(R.string.share_pick_computer), color = Palette.muted)
                LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(servers, key = { it.origin }) { computer ->
                        Panel(Modifier.clickable(role = Role.Button) { picked = computer }) {
                            Text(computer.label, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
            else -> AgentStep(server, shared, sending, close)
        }
        // Nearly no weight, so a long agent list keeps the room and Send stays on screen.
        Spacer(Modifier.weight(0.001f))
        TextButton(
            onClick = { if (sending.busy) sending.stopRequested = true else close() },
            enabled = !sending.busy || (canStop && !sending.stopRequested),
            modifier = Modifier.align(Alignment.End),
        ) { Text(stringResource(if (sending.busy) R.string.share_stop else R.string.cancel)) }
    }
}

@Composable
private fun Loading(size: Dp = 28.dp) {
    val label = stringResource(R.string.share_loading)
    CircularProgressIndicator(Modifier.size(size).semantics { contentDescription = label }, strokeWidth = 2.dp)
}

@Composable
private fun ColumnScope.AgentStep(server: Server, shared: Shared, sending: SendState, close: () -> Unit) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val messages = Messages.current()
    val needsUpdate = stringResource(R.string.needs_update)
    val api = remember(server) { Api(server.origin, server.token) }
    var agents by remember(server) { mutableStateOf<Agents?>(null) }
    var failure by remember(server) { mutableStateOf<String?>(null) }
    var reload by remember(server) { mutableIntStateOf(0) }
    // The secret lives in memory only, for this computer and this screen.
    var secret by remember(server) { mutableStateOf<String?>(null) }
    var needSecret by remember(server) { mutableStateOf(false) }
    var target by remember(server) { mutableStateOf<Agent?>(null) }
    // The agent chosen by a tap; nothing is typed until Send.
    var chosen by remember(server) { mutableStateOf<String?>(null) }
    var stoppedAt by remember(server) { mutableStateOf<Int?>(null) }

    fun describe(error: Exception): String = when {
        error is PictureRefused -> resources.getString(error.why)
        error is AgentBlocked -> resources.getString(R.string.share_blocked_now)
        error is ApiError && error.status == 404 -> needsUpdate
        else -> messages.describe(error)
    }

    // Reading the list sends nothing into a terminal, so it may start before the unlock.
    LaunchedEffect(server, reload) {
        failure = null
        try {
            agents = api.agents()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            failure = describe(error)
        }
    }

    // Only the Send button, or the secret's form, ever calls this.
    fun send(agent: Agent) {
        if (sending.busy || shareBlocked(agent.status)) return
        // A resumed send belongs to the agent it began on.
        val key = server.origin to agent.paneId
        if (key != sending.key) sending.delivered = 0
        sending.key = key
        target = agent
        sending.busy = true
        sending.stopRequested = false
        stoppedAt = null
        failure = null
        sending.maybeTyped = false
        scope.launch {
            try {
                // Asked again before every piece: a working agent can open a permission menu mid-send.
                // A refusal keeps `delivered`, so choosing the agent again resumes.
                suspend fun stillOpen() {
                    val fresh = api.agents().also { agents = it }.agents.firstOrNull { it.paneId == agent.paneId }
                    if (fresh == null || shareBlocked(fresh.status)) throw AgentBlocked()
                }
                when (shared) {
                    is Shared.Words -> {
                        val finished = typeChunks(
                            shared.text.inputs,
                            sending.delivered,
                            { api.typeInto(agent.paneId, it, secret) },
                            { sending.stopRequested },
                            { stillOpen() },
                            { sending.maybeTyped = true },
                        ) { sending.delivered = it }
                        if (!finished) {
                            // Stopped on request: say what is already in the prompt, stay open so Send can resume.
                            stoppedAt = sending.delivered
                            return@launch
                        }
                    }
                    is Shared.Picture -> {
                        val jpeg = pictureBytes(context, shared.uri)
                        stillOpen()
                        api.sendImage(jpeg, "image/jpeg", agent.paneId, secret)
                    }
                    is Shared.Pending, is Shared.Refused -> return@launch
                }
                val done = if (shared is Shared.Words) R.string.share_sent_text else R.string.share_sent_picture
                Toast.makeText(context.applicationContext, resources.getString(done, agent.label), Toast.LENGTH_LONG).show()
                close()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val cause = (error as? MaybeTyped)?.cause as? Exception ?: error
                if (cause is ApiError && cause.status == 403 && cause.code == "terminal_secret") needSecret = true else failure = describe(cause)
            } finally {
                sending.busy = false
            }
        }
    }

    when (shared) {
        is Shared.Words -> {
            Panel { Text(shared.text.shown, maxLines = 4, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall) }
            if (shared.text.clipped) Text(stringResource(R.string.share_clipped, MAX_SHARE_TEXT), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
            Text(stringResource(R.string.share_text_hint), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
        }
        is Shared.Picture -> Text(stringResource(R.string.share_picture_hint), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
        is Shared.Pending, is Shared.Refused -> Unit
    }
    failure?.let { Banner(it) }
    stoppedAt?.let { Text(stringResource(R.string.share_stopped, it, (shared as? Shared.Words)?.text?.inputs?.size ?: it), color = Palette.muted, style = MaterialTheme.typography.bodySmall) }
    if (sending.delivered > 0 && failure != null) {
        if (!sending.maybeTyped) Text(stringResource(R.string.share_partial), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
    }
    // Shown after Back and return too: the step that saw the failure is gone, the send state is not.
    if (sending.maybeTyped && sending.delivered > 0) {
        Text(stringResource(R.string.share_maybe_typed), color = Palette.muted, style = MaterialTheme.typography.bodySmall)
    }
    val list = agents
    when {
        needSecret -> SecretForm {
            secret = it
            needSecret = false
            target?.let(::send)
        }
        list == null && failure != null -> Button(onClick = { reload++ }) { Text(stringResource(R.string.share_retry)) }
        list == null -> Loading()
        list.agents.isEmpty() -> Text(stringResource(R.string.agents_none), color = Palette.muted)
        else -> {
            Text(stringResource(R.string.share_pick_agent), color = Palette.muted)
            LazyColumn(Modifier.weight(1f, fill = false), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(list.agents, key = { it.paneId }) { agent ->
                    val place = list.workspaces.firstOrNull { it.id == agent.workspaceId }?.label
                    val blocked = shareBlocked(agent.status)
                    val picked = chosen == agent.paneId && !blocked
                    Panel(
                        Modifier
                            .selectable(selected = picked, enabled = !sending.busy && !blocked, role = Role.RadioButton) { chosen = agent.paneId; stoppedAt = null }
                            .then(if (picked) Modifier.border(2.dp, Palette.accent, androidx.compose.foundation.shape.RoundedCornerShape(16.dp)) else Modifier)
                            .alpha(if (blocked) 0.5f else 1f),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Dot(statusColor(agent.status))
                            Spacer(Modifier.size(10.dp))
                            Column(Modifier.weight(1f)) {
                                Text(agent.label, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val detail = listOfNotNull(place, agent.title).joinToString(" · ")
                                if (blocked) Text(stringResource(R.string.share_blocked), color = Palette.bad, style = MaterialTheme.typography.bodySmall)
                                else if (detail.isNotEmpty()) Text(detail, color = Palette.muted, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            if (sending.busy && target?.paneId == agent.paneId) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                        }
                    }
                }
            }
            val pick = list.agents.firstOrNull { it.paneId == chosen }
            Button(
                onClick = { pick?.let(::send) },
                enabled = pick != null && !sending.busy && !shareBlocked(pick.status),
                modifier = Modifier.fillMaxWidth(),
            ) { Text(stringResource(R.string.share_send)) }
        }
    }
}
