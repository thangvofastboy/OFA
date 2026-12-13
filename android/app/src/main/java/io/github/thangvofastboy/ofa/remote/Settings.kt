package io.github.thangvofastboy.ofa.remote

import androidx.core.content.ContextCompat
import android.content.pm.PackageManager
import androidx.core.net.toUri
import androidx.core.content.edit
import android.Manifest
import android.app.Activity
import android.app.LocaleManager
import android.content.res.Configuration
import android.os.LocaleList
import java.util.Locale
import androidx.activity.compose.LocalActivity
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.background
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.rounded.ChatBubble
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.ui.draw.clip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.BubbleChart
import androidx.compose.material.icons.rounded.DoNotDisturbOn
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material.icons.automirrored.rounded.KeyboardReturn
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.LightMode
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.NotificationsOff
import androidx.compose.material.icons.rounded.Vibration
import androidx.compose.material.icons.rounded.ZoomOutMap
import androidx.compose.material3.Icon
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/** The phone's own settings, kept on it. */
object Prefs {
    // Held as state too, so a change in Settings applies at once.
    var keepAwake by mutableStateOf(false)
        private set
    var haptics by mutableStateOf(true)
        private set
    var enterSends by mutableStateOf(false)
        private set
    var showHealth by mutableStateOf(true)
        private set

    /** Off until turned on: it says the conversation out loud (see ReadAloud). */
    var readAloud by mutableStateOf(false)
        private set

    /** Hands-free Voice Loop: after ReadAloud finishes speaking a reply, open voice input. */
    var voiceLoop by mutableStateOf(false)
        private set

    var quietEnabled by mutableStateOf(false)
        private set
    var quietStart by mutableIntStateOf(22)
        private set
    var quietEnd by mutableIntStateOf(7)
        private set
    var mutedWorkspaces by mutableStateOf<Set<String>>(emptySet())
        private set
    var mutedAgents by mutableStateOf<Set<String>>(emptySet())
        private set

    /** True once the user has dismissed the "hold a tab's name to rename it" hint. */
    var renameHintSeen by mutableStateOf(true)
        private set

    /** The SharedPreferences file; BubbleService listens to it for the app lock. */
    internal const val FILE = "settings"

    private fun of(context: Context) = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    fun load(context: Context) {
        val prefs = of(context)
        keepAwake = prefs.getBoolean("keep_awake", false)
        haptics = prefs.getBoolean("haptics", true)
        enterSends = prefs.getBoolean("enter_sends", false)
        showHealth = prefs.getBoolean("show_health", true)
        readAloud = prefs.getBoolean("read_aloud", false)
        voiceLoop = prefs.getBoolean("voice_loop", false)
        quietEnabled = prefs.getBoolean("quiet_enabled", false)
        quietStart = prefs.getInt("quiet_start", 22)
        quietEnd = prefs.getInt("quiet_end", 7)
        mutedWorkspaces = prefs.getStringSet("muted_workspaces", emptySet())?.toSet().orEmpty()
        mutedAgents = prefs.getStringSet("muted_agents", emptySet())?.toSet().orEmpty()
        renameHintSeen = prefs.getBoolean("rename_hint_seen", false)
    }

    fun markRenameHintSeen(context: Context) {
        renameHintSeen = true
        of(context).edit { putBoolean("rename_hint_seen", true) }
    }

    fun setKeepAwake(context: Context, on: Boolean) {
        keepAwake = on
        of(context).edit { putBoolean("keep_awake", on) }
    }

    fun setHaptics(context: Context, on: Boolean) {
        haptics = on
        of(context).edit { putBoolean("haptics", on) }
    }

    fun setEnterSends(context: Context, on: Boolean) {
        enterSends = on
        of(context).edit { putBoolean("enter_sends", on) }
    }

    fun setShowHealth(context: Context, on: Boolean) {
        showHealth = on
        of(context).edit { putBoolean("show_health", on) }
    }

    fun setReadAloud(context: Context, on: Boolean) {
        readAloud = on
        of(context).edit { putBoolean("read_aloud", on) }
        if (!on && voiceLoop) setVoiceLoop(context, false)
    }

    fun setVoiceLoop(context: Context, on: Boolean) {
        voiceLoop = on
        of(context).edit { putBoolean("voice_loop", on) }
        if (on && !readAloud) setReadAloud(context, true)
    }

    fun setQuietEnabled(context: Context, on: Boolean) {
        quietEnabled = on
        of(context).edit { putBoolean("quiet_enabled", on) }
    }

    fun setQuietHours(context: Context, start: Int, end: Int) {
        val s = ((start % 24) + 24) % 24
        val e = ((end % 24) + 24) % 24
        quietStart = s
        quietEnd = e
        of(context).edit { putInt("quiet_start", s).putInt("quiet_end", e) }
    }

    fun toggleMutedAgent(context: Context, paneId: String) {
        val next = if (paneId in mutedAgents) mutedAgents - paneId else mutedAgents + paneId
        mutedAgents = next
        of(context).edit { putStringSet("muted_agents", next) }
    }

