package io.github.thangvofastboy.ofa.remote

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.annotation.StringRes
import androidx.core.net.toUri
import java.net.URI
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

/** What is left of `budgetMs` counted from `startNs`: a press's budget starts at the press, not after its checks. */
internal fun budgetLeft(budgetMs: Long, startNs: Long, nowNs: Long): Long =
    (budgetMs - (nowNs - startNs) / 1_000_000).coerceIn(0, budgetMs)
private const val SUCCESS_SHOWN_MS = 4_000L

/** How a notification's button ended; each is one short line in place of the notice. */
enum class ActionOutcome(val success: Boolean = false, val refusesReplies: Boolean = false) {
    Approved(true),
    Rejected(true),
    Replied(true),
    Chosen(true),
    ApprovalsOff,
    SecretNeeded(refusesReplies = true),
    /** The computer's terminal is off, or a local address lacks a terminal secret. */
    TerminalOff(refusesReplies = true),
    MovedOn,
    /** Free words were refused: the computer shows a menu, answered on the phone's question card. */
    MenuShown,
    Empty,
    TooLong,
    Unpaired,
    /** The computer answered with some other refusal. */
    Refused,
    TimedOut,
    /** The text reached the prompt but Enter did not: the user must finish it in the app. */
    TypedNotSent,
    /** An agent task was approved but still waits: its tree's total limit is used up. */
    StillWaiting,
    Failed,
    /** Nothing left to act on: the computer or proposal is gone, or the app was opened. */
    Gone,
    /** The app's Tailscale node could not carry the request, so nothing left the phone ([handOff]). */
    NodeNotReady,
    /** As [NodeNotReady], while the node waits for a login ([shownOutcome]). */
    NodeLogin,
    /** A press on a notice whose earlier press the reply job still sends; this one sends nothing. */
    StillSending,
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
        NoticeAction.CHOOSE -> ActionOutcome.Chosen
        NoticeAction.OPEN -> ActionOutcome.Gone
    }
    failure !is ApiError -> ActionOutcome.Failed
    // Keystore could not open the token for now: nothing was sent, and the pairing stands.
    failure.code == VAULT_UNAVAILABLE -> ActionOutcome.Failed
    failure.status == 403 && failure.code == "approvals_disabled" -> ActionOutcome.ApprovalsOff
    failure.status == 403 && failure.code == "terminal_secret" -> ActionOutcome.SecretNeeded
    failure.status == 403 && (failure.code == "terminal_disabled" || failure.code == "terminal_network") -> ActionOutcome.TerminalOff
    failure.status == 401 -> ActionOutcome.Unpaired
    failure.status == 409 && (action == NoticeAction.CHOOSE || action == NoticeAction.REPLY) -> ActionOutcome.MovedOn
    else -> ActionOutcome.Refused
}

