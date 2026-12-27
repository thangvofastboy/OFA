package io.github.thangvofastboy.ofa.remote

import android.app.Application
import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.core.content.edit
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

/** How long Saver keeps the monitor after OFA is hidden, so a quick switch away and back costs nothing. */
internal const val HIBERNATE_GRACE_MS = 60_000L

/** What a Hibernate plan does now. */
internal enum class HibernateStep {
    /** The grace delay runs: it decides when it ends, and whatever runs keeps running until then. */
    Wait,

    /** A Tailscale login needs the process and its node: the monitor runs and the delay starts over. */
    KeepForLogin,

    /** The monitor stops and the periodic job takes over. */
    Hibernate,
}

internal fun hibernateStep(graceRunning: Boolean, loginPending: Boolean): HibernateStep = when {
    graceRunning -> HibernateStep.Wait
    loginPending -> HibernateStep.KeepForLogin
    else -> HibernateStep.Hibernate
}

/** What a run of the periodic job does. Cancel ends the job for good; Skip waits for the next period. */
internal enum class JobAction { Cancel, Skip, Run }

/** `serviceRunning`: the monitor of this process still runs (the grace delay, a login) and polls itself. */
internal fun jobAction(
    exited: Boolean,
    visible: Boolean,
    mode: RunMode,
    alerts: Boolean,
    interactive: Boolean,
    notifyScreenOff: Boolean,
    serviceRunning: Boolean,
): JobAction = when {
    exited || visible || mode != RunMode.Saver || !alerts -> JobAction.Cancel
    serviceRunning || (!interactive && !notifyScreenOff) -> JobAction.Skip
    else -> JobAction.Run
}

/** The job posts only if OFA was not opened since it began (`generation` moved) and is not open now. */
internal fun mayPost(startGeneration: Long, nowGeneration: Long, visible: Boolean): Boolean = startGeneration == nowGeneration && !visible

/** Whether this round put up a notice the user may answer from the notification: blocked, approval or task. */
internal fun postedActionable(before: Set<NoticeKey>, after: Set<NoticeKey>): Boolean =
    (after - before).any { it.kind == NoticeKind.BLOCKED || it.kind == NoticeKind.PROPOSAL || it.kind == NoticeKind.TASK }

/** Balanced keeps the node for an answer to a notice just posted, as the Saver job always does. */
internal fun keepsForAnswer(mode: RunMode, before: Set<NoticeKey>, after: Set<NoticeKey>): Boolean =
    mode == RunMode.Balanced && postedActionable(before, after)

/**
 * A login is open or was needed when the last process saw the node (`reloginNoticed`): the job
 * then leaves tailnet computers alone, or each run would start the node and open a new login.
 */
internal fun loginBlocked(status: TailnetStatus, reloginNoticed: Boolean): Boolean = loginOpen(status) || reloginNoticed

internal fun jobUsesNode(anyNeedsNode: Boolean, loginBlocked: Boolean): Boolean = anyNeedsNode && !loginBlocked

/** A computer that needs the node is polled only once the node runs; it is simply not polled this run otherwise. */
internal fun jobPolls(needsNode: Boolean, nodeReady: Boolean): Boolean = !needsNode || nodeReady

/** The notification ids a starting service keeps: those of the notices its loaded state still tracks. */
internal fun sparedNoticeIds(kept: Set<NoticeKey>, shownMore: Set<String>): Set<Int> =
    kept.mapTo(HashSet(), ::noticeId) + shownMore.map(::moreId)

/**
 * Saver's hibernation. While OFA is hidden in Saver, a [HIBERNATE_GRACE_MS] delay keeps the monitor; then
 * it stops and [HibernateWorker] checks every 15 minutes. Opening OFA ends it: [generation] moves
 * on (a job running then posts nothing), the delay and the job are cancelled, and the monitor
 * comes back through [BubbleService.sync]. The delay lives on the main thread.
 */
