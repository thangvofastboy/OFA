package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import kotlinx.coroutines.CancellationException
import java.io.IOException
import java.net.URLDecoder
import java.net.URLEncoder

const val OUTBOX_MAX_ITEMS = 20
const val OUTBOX_MAX_BYTES = 4 * 1024
const val OUTBOX_MAX_AGE_MS = 24 * 60 * 60 * 1000L

/**
 * A failure before the request left the phone: the name did not resolve or the
 * connection was never made. Nothing reached OFA, so the text was not typed.
 * Anything later (the body written, a reply awaited) is not this, because the
 * text may already be in the pane.
 */
class NotSent(cause: IOException) : IOException(cause.message, cause)

/** Runs the part of a request that comes before any byte is sent, marking its I/O failures [NotSent]. */
inline fun <T> beforeSend(step: () -> T): T = try {
    step()
} catch (failure: IOException) {
    throw if (failure is NotSent) failure else NotSent(failure)
}

/** A prompt the queue refuses (full, or too long); the message says why. */
class QueueRefused(message: String) : Exception(message)

/**
 * Whether a failed send may be queued: only when nothing left the phone. A later
 * piece failing ([PartlyTyped]), a timeout waiting for the reply, and any answer
 * from OFA (a 4xx included) mean text may be typed, or that retrying is useless.
 */
fun mayQueue(failure: Throwable): Boolean = failure is NotSent

/** What a failed queued send means for the prompt: nothing typed and worth another try, or not. */
private enum class Fate { Keep, Reject, Lost }

/**
 * A prompt that failed before anything was typed stays queued when the problem is the link or
 * something the user can fix (the secret, a disabled terminal, an older OFA, a dropped pairing).
 * Any other refusal is permanent, so the prompt goes and the rest continue. Whatever may have
 * typed part of it ([PartlyTyped] included) is [Fate.Lost].
 */
private fun fate(failure: Throwable): Fate = when {
    mayHaveTyped(failure) -> Fate.Lost
    failure is ApiError && failure.status in 400..499 ->
        if (failure.status == 401 || failure.status == 404 || failure.code in TERMINAL_CODES) Fate.Keep else Fate.Reject
    else -> Fate.Keep
}

/**
 * Whether a failed request to type may still have typed its text. Not when it never left the phone,
 * nor when Keystore could not open the token (nothing was sent), nor when OFA answered with a
 * refusal (4xx). Anything later (a timeout awaiting the reply, a reset, a 5xx) may have.
 */
fun mayHaveTyped(failure: Throwable): Boolean = when {
    failure is NotSent -> false
    failure is ApiError && failure.code == VAULT_UNAVAILABLE -> false
    failure is ApiError && failure.status in 400..499 -> false
    else -> true
}

/** A text prompt waiting for the computer, with the agent it was written for. */
data class Queued(
    val text: String,
    val paneId: String,
    val workspaceId: String,
    val label: String,
    val createdAt: Long,
)

/** The prompts not older than 24 h at `now`. A clock set back leaves a prompt in place. */
fun List<Queued>.fresh(now: Long): List<Queued> = filter { now - it.createdAt <= OUTBOX_MAX_AGE_MS }

sealed interface Enqueue {
    data class Added(val list: List<Queued>) : Enqueue
    data object Full : Enqueue
    data object TooLong : Enqueue
}

/** `item` last in `list`, or why not; the limit counts UTF-8 bytes, which is what Vietnamese costs. */
fun enqueue(list: List<Queued>, item: Queued): Enqueue = when {
    item.text.toByteArray(Charsets.UTF_8).size > OUTBOX_MAX_BYTES -> Enqueue.TooLong
    list.size >= OUTBOX_MAX_ITEMS -> Enqueue.Full
    else -> Enqueue.Added(list + item)
}

/**
 * Whether the agent it was written for is still there. A pane id is reused after
 * the computer's daemon restarts, so the workspace and the agent's name must match too.
 */
fun Queued.stillThere(agents: List<Agent>): Boolean =
    agents.any { it.paneId == paneId && it.workspaceId == workspaceId && it.label == label }

class Rejected(val item: Queued, val error: ApiError)

/** What one pass over the queue did. `kept` is what is still queued, in order. */
class Flushed(
    val kept: List<Queued>,
    val sent: List<Queued>,
    /** Kept because the pane now holds another agent, or none. */
    val absent: List<Queued>,
    val expired: Int,
    /** Dropped because OFA refused it for good (a 4xx that retrying cannot fix); the rest went on. */
    val rejected: List<Rejected>,
    /** Dropped after a failure that may have typed part of it; never resent. */
    val lost: Queued?,
    /** What stopped the pass, for the caller to show. */
    val failure: Exception?,
)

/**
 * Sends the queue `read` gives, in order, each prompt to the pane it was written for. A prompt
 * leaves the queue (through `persist`) only once its last piece is typed; it is also dropped
 * whenever it may be partly typed, including when the pass is cancelled, so it is never typed
 * twice. The pass stops at the first failure, or when the next prompt is no longer queued
 * (the user discarded it meanwhile); a permanent refusal of one prompt does not stop it.
 */
