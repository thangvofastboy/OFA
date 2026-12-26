package io.github.thangvofastboy.ofa.remote

import android.app.Notification
import android.content.Context
import android.content.Intent
import android.app.RemoteInput
import androidx.core.content.edit
import androidx.work.CoroutineWorker
import androidx.work.Data
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** How long the reply job waits for a stopped Tailscale node before it acts anyway. */
private const val NODE_WAIT_MS = 15_000L

/** The reply job's time for the action itself; it has no broadcast's ten seconds to keep to. */
internal const val REPLY_JOB_BUDGET_MS = 60_000L

/** A press older than this is not sent: whoever pressed it has moved on, and the computer may have too. */
internal const val REPLY_MAX_AGE_MS = 3 * 60_000L

private const val TAG = "ofa-reply"

// Notice id to the press time of the job acting on it; written before the request, kept across processes.
private const val ACTING_PREFS = "reply_acting"

// Below Android 12 expedited work runs as a foreground service, which shows this one line.
private const val SENDING_ID = 0x7a12

/**
 * Whether a finished press goes to the reply job: only when the node was not ready, so nothing
 * left the phone, and the node may still come up by itself. One waiting for a login, or switched
 * off, shows its result at once.
 */
internal fun handOff(outcome: ActionOutcome, status: TailnetStatus, nodeActive: Boolean): Boolean =
    outcome == ActionOutcome.NodeNotReady && nodeActive && !loginOpen(status)

/** A not-ready node's line names the login while one is waiting. */
internal fun shownOutcome(outcome: ActionOutcome, status: TailnetStatus): ActionOutcome =
    if (outcome == ActionOutcome.NodeNotReady && loginOpen(status)) ActionOutcome.NodeLogin else outcome

/** What a reply job's run does before it sends anything. */
internal enum class ReplyRun {
    Act,

    /** A run of this press already began sending and was stopped: it may have arrived, so it is not sent again. */
    Interrupted,

    /** Pressed more than [REPLY_MAX_AGE_MS] ago (or the clock moved that far back). */
    Expired,
}

/** `actingSince` is the press time a stopped run left behind for this notice, if any. */
internal fun replyRun(actingSince: Long?, pressedAt: Long, nowMs: Long, maxAgeMs: Long = REPLY_MAX_AGE_MS): ReplyRun {
    val age = nowMs - pressedAt
    return when {
        actingSince == pressedAt -> ReplyRun.Interrupted
        age > maxAgeMs || age < -maxAgeMs -> ReplyRun.Expired
        else -> ReplyRun.Act
    }
}

/** Whether a reply job for a notice still waits or runs, from its unique work's states. */
internal fun stillSending(states: Iterable<WorkInfo.State>): Boolean = states.any { !it.isFinished }

/** A request that found the node not ready, bare or as the [NotSent] a request wraps it in. */
internal fun isNodeNotReady(failure: Throwable): Boolean = failure is TailnetNotReady || (failure as? NotSent)?.cause is TailnetNotReady

/**
 * Whether a press goes straight to the reply job, sending nothing now: its computer needs the
 * node, and the node is stopped or still starting, which may take longer than a press may run.
 * A node waiting for a login fails at once instead, as before.
 */
internal fun pressHandsOff(action: NoticeAction, nodeNeeded: Boolean, phase: TailnetPhase): Boolean =
    action != NoticeAction.OPEN && nodeNeeded && phase != TailnetPhase.Running && phase != TailnetPhase.NeedsLogin

/** Typed words past what a computer takes are refused at the button; they also keep the job's data small. */
internal fun replyTooLong(text: String?): Boolean = text != null && text.toByteArray(Charsets.UTF_8).size > MAX_ANSWER_BYTES

internal fun replyWorkName(noticeId: Int): String = "$TAG-$noticeId"

