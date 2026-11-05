package io.github.thangvofastboy.ofa.remote

import android.app.PendingIntent
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import androidx.annotation.RequiresApi

/**
 * Quick settings tile: toggle the floating bubble from Android's control center.
 */
@RequiresApi(Build.VERSION_CODES.N)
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
            val intent = Intent(
                Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                Uri.parse("package:$packageName"),
            ).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                val pending = PendingIntent.getActivity(
                    context,
                    0,
                    intent,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                )
                startActivityAndCollapse(pending)
            } else {
                @Suppress("DEPRECATION")
                startActivityAndCollapse(intent)
            }
            return
        }

        val currentState = qsTile?.state ?: Tile.STATE_INACTIVE
        val newState = if (currentState == Tile.STATE_ACTIVE) {
            Prefs.setBubble(context, false)
            BubbleService.stop(context)
            Tile.STATE_INACTIVE
        } else {
            Prefs.setBubble(context, true)
            BubbleService.start(context)
            Tile.STATE_ACTIVE
        }
        qsTile?.state = newState
        qsTile?.updateTile()
    }

    private fun updateTileState() {
        val tile = qsTile ?: return
        val enabled = Prefs.bubble(applicationContext) && Settings.canDrawOverlays(applicationContext)
        tile.state = if (enabled) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.updateTile()
    }
}