    fun clearMuted(context: Context) {
        mutedAgents = emptySet()
        mutedWorkspaces = emptySet()
        of(context).edit { putStringSet("muted_agents", emptySet()).putStringSet("muted_workspaces", emptySet()) }
    }

    /** Back to the fitted size the terminal starts at. */
    fun resetZoom(context: Context) {
        context.getSharedPreferences("look", Context.MODE_PRIVATE).edit { putFloat("zoom", 1f) }
        zoomResets += 1
    }

    /** Counts resets, so an open terminal picks the size up at once. */
    var zoomResets by mutableIntStateOf(0)
        private set

    fun lock(context: Context) = of(context).getBoolean("lock", false)

    fun setLock(context: Context, on: Boolean) = of(context).edit { putBoolean("lock", on) }

    fun bubble(context: Context) = of(context).getBoolean("bubble", false)

    fun setBubble(context: Context, on: Boolean) = of(context).edit { putBoolean("bubble", on) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsDialog(openChat: () -> Unit, dismiss: () -> Unit) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val language = remember { Language.get(context) }
    var lock by remember { mutableStateOf(Prefs.lock(context)) }
    var bubble by remember { mutableStateOf(Prefs.bubble(context)) }
    val lifecycleOwner = LocalLifecycleOwner.current

    // Alerts need the notification permission on Android 13 and later; the
    // bubble still works without it, only silently.
    val notify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    fun askNotifications() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notify.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    // Back from the system's overlay screen with it granted: start the bubble,
    // and ask for notifications then, as the direct path does.
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME && Prefs.bubble(context) && Settings.canDrawOverlays(context)) {
                // Starting a running bubble again does nothing, so this also
                // brings back one the system stopped.
                val was = bubble
                if (BubbleService.start(context)) {
                    bubble = true
                    if (!was) askNotifications()
                }
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    fun setBubble(on: Boolean) {
        if (on && !Settings.canDrawOverlays(context)) {
            Prefs.setBubble(context, true)
            // Some ROMs have no per-app screen; the list of apps is the fallback.
            val perApp = Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, "package:${context.packageName}".toUri())
            val opened = runCatching { context.startActivity(perApp.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess ||
                runCatching {
                    context.startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                }.isSuccess
            if (!opened) Toast.makeText(context, R.string.bubble_failed, Toast.LENGTH_LONG).show()
            return
        }
        if (on) askNotifications()
        if (on && !BubbleService.start(context)) {
            Toast.makeText(context, R.string.bubble_failed, Toast.LENGTH_LONG).show()
            return
        }
        if (!on) BubbleService.stop(context)
        bubble = on
        Prefs.setBubble(context, on)
    }

    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
        ) {
            Text(stringResource(R.string.settings), style = MaterialTheme.typography.titleLarge)
            Group(R.string.settings_general) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.Translate, null, Modifier.padding(end = 14.dp).size(24.dp), tint = Palette.accent)
                    Text(stringResource(R.string.language))
                }
                Spacer(Modifier.size(10.dp))
                val names = listOf(stringResource(R.string.language_system), "Tiếng Việt", "English")
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                    Language.tags.forEachIndexed { index, tag ->
                        SegmentedButton(
                            selected = language == tag,
                            onClick = { if (language != tag && activity != null) Language.set(activity, tag) },
                            shape = SegmentedButtonDefaults.itemShape(index, Language.tags.size),
                        ) { Text(names[index], maxLines = 1) }
                    }
                }
                Spacer(Modifier.size(14.dp))
                Toggle(R.string.show_load, R.string.show_load_hint, Icons.Rounded.Memory, Prefs.showHealth) { Prefs.setShowHealth(context, it) }
                Spacer(Modifier.size(14.dp))
                Toggle(R.string.read_aloud, R.string.read_aloud_hint, Icons.AutoMirrored.Rounded.VolumeUp, Prefs.readAloud) { Prefs.setReadAloud(context, it) }
                Spacer(Modifier.size(14.dp))
                Toggle(R.string.voice_loop, R.string.voice_loop_hint, Icons.Rounded.GraphicEq, Prefs.voiceLoop) { Prefs.setVoiceLoop(context, it) }
            }
            Group(R.string.settings_notifications) {
                Toggle(R.string.quiet_hours, R.string.quiet_hours_hint, Icons.Rounded.DoNotDisturbOn, Prefs.quietEnabled) {
                    Prefs.setQuietEnabled(context, it)
                }
                if (Prefs.quietEnabled) {
                    Spacer(Modifier.size(8.dp))
                    Row(Modifier.fillMaxWidth()) {
                        TextButton(onClick = { Prefs.setQuietHours(context, (Prefs.quietStart + 1) % 24, Prefs.quietEnd) }) {
                            Text(stringResource(R.string.quiet_start_label, formatHourLabel(Prefs.quietStart)))
                        }
                        Spacer(Modifier.weight(1f))
                        TextButton(onClick = { Prefs.setQuietHours(context, Prefs.quietStart, (Prefs.quietEnd + 1) % 24) }) {
                            Text(stringResource(R.string.quiet_end_label, formatHourLabel(Prefs.quietEnd)))
                        }
                    }
                }
                val mutedCount = Prefs.mutedAgents.size + Prefs.mutedWorkspaces.size
                if (mutedCount > 0) {
                    Spacer(Modifier.size(8.dp))
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.NotificationsOff, null, Modifier.padding(end = 14.dp).size(22.dp), tint = Palette.muted)
                        Text(
                            stringResource(R.string.muted_targets_count, mutedCount),
                            style = MaterialTheme.typography.bodySmall,
                            color = Palette.muted,
                            modifier = Modifier.weight(1f),
                        )
                        TextButton(onClick = { Prefs.clearMuted(context) }) {
                            Text(stringResource(R.string.muted_clear_all))
                        }
                    }
                }
            }
            Group(R.string.settings_floating) {
                if (ChatBubble.supported) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.ChatBubble, null, Modifier.padding(end = 14.dp).size(24.dp), tint = Palette.accent)
                        Column(Modifier.weight(1f).padding(end = 12.dp)) {
                            Text(stringResource(R.string.chat_bubble))
                            Text(stringResource(R.string.chat_bubble_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                        FilledTonalButton(onClick = { openChat(); dismiss() }) { Text(stringResource(R.string.open)) }
                    }
                    Spacer(Modifier.size(14.dp))
                }
                Toggle(R.string.bubble, R.string.bubble_hint, Icons.Rounded.BubbleChart, bubble, ::setBubble)
            }
            Group(R.string.settings_security) {
                Toggle(R.string.lock, R.string.lock_hint, Icons.Rounded.Fingerprint, lock) {
                    if (it && !canUnlock(context)) {
                        Toast.makeText(context, R.string.lock_unavailable, Toast.LENGTH_LONG).show()
                        return@Toggle
                    }
                    lock = it
                    Prefs.setLock(context, it)
                    activity?.let { screen -> keepOutOfRecents(screen, it) }
                }
            }
            Group(R.string.settings_terminal) {
                Toggle(R.string.enter_sends, R.string.enter_sends_hint, Icons.AutoMirrored.Rounded.KeyboardReturn, Prefs.enterSends) { Prefs.setEnterSends(context, it) }
                Spacer(Modifier.size(14.dp))
                Toggle(R.string.haptics, R.string.haptics_hint, Icons.Rounded.Vibration, Prefs.haptics) { Prefs.setHaptics(context, it) }
                Spacer(Modifier.size(14.dp))
                Toggle(R.string.keep_awake, R.string.keep_awake_hint, Icons.Rounded.LightMode, Prefs.keepAwake) { Prefs.setKeepAwake(context, it) }
                Spacer(Modifier.size(6.dp))
                TextButton(onClick = { Prefs.resetZoom(context) }) {
                    Icon(Icons.Rounded.ZoomOutMap, null, Modifier.size(18.dp))
                    Spacer(Modifier.size(8.dp))
                    Text(stringResource(R.string.reset_zoom))
                }
            }
        }
    }
}