/** One press, as the receiver got it and the reply job gets it back: the notice's extras and the typed words. */
internal data class ReplyJob(
    val action: NoticeAction,
    val noticeId: Int,
    val origin: String,
    val kind: String?,
    val proposalId: Long,
    val paneId: String?,
    val fingerprint: String?,
    val questionJson: String?,
    val choiceNumber: Int,
    val choiceLabel: String?,
    val text: String?,
    /** Wall-clock time of the press, for [replyRun]. */
    val pressedAt: Long,
) {
    fun toMap(): Map<String, Any> = buildMap {
        put(ACTION, action.name)
        put(NOTICE, noticeId)
        put(ORIGIN, origin)
        kind?.let { put(KIND, it) }
        put(PROPOSAL, proposalId)
        paneId?.let { put(PANE, it) }
        fingerprint?.let { put(FINGERPRINT, it) }
        questionJson?.let { put(QUESTION, it) }
        put(CHOICE, choiceNumber)
        choiceLabel?.let { put(LABEL, it) }
        text?.let { put(TEXT, it) }
        put(PRESSED, pressedAt)
    }

    companion object {
        private const val ACTION = "action"
        private const val NOTICE = "notice"
        private const val ORIGIN = "origin"
        private const val KIND = "kind"
        private const val PROPOSAL = "proposal"
        private const val PANE = "pane"
        private const val FINGERPRINT = "fingerprint"
        private const val QUESTION = "question"
        private const val CHOICE = "choice"
        private const val LABEL = "label"
        private const val TEXT = "text"
        private const val PRESSED = "pressed"

        /** The job `map` holds, or null for a broken one, which is then dropped. */
        fun fromMap(map: Map<String, Any?>): ReplyJob? {
            val action = NoticeAction.entries.firstOrNull { it.name == map[ACTION] } ?: return null
            val id = (map[NOTICE] as? Int)?.takeIf { it >= FIRST_NOTICE_ID } ?: return null
            val origin = map[ORIGIN] as? String ?: return null
            val pressedAt = map[PRESSED] as? Long ?: return null
            return ReplyJob(
                action = action,
                noticeId = id,
                origin = origin,
                kind = map[KIND] as? String,
                proposalId = map[PROPOSAL] as? Long ?: 0,
                paneId = map[PANE] as? String,
                fingerprint = map[FINGERPRINT] as? String,
                questionJson = map[QUESTION] as? String,
                choiceNumber = map[CHOICE] as? Int ?: -1,
                choiceLabel = map[LABEL] as? String,
                text = map[TEXT] as? String,
                pressedAt = pressedAt,
            )
        }

        fun of(intent: Intent, action: NoticeAction, noticeId: Int, pressedAt: Long): ReplyJob? {
            val origin = intent.getStringExtra(NotificationContract.EXTRA_ORIGIN) ?: return null
            return ReplyJob(
                action = action,
                noticeId = noticeId,
                origin = origin,
                kind = intent.getStringExtra(NotificationContract.EXTRA_NOTICE_KIND),
                proposalId = intent.getLongExtra(NotificationContract.EXTRA_PROPOSAL_ID, 0),
                paneId = intent.getStringExtra(NotificationContract.EXTRA_PANE_ID),
                fingerprint = intent.getStringExtra(NotificationContract.EXTRA_FINGERPRINT),
                questionJson = intent.getStringExtra(NotificationContract.EXTRA_QUESTION_JSON),
                choiceNumber = intent.getIntExtra(NotificationContract.EXTRA_CHOICE_NUMBER, -1),
                choiceLabel = intent.getStringExtra(NotificationContract.EXTRA_CHOICE_LABEL),
                text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(NotificationContract.REMOTE_INPUT_REPLY)?.toString(),
                pressedAt = pressedAt,
            )
        }
    }
}

