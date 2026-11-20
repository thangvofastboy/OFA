package io.github.thangvofastboy.ofa.remote

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.annotation.StringRes
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

// goAsync allows about ten seconds before the system calls the receiver stuck.
private const val BUDGET_MS = 8_000L
private const val SUCCESS_SHOWN_MS = 4_000L

/** How a notification's button ended; each is one short line in place of the notice. */
enum class ActionOutcome(val success: Boolean = false, val refusesReplies: Boolean = false) {
    Approved(true),
    Rejected(true),
    Replied(true),
    ApprovalsOff,
    SecretNeeded(refusesReplies = true),
    /** The computer's terminal is off, or a local address lacks a terminal secret. */
    TerminalOff(refusesReplies = true),
    MovedOn,
    Empty,
    TooLong,
    Unpaired,
    /** The computer answered with some other refusal. */
    Refused,
    TimedOut,
    /** The text reached the prompt but Enter did not: the user must finish it in the app. */
    TypedNotSent,
    Failed,
    /** Nothing left to act on: the computer or proposal is gone, or the app was opened. */
    Gone,
}

/**
 * Origins whose terminal refused a notification reply: it wants the secret, which lives only in
 * the app's memory, or its terminal is closed to the phone. The watcher reads this into [Abilities.secretRefused] to stop offering
 * Reply; the app clears an origin once it holds that computer's secret again.
 */
object ReplyRefusals {
    private val origins: MutableSet<String> = ConcurrentHashMap.newKeySet()

    fun add(origin: String) {
        origins += origin
    }

    fun contains(origin: String): Boolean = origin in origins

    fun clear(origin: String) {
        origins -= origin
    }
}

/**
 * The reply as typed input, through [typing] so it is NFC-composed and free of controls. Line
 * breaks and tabs become spaces: a notification reply is one line, and Enter is sent apart.
 */
internal fun replyInputs(text: String): List<Input> =
    typing(text.replace(Regex("\r\n|[\r\n\t]"), " ").trim(), enter = false)

/** Whether the reply has reached the prompt, so a later failure leaves text there unsent. */
internal class ReplyProgress {
    @Volatile var typed = false
}

/** Whether `paneId` still holds the blocked agent the notification was about. */
internal fun stillWaiting(agents: List<Agent>, paneId: String?, fingerprint: String?): Boolean =
    paneId != null && fingerprint != null &&
        agents.any { it.paneId == paneId && it.status == "blocked" && fingerprint(it) == fingerprint }

/** The outcome of `action` that ended with `failure`, or succeeded when it is null. */
internal fun outcomeOf(action: NoticeAction, failure: Throwable?): ActionOutcome = when {
    failure == null -> when (action) {
        NoticeAction.APPROVE -> ActionOutcome.Approved
        NoticeAction.REJECT -> ActionOutcome.Rejected
        NoticeAction.REPLY -> ActionOutcome.Replied
        NoticeAction.OPEN -> ActionOutcome.Gone
    }
    failure !is ApiError -> ActionOutcome.Failed
    // Keystore could not open the token for now: nothing was sent, and the pairing stands.
    failure.code == VAULT_UNAVAILABLE -> ActionOutcome.Failed
    failure.status == 403 && failure.code == "approvals_disabled" -> ActionOutcome.ApprovalsOff
    failure.status == 403 && failure.code == "terminal_secret" -> ActionOutcome.SecretNeeded
    failure.status == 403 && (failure.code == "terminal_disabled" || failure.code == "terminal_network") -> ActionOutcome.TerminalOff
    failure.status == 401 -> ActionOutcome.Unpaired
    else -> ActionOutcome.Refused
}

