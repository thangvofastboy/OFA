package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.widget.Toast
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.time.Instant
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/*
 * Reading the focused agent's last reply aloud. When the agent the phone is showing goes from working
 * to done or idle, the phone asks the computer for the reply once and speaks it with the phone's own
 * speech engine. Off by default, since it says the conversation out loud; silent while the app lock
 * covers the screens or the app is not in front. The rules (when to speak, whether a reply is the new
 * one, what to say) are plain functions below, tested on the JVM; [Speaker] and [ReadAloud] only wire
 * them to Android.
 */

/** True while the app lock covers the screens. [Locked] provides it; read aloud is silent then. */
val LocalAppLocked = compositionLocalOf { false }

/** What the computer sent for an agent's last reply; `serverTimeMs` is its clock when it answered. */
data class LastReply(val id: String, val text: String, val timestamp: String?, val serverTimeMs: Long)

internal fun JSONObject.toLastReply(): LastReply? {
    val id = text("id") ?: return null
    val words = text("text") ?: return null
    return LastReply(id, words, text("timestamp"), long("server_time_ms") ?: 0L)
}

/** A pane id as Herdr makes them, safe in a path. */
internal val PANE_ID = Regex("[A-Za-z0-9:_.-]{1,128}")

/** The pane's id as the path of the call; anything else could change the path, so it asks nothing. */
internal fun replyPath(paneId: String): String? =
    paneId.takeIf { PANE_ID.matches(it) }?.let { "/api/agents/$it/last-reply" }

internal const val REPLY_ATTEMPTS = 4
internal const val REPLY_RETRY_MS = 500L

/** What clock differences and the round trip may add up to, between the turn starting and its reply. */
internal const val REPLY_SLACK_MS = 1_000L

private const val WORKING = "working"
private val ENDED = setOf("done", "idle")

/** An agent turn that just ended, which is the one reply to read. */
internal data class Finished(val paneId: String, val seq: Long, val startedMs: Long)

/**
 * Watches one agent, the focused one, and says when its turn ends: it was working, is now done or idle,
 * and its `state_seq` rose. The first sight of an agent, a change of focus and a repeated `state_seq`
 * never count, so nothing is read for a state the phone only just arrived at.
 */
internal class SpeakTrigger {
    private var pane: String? = null
    private var status: String? = null
    private var seq: Long? = null
    private var startedMs = 0L
    private var consumed: Pair<String, Long>? = null

    /** The id of the reply last spoken, so one reply is never read twice. */
    var lastReplyId: String? = null
        private set

    /** Forgets the agent, as when the app leaves the front: coming back starts from what it then shows. */
    fun reset() {
        pane = null
        status = null
        seq = null
    }

    fun spoke(replyId: String) {
        lastReplyId = replyId
    }

    /** Takes what `agent`, the focused agent or null, shows at `nowMs` (wall clock); the turn if it just ended. */
    fun observe(agent: Agent?, nowMs: Long): Finished? {
        if (agent == null) {
            reset()
            return null
        }
        val sameAgent = agent.paneId == pane
        val wasWorking = sameAgent && status == WORKING
        val seqBefore = seq
        pane = agent.paneId
        status = agent.status
        seq = agent.stateSeq
        if (agent.status == WORKING && !wasWorking) startedMs = nowMs
        val now = agent.stateSeq
        if (!wasWorking || agent.status !in ENDED || now == null || seqBefore == null || now <= seqBefore) return null
        if (consumed == agent.paneId to now) return null
        consumed = agent.paneId to now
        return Finished(agent.paneId, now, startedMs)
    }
}

internal fun writtenAt(timestamp: String?): Long? =
    timestamp?.let { runCatching { Instant.parse(it).toEpochMilli() }.getOrNull() }

/**
 * Whether `reply` was written after the turn began (`startedMs` on the phone's clock), so a transcript
 * that lags the agent's state does not hand back the reply before. Both clocks are compared on the
 * computer's, using what it said the time was at `nowMs`; a reply without a time cannot be judged.
 */
internal fun isFresh(reply: LastReply, startedMs: Long, nowMs: Long): Boolean {
    val written = writtenAt(reply.timestamp) ?: return false
    if (reply.serverTimeMs <= 0) return false
    val startedOnComputer = startedMs + (reply.serverTimeMs - nowMs)
    return written >= startedOnComputer - REPLY_SLACK_MS
}

/**
 * Asks for the reply of `turn` until one that is new, a few times, as the transcript is written a little
 * after the state changes. `fetch` gives null when there is no reply to read.
 */
internal suspend fun fetchFresh(
    startedMs: Long,
    lastReplyId: String?,
    nowMs: () -> Long = System::currentTimeMillis,
    pause: suspend (Long) -> Unit = { delay(it) },
    fetch: suspend () -> LastReply?,
): LastReply? {
    repeat(REPLY_ATTEMPTS) { attempt ->
        if (attempt > 0) pause(REPLY_RETRY_MS)
        val reply = fetch()
        if (reply != null && reply.id != lastReplyId && isFresh(reply, startedMs, nowMs())) return reply
    }
    return null
}