/**
 * A notification press whose computer is on the tailnet while the app's node was not ready: it
 * waits for the node (a cold start takes longer than a press may run), then acts as the press
 * would have, and replaces the "sending" line with the result. Nothing had left the phone.
 *
 * WorkManager may run a job again (a system stop, the process killed). A run marks the notice
 * just before it sends; a run that finds its own press marked ends without sending, since the
 * first may have arrived. A run stopped while it waited for the node sent nothing and acts.
 */
class ReplyWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun getForegroundInfo(): ForegroundInfo {
        val context = Language.wrap(applicationContext)
        val line = Notification.Builder(context, BubbleService.statusChannel(context))
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle("OFA")
            .setContentText(context.getString(R.string.notice_sending))
            .build()
        return ForegroundInfo(SENDING_ID, line)
    }

    override suspend fun doWork(): Result {
        val app = applicationContext
        val job = ReplyJob.fromMap(inputData.keyValueMap) ?: return Result.success()
        // The result line follows the app's language, which the application context does not.
        val shown = Language.wrap(app)
        if (AppExit.exited(app)) {
            NotificationActions.finish(shown, job, ActionOutcome.Gone)
            return Result.success()
        }
        val acting = app.getSharedPreferences(ACTING_PREFS, Context.MODE_PRIVATE)
        val key = replyWorkName(job.noticeId)
        val actingSince = { if (acting.contains(key)) acting.getLong(key, 0) else null }
        if (replyRun(actingSince(), job.pressedAt, System.currentTimeMillis()) == ReplyRun.Act) {
            withContext(Dispatchers.IO) { Tailnet.awaitRunning(NODE_WAIT_MS) }
        }
        // Checked again: the wait may have taken the press past its age.
        val outcome = when (replyRun(actingSince(), job.pressedAt, System.currentTimeMillis())) {
            ReplyRun.Interrupted, ReplyRun.Expired -> ActionOutcome.TimedOut
            ReplyRun.Act -> {
                // Synchronous, so the mark is on disk before anything is sent.
                acting.edit(commit = true) { putLong(key, job.pressedAt) }
                shownOutcome(NotificationActions.perform(app, job, REPLY_JOB_BUDGET_MS), Tailnet.status.value)
            }
        }
        NotificationActions.finish(shown, job, outcome)
        // After the result line: dying in between shows "did not answer" again rather than sending twice.
        acting.edit(commit = true) { remove(key) }
        return Result.success()
    }

    companion object {
        /**
         * Queues `job`, once per notice (the receiver refuses a second press first, see [pending]).
         * False when it could not be queued (its data too large, WorkManager refused): the press
         * acts now. No network constraint: without one the node's wait and the request fail and
         * say so, where a constraint would hold the press silently until it expires.
         */
        internal fun enqueue(context: Context, job: ReplyJob): Boolean = runCatching {
            val request = OneTimeWorkRequestBuilder<ReplyWorker>()
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .setInputData(Data.Builder().putAll(job.toMap()).build())
                .addTag(TAG)
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork(replyWorkName(job.noticeId), ExistingWorkPolicy.KEEP, request)
        }.isSuccess

        /**
         * Whether a job for `noticeId` waits or runs. A lookup that fails or takes too long counts
         * as pending: refusing a press is safer than sending it twice. Blocks briefly: never on
         * the main thread.
         */
        internal fun pending(context: Context, noticeId: Int): Boolean = runCatching {
            val infos = WorkManager.getInstance(context).getWorkInfosForUniqueWork(replyWorkName(noticeId)).get(PENDING_LOOKUP_S, TimeUnit.SECONDS)
            stillSending(infos.map { it.state })
        }.getOrDefault(true)

        /** For [AppExit]: no press answers after Exit. */
        internal fun cancelAll(context: Context) {
            runCatching { WorkManager.getInstance(context).cancelAllWorkByTag(TAG) }
            context.getSharedPreferences(ACTING_PREFS, Context.MODE_PRIVATE).edit { clear() }
        }

        private const val PENDING_LOOKUP_S = 1L
    }
}