/** Runs `work`, turning a failure into its outcome; cancellation still cancels. */
internal suspend fun settle(action: NoticeAction, work: suspend () -> ActionOutcome): ActionOutcome = try {
    work()
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (failure: Exception) {
    outcomeOf(action, failure)
}

/**
 * `work`'s outcome, or `late()`'s after `budgetMs`. The work runs as its own job so the wait ends
 * on time even while a socket call blocks its thread; the job is then cancelled, and no later
 * step runs once the blocked call returns.
 */
internal suspend fun bounded(budgetMs: Long, late: () -> ActionOutcome, work: suspend () -> ActionOutcome): ActionOutcome {
    // Not a child: a child's blocked call would hold the caller past the budget.
    val job = CoroutineScope(Dispatchers.IO).async { work() }
    return withTimeoutOrNull(budgetMs) { job.await() } ?: late().also { job.cancel() }
}

internal suspend fun decideOn(action: NoticeAction, proposalId: Long?, decide: suspend (Long, Boolean) -> Unit): ActionOutcome {
    if (proposalId == null || proposalId <= 0) return ActionOutcome.Gone
    decide(proposalId, action == NoticeAction.APPROVE)
    return outcomeOf(action, null)
}

/**
 * Types `text` into `paneId` and presses Enter, but only after a fresh agent list shows the same
 * blocked agent there, at the same state: a reply meant for one prompt must never land in the
 * next. Only one piece is typed, and only with at least half of `budgetMs` left, so a timeout
 * cannot cut a reply in two.
 */
internal suspend fun replyTo(
    paneId: String?,
    fingerprint: String?,
    text: String?,
    agents: suspend () -> List<Agent>,
    timeLeft: () -> Long,
    budgetMs: Long,
    progress: ReplyProgress,
    type: suspend (Input) -> Unit,
): ActionOutcome {
    val inputs = replyInputs(text.orEmpty())
    val line = inputs.singleOrNull() ?: return if (inputs.isEmpty()) ActionOutcome.Empty else ActionOutcome.TooLong
    if (paneId == null || !stillWaiting(agents(), paneId, fingerprint)) return ActionOutcome.MovedOn
    if (timeLeft() < budgetMs / 2) return ActionOutcome.TimedOut
    type(line)
    progress.typed = true
    return try {
        type(Input.Key("enter"))
        ActionOutcome.Replied
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        ActionOutcome.TypedNotSent
    }
}

@StringRes
private fun ActionOutcome.message(): Int = when (this) {
    ActionOutcome.Approved -> R.string.notice_approved
    ActionOutcome.Rejected -> R.string.notice_rejected
    ActionOutcome.Replied -> R.string.notice_replied
    ActionOutcome.ApprovalsOff -> R.string.notice_approvals_off
    ActionOutcome.SecretNeeded -> R.string.notice_secret_needed
    ActionOutcome.TerminalOff -> R.string.notice_terminal_off
    ActionOutcome.TypedNotSent -> R.string.notice_typed_not_sent
    ActionOutcome.MovedOn -> R.string.notice_moved_on
    ActionOutcome.Empty -> R.string.notice_empty
    ActionOutcome.TooLong -> R.string.notice_too_long
    ActionOutcome.Unpaired -> R.string.notice_unpaired
    ActionOutcome.Refused -> R.string.notice_refused
    ActionOutcome.TimedOut -> R.string.notice_timed_out
    ActionOutcome.Failed, ActionOutcome.Gone -> R.string.notice_failed
}

/**
 * Handles a notification's Approve, Reject and Reply buttons. The intent carries only the
 * origin and plain ids ([Notice.extras]); the token comes from [Store], so a computer unpaired
 * since the notice went up gets nothing. Every path ends by replacing or cancelling the notice,
 * so a reply's spinner never stays.
 */
class NotificationActions : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val action = NoticeAction.entries.firstOrNull { it.intent == intent.action } ?: return
        val id = intent.getIntExtra(NotificationContract.EXTRA_NOTIFICATION_ID, 0)
        // A second tap, or Reject after Approve, while the first is running does nothing.
        if (id < FIRST_NOTICE_ID) return
        val app = context.applicationContext
        // Android 12+ asks for the unlock before the press arrives; older ones do not, so a
        // locked phone never approves or types, app lock or not. Replacing the notice also ends
        // an inline reply's spinner; tapping it opens the app.
        if (app.getSystemService(KeyguardManager::class.java)?.isDeviceLocked == true) {
            post(app, id, R.string.notice_unlock, timeout = false, opens = true)
            return
        }
        if (!inFlight.add(id)) return
        // The buttons go at once, so the notice cannot fire again while this runs.
        post(app, id, R.string.notice_sending, timeout = false, opens = false)
        val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(NotificationContract.REMOTE_INPUT_REPLY)?.toString()
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                val deadline = System.nanoTime() + BUDGET_MS * 1_000_000
                val progress = ReplyProgress()
                val late = { if (progress.typed) ActionOutcome.TypedNotSent else ActionOutcome.TimedOut }
                val outcome = bounded(BUDGET_MS, late) {
                    settle(action) { act(app, action, intent, text, progress) { (deadline - System.nanoTime()) / 1_000_000 } }
                }
                if (outcome.refusesReplies) intent.getStringExtra(NotificationContract.EXTRA_ORIGIN)?.let(ReplyRefusals::add)
                show(app, id, outcome)
            } finally {
                inFlight -= id
                pending.finish()
            }
        }
    }

    private suspend fun act(context: Context, action: NoticeAction, intent: Intent, text: String?, progress: ReplyProgress, timeLeft: () -> Long): ActionOutcome {
        if (action == NoticeAction.OPEN) {
            // Android 12+ blocks this trampoline; notices open the app through [pendingIntent] instead.
            context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            return ActionOutcome.Gone
        }
        val origin = intent.getStringExtra(NotificationContract.EXTRA_ORIGIN)
        val server = Store(context).load().firstOrNull { it.origin == origin } ?: return ActionOutcome.Gone
        val api = Api(server.origin, server.token)
        return when (action) {
            NoticeAction.APPROVE, NoticeAction.REJECT ->
                decideOn(action, intent.getLongExtra(NotificationContract.EXTRA_PROPOSAL_ID, 0), api::decide)
            NoticeAction.REPLY -> {
                val paneId = intent.getStringExtra(NotificationContract.EXTRA_PANE_ID)
                val fingerprint = intent.getStringExtra(NotificationContract.EXTRA_FINGERPRINT)
                replyTo(paneId, fingerprint, text, { api.agents().agents }, timeLeft, BUDGET_MS, progress) { input ->
                    api.typeInto(paneId.orEmpty(), input, null)
                }
            }
            NoticeAction.OPEN -> ActionOutcome.Gone
        }
    }

    private fun show(context: Context, id: Int, outcome: ActionOutcome) {
        if (outcome == ActionOutcome.Gone) {
            context.getSystemService(NotificationManager::class.java).cancel(id)
            return
        }
        post(context, id, outcome.message(), timeout = outcome.success, opens = !outcome.success)
    }

    // The line names no agent or computer, so it is safe on a lock screen with the app lock on.
    private fun post(context: Context, id: Int, @StringRes text: Int, timeout: Boolean, opens: Boolean) {
        val builder = Notification.Builder(context, NotificationContract.CHANNEL)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle("OFA")
            .setContentText(context.getString(text))
            .setOnlyAlertOnce(true)
            .setAutoCancel(true)
        // A failure stays until tapped or until the watcher sees its item leave.
        if (timeout) builder.setTimeoutAfter(SUCCESS_SHOWN_MS)
        if (opens) builder.setContentIntent(openApp(context, id))
        context.getSystemService(NotificationManager::class.java).notify(id, builder.build())
    }

    companion object {
        private val inFlight: MutableSet<Int> = ConcurrentHashMap.newKeySet()

        /**
         * The PendingIntent for `notice`'s `action` button. Open goes straight to the app, since
         * Android 12+ refuses an activity started from a receiver; the rest come here. The
         * notice id is the request code, so each notice's buttons keep their own extras.
         */
        fun pendingIntent(context: Context, notice: Notice, action: NoticeAction): PendingIntent {
            if (action == NoticeAction.OPEN) return openApp(context, notice.id)
            val intent = Intent(context, NotificationActions::class.java).setAction(action.intent)
            notice.extras().forEach { (key, value) ->
                when (value) {
                    is String -> intent.putExtra(key, value)
                    is Int -> intent.putExtra(key, value)
                    is Long -> intent.putExtra(key, value)
                }
            }
            // RemoteInput fills the reply into the intent, so Reply's must stay mutable.
            val mutability = when {
                action != NoticeAction.REPLY -> PendingIntent.FLAG_IMMUTABLE
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> PendingIntent.FLAG_MUTABLE
                else -> 0
            }
            return PendingIntent.getBroadcast(context, notice.id, intent, mutability or PendingIntent.FLAG_UPDATE_CURRENT)
        }

        private fun openApp(context: Context, id: Int): PendingIntent = PendingIntent.getActivity(
            context,
            id,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }
}