suspend fun flushQueue(
    read: () -> List<Queued>,
    now: Long,
    agents: () -> List<Agent>,
    type: suspend (paneId: String, inputs: List<Input>) -> Unit,
    persist: (List<Queued>) -> Unit,
): Flushed {
    val all = read()
    val start = all.fresh(now)
    val expired = all.size - start.size
    if (expired > 0) persist(start)
    val sent = mutableListOf<Queued>()
    val absent = mutableListOf<Queued>()
    val rejected = mutableListOf<Rejected>()
    fun without(item: Queued) = read().filterNot { it === item }.also(persist)
    for (item in start) {
        if (read().none { it === item }) break
        // The latest list at each prompt: a pane can vanish while an earlier one is typed.
        if (!item.stillThere(agents())) {
            absent += item
            continue
        }
        try {
            // A failure after any part was typed comes back as PartlyTyped (Api.typeAll), which is Lost.
            type(item.paneId, typing(item.text, enter = true))
        } catch (cancelled: CancellationException) {
            // The request in flight may have completed, so this prompt is never typed again.
            without(item)
            throw cancelled
        } catch (failure: Exception) {
            when (fate(failure)) {
                Fate.Keep -> return Flushed(read(), sent, absent, expired, rejected, lost = null, failure = failure)
                Fate.Lost -> return Flushed(without(item), sent, absent, expired, rejected, lost = item, failure = failure)
                Fate.Reject -> {
                    without(item)
                    rejected += Rejected(item, failure as ApiError)
                    continue
                }
            }
        }
        without(item)
        sent += item
    }
    return Flushed(read(), sent, absent, expired, rejected, lost = null, failure = null)
}

/**
 * What one pass tells the user as the lines of a single message, worst first: said one by one,
 * each would replace the last on screen, and a lost prompt is the one that must not be missed.
 */
internal fun Flushed.summary(
    lost: (label: String) -> String,
    rejected: (label: String, reason: String) -> String,
    absent: (label: String) -> String,
    expired: (count: Int) -> String,
    sent: (labels: String) -> String,
): String? = buildList {
    this@summary.lost?.let { add(lost(it.label)) }
    this@summary.rejected.forEach { add(rejected(it.item.label, it.error.message.orEmpty())) }
    this@summary.absent.forEach { add(absent(it.label)) }
    if (this@summary.expired > 0) add(expired(this@summary.expired))
    if (this@summary.sent.isNotEmpty()) add(sent(this@summary.sent.map { it.label }.distinct().joinToString()))
}.joinToString("\n").ifEmpty { null }

private const val FIELDS = 5

/** One prompt per line, its fields URL-encoded and separated by spaces. */
fun encodeOutbox(items: List<Queued>): String = items.joinToString("\n") { item ->
    listOf(item.createdAt.toString(), item.paneId, item.workspaceId, item.label, item.text)
        .joinToString(" ") { URLEncoder.encode(it, "UTF-8") }
}

/** The prompts in `encoded`; a corrupt or oversize line is skipped, and at most [OUTBOX_MAX_ITEMS] are kept. */
fun decodeOutbox(encoded: String?): List<Queued> = encoded.orEmpty().lineSequence().mapNotNull { line ->
    val parts = line.split(' ')
    if (parts.size != FIELDS) return@mapNotNull null
    runCatching {
        val fields = parts.map { URLDecoder.decode(it, "UTF-8") }
        val at = fields[0].toLongOrNull() ?: return@runCatching null
        Queued(text = fields[4], paneId = fields[1], workspaceId = fields[2], label = fields[3], createdAt = at)
            .takeIf { it.paneId.isNotBlank() && it.text.toByteArray(Charsets.UTF_8).size <= OUTBOX_MAX_BYTES }
    }.getOrNull()
}.take(OUTBOX_MAX_ITEMS).toList()

/** The queue of one computer, kept on this phone under its origin. Never holds the terminal secret. */
class OutboxStore(context: Context, private val origin: String) {
    private val prefs = context.getSharedPreferences("outbox", Context.MODE_PRIVATE)

    fun load(): List<Queued> = decodeOutbox(prefs.getString(origin, null))

    fun save(items: List<Queued>) {
        prefs.edit { if (items.isEmpty()) remove(origin) else putString(origin, encodeOutbox(items)) }
    }
}

/**
 * One computer's queue as the whole process sees it: every screen of that computer (the app and
 * the chat bubble) holds this same instance, so none types a prompt another already sent, or
 * overwrites one another just queued. Read and written on the main thread; writes also hold [lock].
 */
class SharedOutbox internal constructor(private val lock: Any, private val load: () -> List<Queued>, private val save: (List<Queued>) -> Unit) {
    var items by mutableStateOf(load())
        private set

