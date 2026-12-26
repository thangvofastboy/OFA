package io.github.thangvofastboy.ofa.remote

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.provider.Settings
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import androidx.core.app.NotificationManagerCompat
import androidx.core.net.toUri

/**
 * Quick settings tile: toggle the floating bubble from Android's control center.
 */
class OfaTileService : TileService() {

    override fun onStartListening() {
        super.onStartListening()
        updateTileState()
    }

    override fun onClick() {
        super.onClick()
        val context = applicationContext
        val hasOverlay = Settings.canDrawOverlays(context)
        if (!hasOverlay) {
            open(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, "package:$packageName".toUri()))
            return
        }

        val currentState = qsTile?.state ?: Tile.STATE_INACTIVE
        // Turning the bubble on undoes Exit, first, so the service does not stop itself.
        if (currentState != Tile.STATE_ACTIVE) AppExit.resume(context)
        val newState = if (currentState == Tile.STATE_ACTIVE) {
            Prefs.setBubble(context, false)
            BubbleService.stop(context)
            Tile.STATE_INACTIVE
        } else {
            // Written before the start: the starting service reads it and would stop itself without it.
            Prefs.setBubble(context, true)
            if (BubbleService.start(context)) {
                // A tile cannot ask for a permission; without notifications the
                // bubble's alerts are silent, so their settings open instead.
                if (!NotificationManagerCompat.from(context).areNotificationsEnabled()) {
                    open(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
                }
                Tile.STATE_ACTIVE
            } else {
                // Refused by the system: the tile and the setting stay off.
                Prefs.setBubble(context, false)
                Tile.STATE_INACTIVE
            }
        }
        qsTile?.state = newState
        qsTile?.updateTile()
    }

    /** Opens a system screen over the collapsed shade. */
    private fun open(intent: Intent) {
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val pending = PendingIntent.getActivity(
                applicationContext,
                0,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            startActivityAndCollapse(pending)
        } else {
            startBelowFourteen(intent)
        }
    }

    /** Android 14 refuses this overload, so it is only reached below it. */
    @SuppressLint("StartActivityAndCollapseDeprecated")
    @Suppress("DEPRECATION")
    private fun startBelowFourteen(intent: Intent) {
        startActivityAndCollapse(intent)
    }

    // The tile shows the bubble setting. In Saver with OFA hidden the dot is not drawn even when it
    // is on (the monitor hibernates); it comes back with the monitor when OFA is opened.
    private fun updateTileState() {
        val tile = qsTile ?: return
        val enabled = Prefs.bubble(applicationContext) && Settings.canDrawOverlays(applicationContext) && !AppExit.exited(applicationContext)
        tile.state = if (enabled) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.updateTile()
    }
}