/** A titled card of related settings. */
@Composable
private fun Group(title: Int, content: @Composable () -> Unit) {
    Spacer(Modifier.size(18.dp))
    Text(
        stringResource(title).uppercase(),
        style = MaterialTheme.typography.labelMedium,
        color = Palette.muted,
        modifier = Modifier.padding(start = 4.dp, bottom = 8.dp),
    )
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(Palette.raised)
            .padding(16.dp),
    ) { content() }
}

@Composable
private fun Toggle(title: Int, hint: Int, icon: ImageVector, on: Boolean, change: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, Modifier.padding(end = 14.dp).size(24.dp), tint = Palette.accent)
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(stringResource(title))
            Text(stringResource(hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        Switch(checked = on, onCheckedChange = change)
    }
}

/**
 * The app's language, apart from the phone's: "" follows the phone. Android 13
 * and later keep it themselves (and list it in the system's app languages);
 * earlier versions read it here as each screen and the bubble start.
 */
object Language {
    val tags = listOf("", "vi", "en")

    private fun of(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun get(context: Context): String =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.getSystemService(LocaleManager::class.java).applicationLocales.get(0)?.language.orEmpty()
        } else {
            of(context).getString("language", "").orEmpty()
        }

    /** Applies `tag` at once: Android 13+ recreates the screens; earlier, this does. */
    fun set(activity: Activity, tag: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            activity.getSystemService(LocaleManager::class.java).applicationLocales =
                if (tag.isEmpty()) LocaleList.getEmptyLocaleList() else LocaleList.forLanguageTags(tag)
            return
        }
        of(activity).edit { putString("language", tag) }
        activity.recreate()
    }

    /** `base` in the chosen language, for Android 12 and earlier. */
    fun wrap(base: Context): Context {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) return base
        val tag = of(base).getString("language", "").orEmpty()
        if (tag.isEmpty()) return base
        val config = Configuration(base.resources.configuration)
        config.setLocale(Locale.forLanguageTag(tag))
        return base.createConfigurationContext(config)
    }
}
