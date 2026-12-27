package io.github.thangvofastboy.ofa.remote

import android.content.Context
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.content.edit
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import io.github.thangvofastboy.ofa.remote.widget.FleetWidget
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.net.URI

/** How long a run waits for a stopped Tailscale node before it leaves the tailnet computers for the next run. */
private const val NODE_WAIT_MS = 15_000L

/** How long the node stays up after a run posted a notice the user may answer from the notification. */
internal const val ANSWER_KEEP_MS = 10 * 60_000L

/**
 * Saver's check while OFA is hidden and the monitor is stopped ([Hibernate]): one round of polls
 * and notices, from the saved fleet and notice state, saved again for the next run or the monitor.
 * It never stops the Tailscale node; the node's idle timer does.
 */
class HibernateWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext
        val generation = Hibernate.generation.get()
        Prefs.load(app)
        val interactive = app.getSystemService(PowerManager::class.java)?.isInteractive ?: true
        val action = jobAction(
            exited = AppExit.exited(app),
            visible = BubbleService.appVisible(),
            mode = Prefs.runMode(app),
            alerts = Prefs.alerts(app),
            interactive = interactive,
            notifyScreenOff = Prefs.notifyScreenOff,
            serviceRunning = BubbleService.isRunning,
        )
        when (action) {
            JobAction.Cancel -> {
                Hibernate.cancelJob(app)
                return Result.success()
            }
            JobAction.Skip -> return Result.success()
            JobAction.Run -> Unit
        }
        val store = Store(app)
        val fleetPrefs = app.getSharedPreferences(FLEET_PREFS, Context.MODE_PRIVATE)
        // A value of another type (a tampered file) throws; it reads as nothing saved.
        val saved = decodeFleet(try { fleetPrefs.getString(FLEET_KEY, null) } catch (_: ClassCastException) { null })
        val notices = loadShownNoticeState(app)
        val round = FleetRound(notices)
        val pollMs = bgPollMs(Prefs.runMode(app), Prefs.backgroundPollSec)
        var fleet = saved.restore().next(withContext(Dispatchers.IO) { store.load() }, emptyMap(), SystemClock.elapsedRealtime(), System.currentTimeMillis(), pollMs)
        val due = fleet.due(SystemClock.elapsedRealtime())
        val needsNode = due.associate { it.key() to Tailnet.needsNode(hostOf(it)) }
        val useNode = jobUsesNode(needsNode.values.any { it }, loginBlocked(Tailnet.status.value, Tailnet.reloginNoticed(app)))
        // Starting the node blocks: off the worker's default threads.
        val nodeReady = useNode && withContext(Dispatchers.IO) { Tailnet.awaitRunning(NODE_WAIT_MS) }
        val polled = round.pollAll(due.filter { jobPolls(needsNode[it.key()] == true, nodeReady) }) { true }
        fleet = fleet.next(
            withContext(Dispatchers.IO) { store.load() },
            polled.associate { it.server to it.poll },
            SystemClock.elapsedRealtime(),
            System.currentTimeMillis(),
            pollMs,
        )
        val origins = fleet.servers.mapTo(mutableSetOf()) { it.server.origin }
        NoticeLedger.retainOrigins(app, origins)
        round.retainOrigins(origins)
        // A computer not asked this run keeps the setting its notices were drawn with.
        val approve = polled.filter { it.approve != null }.associate { it.server.key() to it.approve }
        val abilities = fleet.servers.associate { state ->
            val origin = state.server.origin
            origin to Abilities(approve[state.server.key()] ?: notices.shownAbilities[origin]?.approve, ReplyRefusals.contains(origin))
        }
        val before = round.state().kept
        // On the main thread, as OFA coming to the front and Exit are, so neither can come between
        // the check and the save: then the monitor owns the notices again, or an Exit cleared them.
        val after = withContext(Dispatchers.Main.immediate) {
            // A monitor started meanwhile (a login) owns them too.
            if (!mayPost(generation, Hibernate.generation.get(), BubbleService.appVisible()) || AppExit.exited(app) || BubbleService.isRunning) {
                return@withContext null
            }
            // The round's text follows the app's language, which the application context does not.
            round.notices(Language.wrap(app), fleet, abilities, polled.associate { it.server.origin to it.events }) {}
            round.state().also { saveNoticeState(app, it) }
        } ?: return Result.success()
        val snapshot = fleet.snapshot(System.currentTimeMillis(), saved)
        if (!snapshot.sameContent(saved)) {
            fleetPrefs.edit { putString(FLEET_KEY, snapshot.encode()) }
            FleetWidget.refresh(app)
        }
        if (postedActionable(before, after.kept)) Tailnet.keepAlive(ANSWER_KEEP_MS)
        return Result.success()
    }

    private fun hostOf(server: Server): String =
        runCatching { URI(server.origin).host.orEmpty().removePrefix("[").removeSuffix("]") }.getOrDefault("")
}