object Hibernate : DefaultLifecycleObserver {
    private const val JOB = "ofa-hibernate"
    private const val PERIOD_MIN = 15L

    /** Moves on each time OFA is opened. */
    val generation = AtomicLong()

    private val main = Handler(Looper.getMainLooper())
    private val graceEnd = Runnable(::graceEnded)
    private var graceRunning = false
    private lateinit var app: Context

    /** From [OfaApp.onCreate]. */
    fun register(application: Application) {
        app = application
        ProcessLifecycleOwner.get().lifecycle.addObserver(this)
    }

    override fun onStart(owner: LifecycleOwner) {
        generation.incrementAndGet()
        cancelGrace()
        cancelJob(app)
        BubbleService.sync(app)
        Tailnet.warmAfterIdleStop()
    }

    override fun onStop(owner: LifecycleOwner) {
        if (Prefs.runMode(app) == RunMode.Saver && !AppExit.exited(app)) {
            startGrace()
            // Planned now, its first run a period away (past the delay): a process killed during
            // the delay still leaves it. It skips its runs while the monitor runs.
            enqueue(app)
        }
        // The node's idle stop is looked at only after a request; with none to come it needs this.
        Tailnet.scheduleIdleStop()
    }

    /** [BubbleService.sync]'s Hibernate plan. Main thread. */
    internal fun settle(context: Context) {
        when (hibernateStep(graceRunning, loginPending())) {
            HibernateStep.Wait -> Unit
            HibernateStep.KeepForLogin -> {
                BubbleService.start(context)
                startGrace()
            }
            HibernateStep.Hibernate -> {
                BubbleService.stop(context)
                enqueue(context)
            }
        }
    }

    /** For a starting monitor whose plan is Hibernate: true when it ends now, the job having taken over. Main thread. */
    internal fun endsService(context: Context): Boolean = when (hibernateStep(graceRunning, loginPending())) {
        HibernateStep.Wait -> false
        HibernateStep.KeepForLogin -> {
            startGrace()
            false
        }
        HibernateStep.Hibernate -> {
            enqueue(context)
            true
        }
    }

    /** For [AppExit.exit], main thread: no delay, no job, and no saved notices from before the Exit. */
    internal fun exit(context: Context) {
        cancelGrace()
        cancelJob(context)
        context.getSharedPreferences(NOTICE_PREFS, Context.MODE_PRIVATE).edit { clear() }
    }

    internal fun cancelJob(context: Context) {
        runCatching { WorkManager.getInstance(context).cancelUniqueWork(JOB) }
    }

    // As the job reads it: a node waiting for a login, or one that gave its URL.
    private fun loginPending(): Boolean = loginOpen(Tailnet.status.value)

    private fun startGrace() {
        main.removeCallbacks(graceEnd)
        graceRunning = true
        main.postDelayed(graceEnd, HIBERNATE_GRACE_MS)
    }

    private fun cancelGrace() {
        main.removeCallbacks(graceEnd)
        graceRunning = false
    }

    /** Planned again: settings, pairings or the mode may have changed during the delay. */
    private fun graceEnded() {
        graceRunning = false
        if (!BubbleService.appVisible()) BubbleService.sync(app)
    }

    // Keeping a job already planned leaves it on its schedule; the first run is a period away.
    // WorkManager 2.7 (the version Glance brings) has no UPDATE policy; KEEP does the same here,
    // since the request never changes.
    private fun enqueue(context: Context) {
        if (AppExit.exited(context)) return
        val request = PeriodicWorkRequestBuilder<HibernateWorker>(PERIOD_MIN, TimeUnit.MINUTES)
            .setInitialDelay(PERIOD_MIN, TimeUnit.MINUTES)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        runCatching { WorkManager.getInstance(context).enqueueUniquePeriodicWork(JOB, ExistingPeriodicWorkPolicy.KEEP, request) }
    }
}
