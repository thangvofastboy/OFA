package io.github.thangvofastboy.ofa.remote

import android.app.ActivityManager
import android.content.Context
import android.widget.Toast
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.edit

/**
 * What [BubbleService.sync] does. Exited wins over every setting. Hibernate: Saver while the
 * app is hidden, so the monitor service does not run. It needs no pairings read, so a sticky
 * restart or a boot in Saver ends at once instead of starting the service to ask the store.
 */
internal enum class BackgroundPlan { Stop, Start, AskStore, Hibernate }

internal fun backgroundPlan(
    exited: Boolean,
    wantOverlay: Boolean,
    wantAlerts: Boolean,
    hasComputers: Boolean?,
    mode: RunMode,
    visible: Boolean,
): BackgroundPlan = when {
    exited || (!wantOverlay && !wantAlerts) -> BackgroundPlan.Stop
    mode == RunMode.Saver && !visible -> BackgroundPlan.Hibernate
    hasComputers == null -> BackgroundPlan.AskStore
    hasComputers -> BackgroundPlan.Start
    else -> BackgroundPlan.Stop
}

/**
 * Whether a starting monitor service stays up under `plan`. AskStore stays: the guards that ask
 * know no pairings, and the service runs on as it did before run modes, also with none paired
 * (its loop stops only when neither the bubble nor alerts are wanted).
 */
internal fun keepsRunning(plan: BackgroundPlan): Boolean = plan == BackgroundPlan.Start || plan == BackgroundPlan.AskStore

/**
 * Exit: ends everything the app keeps running in the background (the monitor service, the
 * Tailscale node, its notifications, every task) and keeps it ended until the user opens OFA
 * again ([resume]). Reboots, app updates and a sticky service restart read [exited] and stay
 * stopped. The process is left for Android to reap: killing it would race the node's stop and
 * pending preference writes.
 */
object AppExit {
    /** The notification action that exits; handled by [NotificationActions]. */
    const val ACTION = "io.github.thangvofastboy.ofa.remote.EXIT"

    // Its own file: BubbleService listens on the settings file and would wake on every write.
    private const val FILE = "app_exit"
    private const val EXITED = "exited"

    private fun prefs(context: Context) = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    fun exited(context: Context): Boolean = prefs(context).getBoolean(EXITED, false)

    /**
     * The user opened OFA: clears the flag and brings the background work back. No-op unless
     * exited. An activity calls this before it is started, and [Hibernate] syncs when OFA comes
     * to the front; syncing here too would plan for a hidden app first (one extra stop and start
     * in Saver). So only an already visible app syncs now, and a caller with no screen (the tile)
     * starts what it needs itself.
     */
    fun resume(context: Context) {
        if (!exited(context)) return
        val app = context.applicationContext
        prefs(app).edit { remove(EXITED) }
        if (BubbleService.appVisible()) BubbleService.sync(app)
    }

    /** Main thread. The flag goes first so nothing restarts meanwhile; finishing the tasks always runs. */
    fun exit(context: Context) {
        val app = context.applicationContext
        prefs(app).edit(commit = true) { putBoolean(EXITED, true) }
        runCatching { BubbleService.stop(app) }
        runCatching { Hibernate.exit(app) }
        runCatching { ReplyWorker.cancelAll(app) }
        runCatching { Tailnet.shutdown() }
        runCatching { NotificationManagerCompat.from(app).cancelAll() }
        app.getSystemService(ActivityManager::class.java)?.appTasks?.forEach { task -> runCatching { task.finishAndRemoveTask() } }
        // Below Android 13 the app context is not in the in-app language.
        Toast.makeText(Language.wrap(app), R.string.exit_done, Toast.LENGTH_LONG).show()
    }
}
