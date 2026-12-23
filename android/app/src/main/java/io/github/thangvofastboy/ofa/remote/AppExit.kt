package io.github.thangvofastboy.ofa.remote

import android.app.ActivityManager
import android.content.Context
import android.widget.Toast
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.edit

/** What [BubbleService.sync] does. Exited wins over every setting. */
internal enum class BackgroundPlan { Stop, Start, AskStore }

internal fun backgroundPlan(exited: Boolean, wantOverlay: Boolean, wantAlerts: Boolean, hasComputers: Boolean?): BackgroundPlan = when {
    exited || (!wantOverlay && !wantAlerts) -> BackgroundPlan.Stop
    hasComputers == null -> BackgroundPlan.AskStore
    hasComputers -> BackgroundPlan.Start
    else -> BackgroundPlan.Stop
}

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

    /** The user opened OFA: clears the flag and brings the background work back. No-op unless exited. */
    fun resume(context: Context) {
        if (!exited(context)) return
        val app = context.applicationContext
        prefs(app).edit { remove(EXITED) }
        BubbleService.sync(app)
    }

    /** Main thread. The flag goes first so nothing restarts meanwhile; finishing the tasks always runs. */
    fun exit(context: Context) {
        val app = context.applicationContext
        prefs(app).edit(commit = true) { putBoolean(EXITED, true) }
        runCatching { BubbleService.stop(app) }
        runCatching { Tailnet.shutdown() }
        runCatching { NotificationManagerCompat.from(app).cancelAll() }
        app.getSystemService(ActivityManager::class.java)?.appTasks?.forEach { task -> runCatching { task.finishAndRemoveTask() } }
        // Below Android 13 the app context is not in the in-app language.
        Toast.makeText(Language.wrap(app), R.string.exit_done, Toast.LENGTH_LONG).show()
    }
}