    /** A pass over the queue is running, on any screen; another waits for it. */
    var busy by mutableStateOf(false)
        internal set

    internal fun keep(list: List<Queued>) = synchronized(lock) {
        items = list
        save(list)
    }

    /** Drops every prompt, on disk and for every screen. */
    internal fun forget() = keep(emptyList())
}

/**
 * The [SharedOutbox] of each origin, made on first use from `open`'s load and save. An entry is
 * never removed, so a computer paired again after being forgotten still has a single queue.
 */
internal class OutboxRegistry(private val open: (String) -> Pair<() -> List<Queued>, (List<Queued>) -> Unit>) {
    private val queues = HashMap<String, SharedOutbox>()

    fun of(origin: String): SharedOutbox = synchronized(queues) {
        queues.getOrPut(origin) { open(origin).let { (load, save) -> SharedOutbox(queues, load, save) } }
    }

    fun forget(origin: String) = of(origin).forget()
}

/** The process-wide queues, kept in the "outbox" preferences. */
object Outboxes {
    @Volatile
    private var registry: OutboxRegistry? = null

    private fun registry(context: Context): OutboxRegistry = registry ?: synchronized(this) {
        registry ?: context.applicationContext.let { app ->
            OutboxRegistry { origin -> OutboxStore(app, origin).let { store -> store::load to store::save } }
        }.also { registry = it }
    }

    fun of(context: Context, origin: String): SharedOutbox = registry(context).of(origin)

    /** Clears `origin`'s queue for every screen showing it, and on disk. */
    fun forget(context: Context, origin: String) = registry(context).forget(origin)
}

/**
 * The prompts typed while the computer could not be reached, and what to tell the user. The queue
 * is the computer's [SharedOutbox]; `say` is this screen's. Used on the main thread, from the home
 * screen's scope.
 */
class Outbox(private val context: Context, origin: String, private val say: (String?) -> Unit) {
    private val shared = Outboxes.of(context, origin)

    val items: List<Queued> get() = shared.items

    /** A pass over the queue is running; the button waits for it. */
    val busy: Boolean get() = shared.busy

    private fun keep(list: List<Queued>) = shared.keep(list)

    /** Drops the prompts older than 24 h and says so. */
    fun prune(now: Long = System.currentTimeMillis()) {
        val live = items.fresh(now)
        if (live.size == items.size) return
        val dropped = items.size - live.size
        keep(live)
        say(context.resources.getQuantityString(R.plurals.outbox_expired, dropped, dropped))
    }

    /** Not while a pass is running: it would be typing a prompt the user just discarded. */
    fun clear() {
        if (!busy) keep(emptyList())
    }

    /**
     * Types `inputs` through `send`. When nothing left the phone ([NotSent]; a
     * failure after a part was typed is [PartlyTyped]) and `target` is known,
     * `text` is queued for `target` instead of failing; when it cannot be
     * queued, [QueueRefused] says why. Any other failure is rethrown, as the
     * caller shows it.
     */
    suspend fun type(inputs: List<Input>, text: String, target: Agent?, send: suspend (List<Input>) -> Unit) {
        try {
            send(inputs)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            if (target == null || !mayQueue(failure)) throw failure
            queue(text, target)
        }
    }

    /** Appends `text` to the offline outbox for `target`, or throws [QueueRefused]. */
    fun queue(text: String, target: Agent) {
        val now = System.currentTimeMillis()
        prune(now)
        when (val result = enqueue(items, Queued(text, target.paneId, target.workspaceId, target.label, now))) {
            is Enqueue.Added -> {
                keep(result.list)
                say(context.getString(R.string.outbox_queued_to, target.label))
            }
            Enqueue.Full -> throw QueueRefused(context.getString(R.string.outbox_full, OUTBOX_MAX_ITEMS))
            Enqueue.TooLong -> throw QueueRefused(context.getString(R.string.outbox_too_long))
        }
    }

    /** Sends the queue, then throws what stopped it, if anything, for the caller to show. */
    suspend fun flush(agents: () -> List<Agent>, type: suspend (paneId: String, inputs: List<Input>) -> Unit) {
        // Checked and set with no suspension between, on the main thread, so two screens never both pass.
        if (shared.busy) return
        shared.busy = true
        try {
            val result = flushQueue({ shared.items }, System.currentTimeMillis(), agents, type, ::keep)
            say(
                result.summary(
                    lost = { context.getString(R.string.outbox_lost, it) },
                    rejected = { label, reason -> context.getString(R.string.outbox_rejected, label, reason) },
                    absent = { context.getString(R.string.outbox_gone, it) },
                    expired = { context.resources.getQuantityString(R.plurals.outbox_expired, it, it) },
                    sent = { context.getString(R.string.sent_to, it) },
                ),
            )
            // The caller says it in the same turn; the screen's `say` joins the two into one message.
            result.failure?.let { throw it }
        } finally {
            shared.busy = false
        }
    }
}