private val FENCE = Regex("(?s)(```|~~~).*?(\\1|\\z)")
private val IMAGE = Regex("!\\[([^\\]]*)]\\([^)]*\\)")
private val LINK = Regex("\\[([^\\]]+)]\\([^)]*\\)")
private val URL = Regex("https?://\\S+")
private val TAG = Regex("</?[A-Za-z][^>]*>")
private val HEADING = Regex("(?m)^ {0,3}#{1,6}[ \\t]+")
private val QUOTE = Regex("(?m)^[ \\t]*>+[ \\t]?")
private val BULLET = Regex("(?m)^[ \\t]*(?:[-*+]|\\d+[.)])[ \\t]+")
private val UNDERSCORE_OPEN = Regex("(?<!\\w)_+(?=\\S)")
private val UNDERSCORE_CLOSE = Regex("(?<=\\S)_+(?!\\w)")
private val BLANKS = Regex("\\n{3,}")
private val PIPE = Regex("[ \\t]*\\|[ \\t]*")

/**
 * A horizontal rule (`---`, `* * *`) or a table's header rule (`|:--|--:|`). Tested line by line rather
 * than by a pattern: a repeated group in a Java regex recurses per repetition, and a long run of dashes
 * from the computer would overflow the stack.
 */
private fun isRule(line: String): Boolean {
    val marks = line.filterNot { it == ' ' || it == '\t' }
    return marks.length >= 3 && marks.all { it in "-|:*_" } && marks.any { it in "-*_" }
}

/**
 * `markdown` as words to say: no code blocks, links as their text, no addresses, no marks for emphasis,
 * headings, lists or tables. An identifier such as `snake_case` stays whole. May be empty, as for a reply
 * that is only code.
 */
internal fun speakable(markdown: String): String {
    var text = markdown.replace("\r", "")
    text = FENCE.replace(text, "\n")
    text = IMAGE.replace(text, "$1")
    text = LINK.replace(text, "$1")
    text = URL.replace(text, "")
    text = TAG.replace(text, "")
    text = text.lines().joinToString("\n") { if (isRule(it)) "" else it }
    text = HEADING.replace(text, "")
    text = QUOTE.replace(text, "")
    text = BULLET.replace(text, "")
    text = text.replace("**", "").replace("__", "").replace("~~", "").replace("*", "").replace("`", "")
    text = UNDERSCORE_OPEN.replace(text, "")
    text = UNDERSCORE_CLOSE.replace(text, "")
    text = PIPE.replace(text, ", ")
    text = text.lines().joinToString("\n") { it.trim().trim(',').trim() }
    return BLANKS.replace(text, "\n\n").trim()
}

/** The phone's speech engine, one utterance at a time, with the audio focus it needs. Main thread only. */
internal class Speaker(
    context: Context,
    private val speaking: (Boolean) -> Unit,
    private val unavailable: () -> Unit,
    private val onCompleted: () -> Unit = {},
) {
    private val app = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private val audio = app.getSystemService(AudioManager::class.java)
    private var engine: TextToSpeech? = null
    private var ready = false
    private var pending: Pair<String, Locale>? = null
    private var focus: AudioFocusRequest? = null
    private var closed = false

    // Each utterance has its own id: flushing one with the next makes the engine report the old one
    // stopped, which must not end the new one's audio focus or hide its stop button.
    private var counter = 0
    private var current: String? = null

    private val attributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()

    /** Says `text` in `locale`, instead of what is being said. Nothing during a call. */
    fun speak(text: String, locale: Locale) {
        if (closed || inCall()) return
        pending = text to locale
        speaking(true)
        if (engine == null) {
            engine = TextToSpeech(app) { status -> main.post { started(status) } }
        } else if (ready) {
            begin()
        }
    }

    fun stop() {
        pending = null
        current = null
        engine?.stop()
        finished()
    }

    fun shutdown() {
        closed = true
        pending = null
        current = null
        engine?.stop()
        engine?.shutdown()
        engine = null
        finished()
    }

    private fun inCall() = audio.mode in setOf(AudioManager.MODE_IN_CALL, AudioManager.MODE_IN_COMMUNICATION, AudioManager.MODE_RINGTONE)

    private fun started(status: Int) {
        if (closed) return
        if (status != TextToSpeech.SUCCESS) {
            engine?.shutdown()
            engine = null
            pending = null
            finished()
            unavailable()
            return
        }
        ready = true
        begin()
    }

    private fun begin() {
        val (text, locale) = pending ?: return
        pending = null
        val tts = engine ?: return
        // A voice that is missing says the words in another language's sounds; better to say so.
        if (tts.isLanguageAvailable(locale) < TextToSpeech.LANG_AVAILABLE) {
            finished()
            unavailable()
            return
        }
        tts.language = locale
        tts.setSpeechRate(Prefs.speechRate)
        tts.setAudioAttributes(attributes)
        tts.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String?) = Unit

            override fun onDone(utteranceId: String?) = ended(utteranceId, natural = true)

            @Deprecated("Replaced by the version with an error code")
            override fun onError(utteranceId: String?) = ended(utteranceId, natural = false)

            override fun onStop(utteranceId: String?, interrupted: Boolean) = ended(utteranceId, natural = false)
        })
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
            .setAudioAttributes(attributes)
            .setOnAudioFocusChangeListener { change ->
                if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) main.post { stop() }
            }
            .build()
        focus?.let { audio.abandonAudioFocusRequest(it) }
        focus = null
        if (audio.requestAudioFocus(request) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            finished()
            return
        }
        focus = request
        val id = "ofa-reply-${++counter}"
        current = id
        tts.speak(text.take(TextToSpeech.getMaxSpeechInputLength()), TextToSpeech.QUEUE_FLUSH, null, id)
    }

    /** The engine's callbacks come on its own thread; only the utterance being read ends the speech. */
    private fun ended(utteranceId: String?, natural: Boolean) {
        main.post {
            if (utteranceId != null && utteranceId == current) {
                finished()
                if (natural) onCompleted()
            }
        }
    }

    private fun finished() {
        current = null
        focus?.let { audio.abandonAudioFocusRequest(it) }
        focus = null
        speaking(false)
    }
}

