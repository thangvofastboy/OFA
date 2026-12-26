package io.github.thangvofastboy.ofa.remote

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import android.widget.Toast
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Logout
import androidx.compose.material.icons.rounded.ChatBubble
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.NotificationsOff
import androidx.compose.material.icons.rounded.NotificationsPaused
import androidx.compose.material.icons.rounded.RestartAlt
import androidx.compose.material.icons.rounded.ZoomOutMap
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlin.math.abs

internal enum class SettingsSection(val labelRes: Int) {
    All(R.string.settings_filter_all),
    Notifications(R.string.settings_notifications),
    General(R.string.settings_general),
    Chat(R.string.settings_chat),
    Terminal(R.string.settings_terminal),
    Voice(R.string.settings_voice),
    Background(R.string.settings_background),
    Network(R.string.settings_network),
    Security(R.string.settings_security),
}

/** Each section's feature colour; "All" is only the filter chip. */
private val SettingsSection.hue: FeatureHue?
    get() = when (this) {
        SettingsSection.All -> null
        SettingsSection.Notifications -> FeatureHue.Agents
        SettingsSection.General -> FeatureHue.General
        SettingsSection.Chat -> FeatureHue.Chat
        SettingsSection.Terminal -> FeatureHue.Terminal
        SettingsSection.Voice -> FeatureHue.Chat
        SettingsSection.Background -> FeatureHue.Monitor
        SettingsSection.Network -> FeatureHue.Tailnet
        SettingsSection.Security -> FeatureHue.General
    }

