package io.github.thangvofastboy.ofa.remote

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Re-arms the alert monitor after a reboot or an app update, which both end
 * [BubbleService]; until now it came back only when the user opened the app.
 * [BubbleService.sync] starts it only while alerts or the bubble are on and a
 * computer is paired, never in Saver ([RunMode]) while the app is hidden, and
 * never after the user exited OFA ([AppExit]).
 *
 * Limits: BOOT_COMPLETED is one of the exemptions that let an app start a
 * foreground service from the background. Android 15 refuses that start from
 * BOOT_COMPLETED for the dataSync, camera, mediaPlayback, phoneCall,
 * mediaProjection and microphone types; this service is specialUse, which is
 * not on that list. If a later Android or a ROM refuses it anyway,
 * [BubbleService.start] catches the refusal and alerts resume when the app is
 * next opened, as before. Android never sends BOOT_COMPLETED to an app the user
 * force-stopped or has not opened since install.
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val app = context.applicationContext
        // Keeps the process alive while the pairings are read off the main thread.
        val pending = goAsync()
        CoroutineScope(Dispatchers.IO).launch {
            try {
                // Saved here, off the main thread, so the plan there reads no pairing store.
                Prefs.ensureRunMode(app)
                val hasComputers = Store(app).load().isNotEmpty()
                withContext(Dispatchers.Main) { BubbleService.sync(app, hasComputers) }
            } finally {
                pending.finish()
            }
        }
    }
}