/** The voice's language: the app's own choice, else the phone's. */
private fun voiceLocale(context: Context): Locale =
    Language.get(context).takeIf { it.isNotEmpty() }?.let(Locale::forLanguageTag) ?: context.resources.configuration.locales[0]

/**
 * Reads the focused agent's reply aloud when [Prefs.readAloud] is on, and shows a stop button while it
 * speaks. Silent while the app is not in front or the lock covers it, and stops at once when either
 * starts. Put it in the screen that holds the agents.
 */
@Composable
fun ReadAloud(
    api: Api,
    agents: Agents,
    secret: String?,
    modifier: Modifier = Modifier,
    onSpokeComplete: (() -> Unit)? = null,
) {
    val context = LocalContext.current
    val enabled = Prefs.readAloud
    val locked = LocalAppLocked.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var resumed by remember { mutableStateOf(lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) }
    var speaking by remember { mutableStateOf(false) }
    val trigger = remember { SpeakTrigger() }
    val secretNow by rememberUpdatedState(secret)
    val onSpokeCompleteNow by rememberUpdatedState(onSpokeComplete)
    val scope = rememberCoroutineScope()
    // Fetching and speaking one reply. Its own job, not the effect below: the agent's next state change
    // (done, then idle) restarts that effect, and must not drop a reply whose turn was already counted.
    val reading = remember { arrayOfNulls<Job>(1) }
    val speaker = remember(enabled) {
        if (!enabled) return@remember null
        Speaker(
            context,
            speaking = { speaking = it },
            unavailable = {
                Toast.makeText(context, R.string.read_aloud_no_voice, Toast.LENGTH_LONG).show()
                Prefs.setReadAloud(context, false)
            },
            onCompleted = {
                if (Prefs.voiceLoop && !locked && resumed) onSpokeCompleteNow?.invoke()
            },
        )
    }
    DisposableEffect(speaker) {
        onDispose {
            reading[0]?.cancel()
            speaker?.shutdown()
        }
    }
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> resumed = true
                Lifecycle.Event.ON_PAUSE -> resumed = false
                else -> Unit
            }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    val focused = agents.agents.firstOrNull { it.focused }
    // Keyed on what the rule reads, not the whole agent: a new terminal title must not cancel a read in progress.
    val key = focused?.let { Triple(it.paneId, it.status, it.stateSeq) }
    LaunchedEffect(key, speaker, resumed, locked) {
        if (speaker == null || !resumed || locked) {
            reading[0]?.cancel()
            trigger.reset()
            speaker?.stop()
            return@LaunchedEffect
        }
        val turn = trigger.observe(focused, System.currentTimeMillis()) ?: return@LaunchedEffect
        reading[0]?.cancel()
        reading[0] = scope.launch {
            val reply = try {
                fetchFresh(turn.startedMs, trigger.lastReplyId) { api.lastReply(turn.paneId, secretNow) }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // The terminal is off, the computer is away or it is not Claude: nothing to say, nothing to show.
                null
            } ?: return@launch
            // Regex work on a long reply stays off the main thread.
            val words = withContext(Dispatchers.Default) { speakable(reply.text) }
            if (words.isEmpty()) return@launch
            trigger.spoke(reply.id)
            speaker.speak(words, voiceLocale(context))
        }
    }
    if (speaking) {
        FilledTonalButton(onClick = { speaker?.stop() }, modifier = modifier) {
            Icon(Icons.Rounded.Stop, null, Modifier.size(18.dp))
            Text(stringResource(R.string.read_aloud_stop), modifier = Modifier.padding(start = 6.dp))
        }
    }
}