/** Runs `work`, turning a failure into its outcome; cancellation still cancels. */
internal suspend fun settle(action: NoticeAction, work: suspend () -> ActionOutcome): ActionOutcome = try {
    work()
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (failure: Exception) {
    if (isNodeNotReady(failure)) ActionOutcome.NodeNotReady else outcomeOf(action, failure)
}

/**
 * `work`'s outcome, or `late()`'s after `budgetMs`. The work runs as its own job so the wait ends
 * on time even while a socket call blocks its thread; the job is then cancelled, and no later
 * step runs once the blocked call returns.
 */
internal suspend fun bounded(budgetMs: Long, late: () -> ActionOutcome, work: suspend () -> ActionOutcome): ActionOutcome {
    // Not a child: a child's blocked call would hold the caller past the budget.
    val job = CoroutineScope(Dispatchers.IO).async { work() }
    return try {
        withTimeoutOrNull(budgetMs) { job.await() } ?: late().also { job.cancel() }
    } catch (cancelled: CancellationException) {
        // Not a child, so the caller's cancellation (a stopped reply job) must reach it by hand.
        job.cancel()
        throw cancelled
    }
}

/** Answers agent task `taskId`: an approval that leaves it waiting is not shown as approved. */
internal suspend fun decideTaskOn(
    action: NoticeAction,
    taskId: Long?,
    approve: suspend (Long) -> AgentTaskState,
    deny: suspend (Long) -> Unit,
): ActionOutcome {
    if (taskId == null || taskId <= 0) return ActionOutcome.Gone
    if (action != NoticeAction.APPROVE) {
        deny(taskId)
        return outcomeOf(action, null)
    }
    return if (approve(taskId) == AgentTaskState.AWAITING_APPROVAL) ActionOutcome.StillWaiting else ActionOutcome.Approved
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

internal data class QuestionReplyMatch(val choice: QuestionChoice, val words: String?)

internal fun resolveQuestionReply(question: AgentQuestion, rawText: String?): QuestionReplyMatch? {
    val cleaned = rawText?.replace(Regex("\r\n|[\r\n\t]"), " ")?.trim().orEmpty()
    if (cleaned.isEmpty()) return null
    val exactChoice = question.choices.firstOrNull { choice ->
        !choice.text && (
            cleaned == choice.number.toString() ||
                cleaned.equals("${choice.number}. ${choice.label}", ignoreCase = true) ||
                cleaned.equals(choice.label, ignoreCase = true) ||
                cleaned == remoteInputChoiceLabel(choice)
            )
    }
    if (exactChoice != null) return QuestionReplyMatch(exactChoice, null)
    val textChoice = question.choices.firstOrNull { it.text }
    return if (textChoice != null && answerFits(cleaned)) QuestionReplyMatch(textChoice, cleaned) else null
}

internal suspend fun chooseOn(
    paneId: String?,
    fingerprint: String?,
    question: AgentQuestion?,
    choiceNumber: Int,
    choiceLabel: String?,
    agents: suspend () -> List<Agent>,
    timeLeft: () -> Long,
    budgetMs: Long,
    answer: suspend (AgentQuestion, QuestionChoice, String?) -> Unit,
): ActionOutcome {
    if (paneId == null || question == null || choiceLabel == null) return ActionOutcome.Gone
    val choice = question.choices.firstOrNull { !it.text && it.number == choiceNumber && it.label == choiceLabel }
        ?: return ActionOutcome.Gone
    if (!stillWaiting(agents(), paneId, fingerprint)) return ActionOutcome.MovedOn
    if (timeLeft() < budgetMs / 2) return ActionOutcome.TimedOut
    answer(question, choice, null)
    return ActionOutcome.Chosen
}

internal suspend fun replyOrChooseOn(
    paneId: String?,
    fingerprint: String?,
    question: AgentQuestion?,
    text: String?,
    agents: suspend () -> List<Agent>,
    timeLeft: () -> Long,
    budgetMs: Long,
    progress: ReplyProgress,
    answer: suspend (AgentQuestion, QuestionChoice, String?) -> Unit,
    type: suspend (Input) -> Unit,
    showsMenu: suspend () -> Boolean = { false },
): ActionOutcome {
    val match = question?.let { resolveQuestionReply(it, text) }
    if (question != null && match != null) {
        if (paneId == null || !stillWaiting(agents(), paneId, fingerprint)) return ActionOutcome.MovedOn
        if (timeLeft() < budgetMs / 2) return ActionOutcome.TimedOut
        return try {
            answer(question, match.choice, match.words)
            if (match.words == null) ActionOutcome.Chosen else ActionOutcome.Replied
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: ApiError) {
            if (routeMissing(error)) {
                replyTo(paneId, fingerprint, text, agents, timeLeft, budgetMs, progress, type)
            } else {
                throw error
            }
        }
    }
    // Words typed into a menu the notification did not match (a later question of several, under the
    // same stateSeq) could pick a choice with their digits and Enter: typed only where no menu shows.
    if (paneId != null && showsMenu()) return ActionOutcome.MenuShown
    return replyTo(paneId, fingerprint, text, agents, timeLeft, budgetMs, progress, type)
}

internal suspend fun sendCommandTo(
    paneId: String?,
    text: String?,
    agents: suspend () -> List<Agent>,
    timeLeft: () -> Long,
    budgetMs: Long,
    progress: ReplyProgress,
    type: suspend (Input) -> Unit,
): ActionOutcome {
    val inputs = replyInputs(text.orEmpty())
    val line = inputs.singleOrNull() ?: return if (inputs.isEmpty()) ActionOutcome.Empty else ActionOutcome.TooLong
    if (paneId == null || agents().none { it.paneId == paneId }) return ActionOutcome.MovedOn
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

internal fun choiceRequestCode(noticeId: Int, slotIndex: Int): Int =
    noticeId xor ((slotIndex + 1) * 0x10001)

@StringRes
private fun ActionOutcome.message(): Int = when (this) {
    ActionOutcome.Approved -> R.string.notice_approved
    ActionOutcome.Rejected -> R.string.notice_rejected
    ActionOutcome.Replied -> R.string.notice_replied
    ActionOutcome.Chosen -> R.string.notice_chosen
    ActionOutcome.ApprovalsOff -> R.string.notice_approvals_off
    ActionOutcome.SecretNeeded -> R.string.notice_secret_needed
    ActionOutcome.TerminalOff -> R.string.notice_terminal_off
    ActionOutcome.TypedNotSent -> R.string.notice_typed_not_sent
    ActionOutcome.StillWaiting -> R.string.agent_task_still_waiting
    ActionOutcome.MovedOn -> R.string.notice_moved_on
    ActionOutcome.MenuShown -> R.string.notice_menu_shown
    ActionOutcome.Empty -> R.string.notice_empty
    ActionOutcome.TooLong -> R.string.notice_too_long
    ActionOutcome.Unpaired -> R.string.notice_unpaired
    ActionOutcome.Refused -> R.string.notice_refused
    ActionOutcome.TimedOut -> R.string.notice_timed_out
    ActionOutcome.NodeNotReady -> R.string.tailnet_not_ready
    ActionOutcome.NodeLogin -> R.string.tailnet_not_ready_login
    ActionOutcome.StillSending -> R.string.notice_still_sending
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
        if (intent.action == AppExit.ACTION) {
            // Android 12+ asks for the unlock first; older ones ignore the tap while locked.
            if (context.getSystemService(KeyguardManager::class.java)?.isDeviceLocked != true) AppExit.exit(context)
            return
        }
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
        if (action == NoticeAction.OPEN) {
            // Android 12+ blocks this trampoline; notices open the app through [pendingIntent] instead.
            val opened = runCatching { app.startActivity(Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            showOutcome(app, id, if (opened.isSuccess) ActionOutcome.Gone else ActionOutcome.Failed)
            return
        }
        val job = ReplyJob.of(intent, action, id, System.currentTimeMillis()) ?: run {
            showOutcome(app, id, ActionOutcome.Gone)
            return
        }
        if (!inFlight.add(id)) return
        // The buttons go at once, so the notice cannot fire again while this runs.
        post(app, id, R.string.notice_sending, timeout = false, opens = false)
        if (action == NoticeAction.REPLY && replyTooLong(job.text)) {
            inFlight -= id
            showOutcome(app, id, ActionOutcome.TooLong)
            return
        }
        val pressedNs = System.nanoTime()
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                // The notice was drawn again while the reply job sends its earlier press: this
                // press would be dropped by the job's uniqueness, so it says so instead.
                if (ReplyWorker.pending(app, id)) {
                    showOutcome(app, id, ActionOutcome.StillSending)
                    return@launch
                }
                // A cold node takes longer than a press may run: nothing is sent now, and the reply
                // job waits for the node, warmed here so it may be up by the time the job runs.
                if (pressHandsOff(action, Tailnet.needsColdStart(hostOf(job.origin)), Tailnet.status.value.phase) && ReplyWorker.enqueue(app, job)) {
                    Tailnet.refresh()
                    return@launch
                }
                val outcome = perform(app, job, budgetLeft(BUDGET_MS, pressedNs, System.nanoTime()))
                // The request never left the phone, so the job may send it once the node runs.
                val status = Tailnet.status.value
                if (handOff(outcome, status, Tailnet.active()) && ReplyWorker.enqueue(app, job)) return@launch
                finish(app, job, shownOutcome(outcome, status))
            } finally {
                inFlight -= id
                pending.finish()
            }
        }
    }

    companion object {
        private val inFlight: MutableSet<Int> = ConcurrentHashMap.newKeySet()

        /**
         * Runs `job` within `budgetMs`: a timeout is [ActionOutcome.TimedOut] (or TypedNotSent once
         * the words reached the prompt), and a node that could not carry it [ActionOutcome.NodeNotReady].
         */
        internal suspend fun perform(context: Context, job: ReplyJob, budgetMs: Long): ActionOutcome {
            val deadline = System.nanoTime() + budgetMs * 1_000_000
            val progress = ReplyProgress()
            val late = { if (progress.typed) ActionOutcome.TypedNotSent else ActionOutcome.TimedOut }
            return bounded(budgetMs, late) {
                settle(job.action) { act(context, job, progress, budgetMs) { (deadline - System.nanoTime()) / 1_000_000 } }
            }
        }

        /** Shows `outcome` in place of the notice, and keeps a terminal's refusal for the watcher. */
        internal fun finish(context: Context, job: ReplyJob, outcome: ActionOutcome) {
            if (outcome.refusesReplies) ReplyRefusals.add(job.origin)
            showOutcome(context, job.noticeId, outcome)
        }

        private fun hostOf(origin: String): String =
            runCatching { URI(origin).host.orEmpty().removePrefix("[").removeSuffix("]") }.getOrDefault("")

        private suspend fun act(context: Context, job: ReplyJob, progress: ReplyProgress, budgetMs: Long, timeLeft: () -> Long): ActionOutcome {
            val server = Store(context).load().firstOrNull { it.origin == job.origin } ?: return ActionOutcome.Gone
            val api = Api(server.origin, server.token)
            val paneId = job.paneId
            return when (job.action) {
                NoticeAction.APPROVE, NoticeAction.REJECT -> {
                    if (job.kind == NoticeKind.TASK.name) {
                        // An agent task's approval, not a queue proposal's.
                        decideTaskOn(job.action, job.proposalId, { api.approveTask(it) }, { api.denyTask(it) })
                    } else {
                        decideOn(job.action, job.proposalId, api::decide)
                    }
                }
                NoticeAction.CHOOSE -> {
                    val question = decodeQuestion(job.questionJson)
                    chooseOn(paneId, job.fingerprint, question, job.choiceNumber, job.choiceLabel, { api.agents().agents }, timeLeft, budgetMs) { q, c, words ->
                        api.answer(paneId.orEmpty(), q, c, words, null)
                    }
                }
                NoticeAction.REPLY -> {
                    val kind = job.kind?.let { runCatching { NoticeKind.valueOf(it) }.getOrNull() } ?: NoticeKind.BLOCKED
                    if (kind == NoticeKind.EVENT) {
                        sendCommandTo(paneId, job.text, { api.agents().agents }, timeLeft, budgetMs, progress) { input ->
                            api.typeInto(paneId.orEmpty(), input, null)
                        }
                    } else {
                        replyOrChooseOn(
                            paneId = paneId,
                            fingerprint = job.fingerprint,
                            question = decodeQuestion(job.questionJson),
                            text = job.text,
                            agents = { api.agents().agents },
                            timeLeft = timeLeft,
                            budgetMs = budgetMs,
                            progress = progress,
                            answer = { q, c, words -> api.answer(paneId.orEmpty(), q, c, words, null) },
                            type = { input -> api.typeInto(paneId.orEmpty(), input, null) },
                            showsMenu = {
                                // Unknown counts as a menu, except on a computer whose OFA predates the route.
                                try {
                                    api.question(paneId.orEmpty(), null) != null
                                } catch (cancelled: CancellationException) {
                                    throw cancelled
                                } catch (failure: Exception) {
                                    // Nothing was sent: the press goes to the reply job, not to "a menu shows".
                                    if (isNodeNotReady(failure)) throw failure
                                    !routeMissing(failure)
                                }
                            },
                        )
                    }
                }
                NoticeAction.OPEN -> ActionOutcome.Gone
            }
        }

        private fun showOutcome(context: Context, id: Int, outcome: ActionOutcome) {
            if (outcome == ActionOutcome.Gone) {
                runCatching { context.getSystemService(NotificationManager::class.java)?.cancel(id) }
                return
            }
            post(context, id, outcome.message(), timeout = outcome.success, opens = !outcome.success)
        }

        // The line names no agent or computer, so it is safe on a lock screen with the app lock on.
        private fun post(context: Context, id: Int, @StringRes text: Int, timeout: Boolean, opens: Boolean) {
            // A reply that finishes after Exit takes its notice away instead of putting one back.
            if (AppExit.exited(context)) {
                runCatching { context.getSystemService(NotificationManager::class.java)?.cancel(id) }
                return
            }
            Notifier.ensureChannels(context)
            val builder = Notification.Builder(context, NotificationContract.CHANNEL)
                .setSmallIcon(R.drawable.ic_notify)
                .setContentTitle("OFA")
                .setContentText(context.getString(text))
                .setOnlyAlertOnce(true)
                .setAutoCancel(true)
            // A failure stays until tapped or until the watcher sees its item leave.
            if (timeout) builder.setTimeoutAfter(SUCCESS_SHOWN_MS)
            if (opens) builder.setContentIntent(openApp(context, id))
            val manager = context.getSystemService(NotificationManager::class.java)
            runCatching { manager?.notify(id, builder.build()) }
            // Exit may have set its flag and cancelled everything between the check above and this post.
            if (AppExit.exited(context)) runCatching { manager?.cancel(id) }
        }

        /**
         * The PendingIntent for `notice`'s `action` button. Open goes straight to the app, since
         * Android 12+ refuses an activity started from a receiver; the rest come here. The
         * notice id is the request code, so each notice's buttons keep their own extras.
         */
        fun pendingIntent(context: Context, notice: Notice, action: NoticeAction): PendingIntent {
            if (action == NoticeAction.OPEN) return openApp(context, notice.id, notice.origin, notice.paneId)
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

        fun choicePendingIntent(
            context: Context,
            notice: Notice,
            choice: QuestionChoice,
            slotIndex: Int,
        ): PendingIntent {
            val intent = Intent(context, NotificationActions::class.java)
                .setAction(NoticeAction.CHOOSE.intent)
                .setData("ofa-notice://${notice.id}/choice/${choice.number}".toUri())
            notice.extras().forEach { (key, value) ->
                when (value) {
                    is String -> intent.putExtra(key, value)
                    is Int -> intent.putExtra(key, value)
                    is Long -> intent.putExtra(key, value)
                }
            }
            intent.putExtra(NotificationContract.EXTRA_CHOICE_NUMBER, choice.number)
            intent.putExtra(NotificationContract.EXTRA_CHOICE_LABEL, choice.label)
            return PendingIntent.getBroadcast(
                context,
                choiceRequestCode(notice.id, slotIndex),
                intent,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
        }

        internal fun openApp(
            context: Context,
            id: Int,
            origin: String? = null,
            paneId: String? = null,
        ): PendingIntent {
            val intent = Intent(context, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            if (!origin.isNullOrEmpty()) {
                intent.putExtra(io.github.thangvofastboy.ofa.remote.widget.EXTRA_ORIGIN, origin)
                intent.putExtra(
                    io.github.thangvofastboy.ofa.remote.widget.EXTRA_TAB,
                    io.github.thangvofastboy.ofa.remote.widget.TAB_CHAT,
                )
                if (!paneId.isNullOrEmpty()) {
                    intent.putExtra(io.github.thangvofastboy.ofa.remote.widget.EXTRA_PANE_ID, paneId)
                }
            }
            return PendingIntent.getActivity(
                context,
                id,
                intent,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
        }
    }
}