/** The hue of the group a row sits in, so rows need not pass it. */
private val LocalRowTints = compositionLocalOf<Map<Int, IconTint>> { emptyMap() }

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun SettingsDialog(openChat: () -> Unit, dismiss: () -> Unit) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val language = remember { Language.get(context) }
    var lock by remember { mutableStateOf(Prefs.lock(context)) }
    var bubble by remember { mutableStateOf(Prefs.bubble(context)) }
    var selectedSection by remember { mutableStateOf(SettingsSection.All) }
    var confirmReset by remember { mutableStateOf(false) }
    val lifecycleOwner = LocalLifecycleOwner.current

    fun show(section: SettingsSection) = selectedSection == SettingsSection.All || selectedSection == section

    // Alerts need the notification permission on Android 13 and later; the
    // bubble still works without it, only silently.
    var notifyGranted by remember {
        mutableStateOf(
            Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED,
        )
    }
    val notify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        notifyGranted = granted
    }
    fun askNotifications() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            Prefs.markAskedNotify(context)
            notify.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            notifyGranted = true
        }
    }

    // Back from the system's overlay screen with it granted: start the bubble,
    // and ask for notifications then, as the direct path does.
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                notifyGranted = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
                    ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
                if (Prefs.bubble(context) && Settings.canDrawOverlays(context)) {
                    val was = bubble
                    if (BubbleService.start(context)) {
                        bubble = true
                        if (!was) askNotifications()
                    }
                }
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    fun setBubble(on: Boolean) {
        if (on && !Settings.canDrawOverlays(context)) {
            Prefs.setBubble(context, true)
            val perApp = Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, "package:${context.packageName}".toUri())
            val opened = runCatching { context.startActivity(perApp.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess ||
                runCatching {
                    context.startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                }.isSuccess
            if (!opened) Toast.makeText(context, R.string.bubble_failed, Toast.LENGTH_LONG).show()
            return
        }
        if (on) askNotifications()
        // Written first: the starting service reads it and would stop itself without it.
        Prefs.setBubble(context, on)
        if (on && !BubbleService.start(context)) {
            Prefs.setBubble(context, false)
            Toast.makeText(context, R.string.bubble_failed, Toast.LENGTH_LONG).show()
            return
        }
        bubble = on
        if (!on) BubbleService.sync(context)
    }

    fun openSystemNotificationChannels() {
        val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
            .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(intent) }
    }

    val scrollState = rememberScrollState()
    LaunchedEffect(selectedSection) { scrollState.scrollTo(0) }

    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(scrollState)
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
        ) {
            Text(stringResource(R.string.settings), style = MaterialTheme.typography.titleLarge)
            Spacer(Modifier.size(12.dp))
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SettingsSection.entries.forEach { section ->
                    FilterChip(
                        selected = selectedSection == section,
                        onClick = { selectedSection = section },
                        label = { Text(stringResource(section.labelRes), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    )
                }
            }

            if (show(SettingsSection.Notifications)) {
                Group(R.string.settings_notifications) {
                    Toggle(SettingRow.AlertsEnabled, Prefs.alerts) { on ->
                        Prefs.setAlerts(context, on)
                        if (on) askNotifications()
                        BubbleService.sync(context)
                    }
                    if (Prefs.alerts && !notifyGranted) {
                        Spacer(Modifier.size(8.dp))
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                stringResource(R.string.alerts_permission_needed),
                                style = MaterialTheme.typography.bodySmall,
                                color = Palette.warn,
                                modifier = Modifier.weight(1f),
                            )
                            FilledTonalButton(
                                onClick = ::askNotifications,
                                colors = ButtonDefaults.filledTonalButtonColors(
                                    containerColor = Palette.warn.copy(alpha = 0.2f),
                                    contentColor = Palette.warn,
                                ),
                            ) {
                                Text(stringResource(R.string.alerts_grant_permission))
                            }
                        }
                    }
                    if (Prefs.alerts) {
                        Spacer(Modifier.size(14.dp))
                        SubHeader(R.string.notify_types_title)
                        Spacer(Modifier.size(8.dp))
                        Toggle(SettingRow.NotifyBlocked, Prefs.notifyBlocked) {
                            Prefs.setNotifyBlocked(context, it)
                        }
                        Spacer(Modifier.size(12.dp))
                        Toggle(SettingRow.NotifyProposals, Prefs.notifyProposals) {
                            Prefs.setNotifyProposals(context, it)
                        }
                        Spacer(Modifier.size(12.dp))
                        Toggle(SettingRow.NotifyFinished, Prefs.notifyFinished) {
                            Prefs.setNotifyFinished(context, it)
                        }
                        Spacer(Modifier.size(12.dp))
                        Toggle(SettingRow.NotifyCustom, Prefs.notifyCustom) {
                            Prefs.setNotifyCustom(context, it)
                        }

                        Spacer(Modifier.size(14.dp))
                        SubHeader(R.string.notify_delivery_title)
                        Spacer(Modifier.size(8.dp))
                        Toggle(SettingRow.NotifyOnlyFavorites, Prefs.notifyOnlyFavorites) {
                            Prefs.setNotifyOnlyFavorites(context, it)
                        }
                        Spacer(Modifier.size(12.dp))
                        Toggle(SettingRow.NotifyInForeground, Prefs.notifyInForeground) {
                            Prefs.setNotifyInForeground(context, it)
                        }
                        Spacer(Modifier.size(12.dp))
                        Toggle(SettingRow.NotifyQuickActions, Prefs.notifyQuickActions) {
                            Prefs.setNotifyQuickActions(context, it)
                        }
                        Spacer(Modifier.size(12.dp))
                        Toggle(SettingRow.NotifyScreenOff, Prefs.notifyScreenOff) {
                            Prefs.setNotifyScreenOff(context, it)
                        }
                    }

                    Spacer(Modifier.size(14.dp))
                    Toggle(SettingRow.QuietHours, Prefs.quietEnabled) {
                        Prefs.setQuietEnabled(context, it)
                    }
                    if (Prefs.quietEnabled) {
                        Spacer(Modifier.size(8.dp))
                        HourStepperRow(
                            label = stringResource(R.string.quiet_start_label, formatHourLabel(Prefs.quietStart)),
                            onMinus = { Prefs.setQuietHours(context, Prefs.quietStart - 1, Prefs.quietEnd) },
                            onPlus = { Prefs.setQuietHours(context, Prefs.quietStart + 1, Prefs.quietEnd) },
                        )
                        Spacer(Modifier.size(4.dp))
                        HourStepperRow(
                            label = stringResource(R.string.quiet_end_label, formatHourLabel(Prefs.quietEnd)),
                            onMinus = { Prefs.setQuietHours(context, Prefs.quietStart, Prefs.quietEnd - 1) },
                            onPlus = { Prefs.setQuietHours(context, Prefs.quietStart, Prefs.quietEnd + 1) },
                        )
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
                    Spacer(Modifier.size(8.dp))
                    TextButton(onClick = ::openSystemNotificationChannels) {
                        Icon(Icons.Rounded.NotificationsPaused, null, Modifier.size(18.dp))
                        Spacer(Modifier.size(8.dp))
                        Text(stringResource(R.string.notify_system_channels))
                    }
                }
            }

            if (show(SettingsSection.General)) {
                Group(R.string.settings_general) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        RowIcon(SettingRow.Language)
                        Text(stringResource(R.string.language))
                    }
                    Spacer(Modifier.size(10.dp))
                    val names = listOf(stringResource(R.string.language_system), "Tiếng Việt", "English")
                    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                        Language.tags.forEachIndexed { index, tag ->
                            SegmentedButton(
                                selected = language == tag,
                                onClick = { if (language != tag && activity != null) Language.set(activity, tag) },
                                shape = SegmentedButtonDefaults.itemShape(index, Language.tags.size),
                                modifier = Modifier.fillMaxHeight(),
                                contentPadding = SegmentTightPadding,
                            ) { SegmentLabel(names[index]) }
                        }
                    }

                    Spacer(Modifier.size(14.dp))
                    AppearanceRow()

                    Spacer(Modifier.size(14.dp))
                    SubHeader(R.string.default_computer_tab)
                    Spacer(Modifier.size(8.dp))
                    val tabLabels = listOf(
                        R.string.tab_overview,
                        R.string.tab_agents,
                        R.string.tab_terminal,
                        R.string.tab_chat,
                    )
                    // Chips, not four segments: on a narrow phone a quarter of the row cannot hold "Tổng quan".
                    FlowRow(Modifier.selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        DefaultComputerTab.entries.forEachIndexed { index, dest ->
                            val picked = Prefs.defaultComputerTab == dest
                            FilterChip(
                                selected = picked,
                                onClick = { Prefs.setDefaultComputerTab(context, dest) },
                                label = { Text(stringResource(tabLabels[index]), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                modifier = Modifier.semantics { role = Role.RadioButton },
                                leadingIcon = if (picked) {
                                    { Icon(Icons.Rounded.Check, null, Modifier.size(FilterChipDefaults.IconSize)) }
                                } else {
                                    null
                                },
                            )
                        }
                    }

                    Spacer(Modifier.size(14.dp))
                    SubHeader(R.string.shown_tabs)
                    Spacer(Modifier.size(8.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        val shownTabs = barTabs(Prefs.hiddenTabs)
                        ComputerTab.entries.forEach { tab ->
                            FilterChip(
                                selected = tab in shownTabs,
                                onClick = { Prefs.toggleTabShown(context, tab) },
                                // The last shown tab stays: the bar is never empty.
                                enabled = shownTabs != listOf(tab),
                                label = { Text(stringResource(tab.label), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            )
                        }
                    }

                    Spacer(Modifier.size(14.dp))
                    SubHeader(R.string.notice_opens)
                    Spacer(Modifier.size(8.dp))
                    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                        NoticeOpens.entries.forEachIndexed { index, opens ->
                            SegmentedButton(
                                selected = Prefs.noticeOpens == opens,
                                onClick = { Prefs.setNoticeOpens(context, opens) },
                                // A hidden tab is never opened; a tap then lands on the first shown tab.
                                enabled = opens.tab !in Prefs.hiddenTabs,
                                shape = SegmentedButtonDefaults.itemShape(index, NoticeOpens.entries.size),
                                modifier = Modifier.fillMaxHeight(),
                            ) { SegmentLabel(stringResource(opens.tab.label)) }
                        }
                    }

                    Spacer(Modifier.size(14.dp))
                    SubHeader(R.string.shown_features)
                    Spacer(Modifier.size(8.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        AppFeature.entries.forEach { feature ->
                            FilterChip(
                                selected = Prefs.shows(feature),
                                onClick = { Prefs.toggleFeatureShown(context, feature) },
                                label = { Text(stringResource(feature.label), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            )
                        }
                    }

                    Spacer(Modifier.size(14.dp))
                    Toggle(SettingRow.CompactHeaders, Prefs.compactHeaders) {
                        Prefs.setCompactHeaders(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.ConfirmClose, Prefs.confirmClose) {
                        Prefs.setConfirmClose(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.ShowLoad, Prefs.showHealth) {
                        Prefs.setShowHealth(context, it)
                    }
                }
            }

            if (show(SettingsSection.Chat)) {
                Group(R.string.settings_chat) {
                    Toggle(SettingRow.ChatShowToolsSetting, Prefs.chatShowTools) {
                        Prefs.setChatShowTools(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.ChatShowNotes, Prefs.chatShowNotes) {
                        Prefs.setChatShowNotes(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.ChatAutoScroll, Prefs.chatAutoScroll) {
                        Prefs.setChatAutoScroll(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.ChatSlashSuggestions, Prefs.chatSlashSuggestions) {
                        Prefs.setChatSlashSuggestions(context, it)
                    }
                    Spacer(Modifier.size(14.dp))
                    SubHeader(R.string.chat_poll_mode)
                    Spacer(Modifier.size(8.dp))
                    val pollLabels = listOf(R.string.chat_poll_fast, R.string.chat_poll_normal, R.string.chat_poll_battery)
                    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                        ChatPollMode.entries.forEachIndexed { index, mode ->
                            SegmentedButton(
                                selected = Prefs.chatPollMode == mode,
                                onClick = { Prefs.setChatPollMode(context, mode) },
                                shape = SegmentedButtonDefaults.itemShape(index, ChatPollMode.entries.size),
                                modifier = Modifier.fillMaxHeight(),
                                contentPadding = SegmentTightPadding,
                            ) { SegmentLabel(stringResource(pollLabels[index])) }
                        }
                    }
                }
            }

            if (show(SettingsSection.Terminal)) {
                Group(R.string.settings_terminal) {
                    Toggle(SettingRow.EnterSends, Prefs.enterSends) {
                        Prefs.setEnterSends(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.Haptics, Prefs.haptics) {
                        Prefs.setHaptics(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.KeepAwake, Prefs.keepAwake) {
                        Prefs.setKeepAwake(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.TerminalKeysDefault, Prefs.terminalKeysDefault) {
                        Prefs.setTerminalKeysDefault(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.SmartTerminalTabs, Prefs.smartTerminalTabs) {
                        Prefs.setSmartTerminalTabs(context, it)
                    }
                    Spacer(Modifier.size(6.dp))
                    TextButton(onClick = { Prefs.resetZoom(context) }) {
                        Icon(Icons.Rounded.ZoomOutMap, null, Modifier.size(18.dp))
                        Spacer(Modifier.size(8.dp))
                        Text(stringResource(R.string.reset_zoom))
                    }
                }
            }

            if (show(SettingsSection.Voice)) {
                Group(R.string.settings_voice) {
                    Toggle(SettingRow.ReadAloud, Prefs.readAloud) {
                        Prefs.setReadAloud(context, it)
                    }
                    Spacer(Modifier.size(12.dp))
                    Toggle(SettingRow.VoiceLoop, Prefs.voiceLoop) {
                        Prefs.setVoiceLoop(context, it)
                    }
                    Spacer(Modifier.size(14.dp))
                    SubHeader(R.string.speech_rate)
                    Spacer(Modifier.size(8.dp))
                    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                        SPEECH_RATE_OPTIONS.forEachIndexed { index, rate ->
                            val label = if (rate == 1.0f) "1.0x" else "${rate}x"
                            SegmentedButton(
                                selected = abs(Prefs.speechRate - rate) < 0.04f,
                                onClick = { Prefs.setSpeechRate(context, rate) },
                                shape = SegmentedButtonDefaults.itemShape(index, SPEECH_RATE_OPTIONS.size),
                                modifier = Modifier.fillMaxHeight(),
                                contentPadding = SegmentTightPadding,
                            ) { SegmentLabel(label) }
                        }
                    }
                }
            }

            if (show(SettingsSection.Background)) {
                Group(R.string.settings_background) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        RowIcon(SettingRow.RunMode)
                        Text(stringResource(R.string.run_mode), Modifier.weight(1f))
                    }
                    Spacer(Modifier.size(6.dp))
                    // Stacked rows, not segments: "Performance" and "Tiết kiệm pin" do not fit a
                    // third of a narrow phone at a large font. The chosen mode's hint shows under it.
                    Column(Modifier.selectableGroup()) {
                        RunMode.entries.forEach { mode ->
                            val selected = Prefs.runMode == mode
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(12.dp))
                                    .selectable(selected = selected, role = Role.RadioButton) {
                                        Prefs.setRunMode(context, mode)
                                        BubbleService.sync(context)
                                    }
                                    .padding(vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = selected, onClick = null, modifier = Modifier.padding(horizontal = 8.dp))
                                Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
                                    Text(stringResource(mode.labelRes), fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal)
                                    if (selected) {
                                        Text(stringResource(mode.hintRes), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                                    }
                                }
                            }
                        }
                    }
                    // Balanced and Saver have fixed intervals; only Performance follows the user's choice.
                    if (Prefs.runMode == RunMode.Performance) {
                        Spacer(Modifier.size(14.dp))
                        SubHeader(R.string.background_poll_interval)
                        Spacer(Modifier.size(8.dp))
                        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                            val chosen = performancePollSec(Prefs.backgroundPollSec)
                            PERFORMANCE_POLL_OPTIONS.forEachIndexed { index, sec ->
                                val label = if (sec >= 60) "${sec / 60}m" else "${sec}s"
                                SegmentedButton(
                                    selected = chosen == sec,
                                    onClick = {
                                        Prefs.setBackgroundPollSec(context, sec)
                                        BubbleService.sync(context)
                                    },
                                    shape = SegmentedButtonDefaults.itemShape(index, PERFORMANCE_POLL_OPTIONS.size),
                                    modifier = Modifier.fillMaxHeight(),
                                    contentPadding = SegmentTightPadding,
                                ) { SegmentLabel(label) }
                            }
                        }
                    }
                    Spacer(Modifier.size(14.dp))
                    if (ChatBubble.supported) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            RowIcon(SettingRow.ChatBubble)
                            Column(Modifier.weight(1f).padding(end = 12.dp)) {
                                Text(stringResource(R.string.chat_bubble))
                                Text(stringResource(R.string.chat_bubble_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            }
                            FilledTonalButton(onClick = { openChat(); dismiss() }) { Text(stringResource(R.string.open)) }
                        }
                        Spacer(Modifier.size(14.dp))
                    }
                    Toggle(SettingRow.Bubble, bubble, ::setBubble)
                }
            }

            if (show(SettingsSection.Network)) {
                Group(R.string.settings_network) { TailnetSettings() }
            }

            if (show(SettingsSection.Security)) {
                Group(R.string.settings_security) {
                    Toggle(SettingRow.Lock, lock) {
                        if (it && !canUnlock(context)) {
                            Toast.makeText(context, R.string.lock_unavailable, Toast.LENGTH_LONG).show()
                            return@Toggle
                        }
                        lock = it
                        Prefs.setLock(context, it)
                        activity?.let { screen -> keepOutOfRecents(screen, it) }
                    }
                    Spacer(Modifier.size(14.dp))
                    OutlinedButton(
                        onClick = { confirmReset = true },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Icon(Icons.Rounded.RestartAlt, null, Modifier.size(18.dp))
                        Spacer(Modifier.size(8.dp))
                        Text(stringResource(R.string.settings_reset_defaults))
                    }
                    Spacer(Modifier.size(14.dp))
                    // Last: Exit finishes this screen's activity.
                    OutlinedButton(onClick = { dismiss(); AppExit.exit(context) }, modifier = Modifier.fillMaxWidth()) {
                        Icon(Icons.AutoMirrored.Rounded.Logout, null, Modifier.size(18.dp))
                        Spacer(Modifier.size(8.dp))
                        Text(stringResource(R.string.exit_app))
                    }
                    Text(stringResource(R.string.exit_app_hint), Modifier.padding(top = 6.dp), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                }
            }
        }
    }

    if (confirmReset) {
        AlertDialog(
            onDismissRequest = { confirmReset = false },
            containerColor = Popup.sheetColor,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.settings_reset_confirm_title)) },
            text = { Text(stringResource(R.string.settings_reset_confirm_body)) },
            dismissButton = {
                TextButton(onClick = { confirmReset = false }) { Text(stringResource(R.string.cancel)) }
            },
            confirmButton = {
                Button(
                    onClick = {
                        confirmReset = false
                        Prefs.resetDefaults(context)
                        BubbleService.sync(context)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.bad),
                ) { Text(stringResource(R.string.settings_reset_confirm_action)) }
            },
        )
    }
}

/** A titled card of related settings, edged and badged in its section's colour. */
@Composable
private fun Group(title: Int, content: @Composable () -> Unit) {
    // Found by title so call sites keep their shape (and other branches' new groups still compile).
    val hue = SettingsSection.entries.firstOrNull { it.labelRes == title }?.hue
    val shape = RoundedCornerShape(18.dp)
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
            .clip(shape)
            .background(Palette.raised)
            .then(if (hue != null) Modifier.border(1.dp, hue.edge(Palette.theme), shape) else Modifier)
            .padding(16.dp),
    ) {
        val tints = rememberTints(SettingsSection.entries.firstOrNull { it.labelRes == title }?.let(::settingTitles).orEmpty())
        CompositionLocalProvider(LocalRowTints provides tints, content = content)
    }
}

/** A row's leading icon: a badge in the row's own soft tint, distinct within its group. */
@Composable
private fun RowIcon(row: SettingRow) {
    TintIcon(row.icon, tintFor(row.title, LocalRowTints.current), Modifier.padding(end = 10.dp), size = 28.dp)
}

/** Follow the system, or keep the app dark or light. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AppearanceRow() {
    val context = LocalContext.current
    Row(verticalAlignment = Alignment.CenterVertically) {
        RowIcon(SettingRow.Appearance)
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.appearance))
            Text(stringResource(R.string.appearance_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
    }
    Spacer(Modifier.size(10.dp))
    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
        ThemeMode.entries.forEachIndexed { index, mode ->
            val label = when (mode) {
                ThemeMode.System -> R.string.theme_mode_system
                ThemeMode.Dark -> R.string.theme_mode_dark
                ThemeMode.Light -> R.string.theme_mode_light
            }
            SegmentedButton(
                selected = Palette.mode == mode,
                onClick = { Palette.setMode(context, mode) },
                shape = SegmentedButtonDefaults.itemShape(index, ThemeMode.entries.size),
                modifier = Modifier.fillMaxHeight(),
                contentPadding = SegmentTightPadding,
            ) { SegmentLabel(stringResource(label)) }
        }
    }
}

@Composable
private fun SubHeader(title: Int) {
    Text(
        stringResource(title),
        style = MaterialTheme.typography.labelMedium,
        fontWeight = FontWeight.SemiBold,
        color = Palette.muted,
    )
}

@Composable
private fun HourStepperRow(label: String, onMinus: () -> Unit, onPlus: () -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        TextButton(onClick = onMinus) { Text("−1h") }
        TextButton(onClick = onPlus) { Text("+1h") }
    }
}

/** Narrower sides for three or four segments on a phone; the vertical padding stays Material's 8dp. */
internal val SegmentTightPadding = PaddingValues(horizontal = 4.dp, vertical = 8.dp)

/**
 * A segmented button's label. Material3 measures the label at the full cell
 * width and then adds the check icon's room beside it, so a long label spills
 * out of its cell; this keeps the label inside and lets it wrap.
 */
@Composable
internal fun SegmentLabel(text: String, style: TextStyle = LocalTextStyle.current, maxLines: Int = 2) {
    Text(
        text,
        style = style,
        // One word never wraps: it would break mid-word ("Engli/sh"), so it ellipsizes instead.
        maxLines = if (text.any(Char::isWhitespace)) maxLines else 1,
        overflow = TextOverflow.Ellipsis,
        textAlign = TextAlign.Center,
        modifier = Modifier.layout { measurable, constraints ->
            val room = (SegmentedButtonDefaults.IconSize + 8.dp).roundToPx()
            val max = if (constraints.hasBoundedWidth) (constraints.maxWidth - room).coerceAtLeast(0) else constraints.maxWidth
            val placeable = measurable.measure(constraints.copy(minWidth = 0, maxWidth = max))
            layout(placeable.width, placeable.height) { placeable.place(0, 0) }
        },
    )
}

@Composable
internal fun Toggle(row: SettingRow, on: Boolean, change: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        RowIcon(row)
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(stringResource(row.title))
            row.hint?.let { Text(stringResource(it), style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
        }
        Switch(checked = on, onCheckedChange = change)
    }
}
