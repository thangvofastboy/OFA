package io.github.thangvofastboy.ofa.remote

import android.Manifest
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/** The phone's own settings, kept on it. */
object Prefs {
    private fun of(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun lock(context: Context) = of(context).getBoolean("lock", false)

    fun setLock(context: Context, on: Boolean) = of(context).edit().putBoolean("lock", on).apply()

    fun bubble(context: Context) = of(context).getBoolean("bubble", false)

    fun setBubble(context: Context, on: Boolean) = of(context).edit().putBoolean("bubble", on).apply()
}

@Composable
fun SettingsDialog(dismiss: () -> Unit) {
    val context = LocalContext.current
    var lock by remember { mutableStateOf(Prefs.lock(context)) }
    var bubble by remember { mutableStateOf(Prefs.bubble(context)) }
    // Alerts need the notification permission on Android 13 and later; the
    // bubble still works without it, only silently.
    val notify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }

    fun setBubble(on: Boolean) {
        if (on && !Settings.canDrawOverlays(context)) {
            context.startActivity(
                Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${context.packageName}"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            return
        }
        if (on && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            notify.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        bubble = on
        Prefs.setBubble(context, on)
        if (on) BubbleService.start(context) else BubbleService.stop(context)
    }

    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        title = { Text(stringResource(R.string.settings)) },
        text = {
            Column {
                Toggle(R.string.lock, R.string.lock_hint, lock) {
                    lock = it
                    Prefs.setLock(context, it)
                }
                Spacer(Modifier.size(12.dp))
                Toggle(R.string.bubble, R.string.bubble_hint, bubble, ::setBubble)
            }
        },
        confirmButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.done)) } },
    )
}

@Composable
private fun Toggle(title: Int, hint: Int, on: Boolean, change: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(stringResource(title))
            Text(stringResource(hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        Switch(checked = on, onCheckedChange = change)
    }
}
