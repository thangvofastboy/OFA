package io.github.thangvofastboy.ofa.remote

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardReturn
import androidx.compose.material.icons.automirrored.rounded.SpeakerNotes
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.BatterySaver
import androidx.compose.material.icons.rounded.BubbleChart
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.ChatBubble
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Compress
import androidx.compose.material.icons.rounded.Contrast
import androidx.compose.material.icons.rounded.DoNotDisturbOn
import androidx.compose.material.icons.rounded.FilterList
import androidx.compose.material.icons.rounded.Fingerprint
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.LightMode
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Nightlight
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.PendingActions
import androidx.compose.material.icons.rounded.QuestionAnswer
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.VerticalAlignBottom
import androidx.compose.material.icons.rounded.Vibration
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VpnLock
import androidx.compose.ui.graphics.vector.ImageVector

/**
 * Every settings row with a leading icon, declared once: its section, title,
 * hint and icon. A group's rows get distinct tints from this list.
 */
internal enum class SettingRow(val section: SettingsSection, val title: Int, val hint: Int?, val icon: ImageVector) {
    AlertsEnabled(SettingsSection.Notifications, R.string.alerts_enabled, R.string.alerts_enabled_hint, Icons.Rounded.NotificationsActive),
    NotifyBlocked(SettingsSection.Notifications, R.string.notify_blocked, R.string.notify_blocked_hint, Icons.Rounded.QuestionAnswer),
    NotifyProposals(SettingsSection.Notifications, R.string.notify_proposals, R.string.notify_proposals_hint, Icons.Rounded.PendingActions),
    NotifyFinished(SettingsSection.Notifications, R.string.notify_finished, R.string.notify_finished_hint, Icons.Rounded.CheckCircle),
    NotifyCustom(SettingsSection.Notifications, R.string.notify_custom, R.string.notify_custom_hint, Icons.Rounded.AutoAwesome),
    NotifyOnlyFavorites(SettingsSection.Notifications, R.string.notify_only_favorites, R.string.notify_only_favorites_hint, Icons.Rounded.Star),
    NotifyInForeground(SettingsSection.Notifications, R.string.notify_in_foreground, R.string.notify_in_foreground_hint, Icons.Rounded.Visibility),
    NotifyQuickActions(SettingsSection.Notifications, R.string.notify_quick_actions, R.string.notify_quick_actions_hint, Icons.Rounded.TouchApp),
    NotifyScreenOff(SettingsSection.Notifications, R.string.notify_screen_off, R.string.notify_screen_off_hint, Icons.Rounded.Nightlight),
    QuietHours(SettingsSection.Notifications, R.string.quiet_hours, R.string.quiet_hours_hint, Icons.Rounded.DoNotDisturbOn),
    Language(SettingsSection.General, R.string.language, null, Icons.Rounded.Translate),
    Appearance(SettingsSection.General, R.string.appearance, R.string.appearance_hint, Icons.Rounded.Contrast),
    CompactHeaders(SettingsSection.General, R.string.compact_headers, R.string.compact_headers_hint, Icons.Rounded.Compress),
    ConfirmClose(SettingsSection.General, R.string.confirm_close, R.string.confirm_close_hint, Icons.Rounded.Close),
    ShowLoad(SettingsSection.General, R.string.show_load, R.string.show_load_hint, Icons.Rounded.Memory),
    ChatShowToolsSetting(SettingsSection.Chat, R.string.chat_show_tools_setting, R.string.chat_show_tools_hint, Icons.Rounded.Build),
    ChatShowNotes(SettingsSection.Chat, R.string.chat_show_notes, R.string.chat_show_notes_hint, Icons.AutoMirrored.Rounded.SpeakerNotes),
    ChatAutoScroll(SettingsSection.Chat, R.string.chat_auto_scroll, R.string.chat_auto_scroll_hint, Icons.Rounded.VerticalAlignBottom),
    ChatSlashSuggestions(SettingsSection.Chat, R.string.chat_slash_suggestions, R.string.chat_slash_suggestions_hint, Icons.Rounded.Tune),
    EnterSends(SettingsSection.Terminal, R.string.enter_sends, R.string.enter_sends_hint, Icons.AutoMirrored.Rounded.KeyboardReturn),
    Haptics(SettingsSection.Terminal, R.string.haptics, R.string.haptics_hint, Icons.Rounded.Vibration),
    KeepAwake(SettingsSection.Terminal, R.string.keep_awake, R.string.keep_awake_hint, Icons.Rounded.LightMode),
    TerminalKeysDefault(SettingsSection.Terminal, R.string.terminal_keys_default, R.string.terminal_keys_default_hint, Icons.Rounded.Keyboard),
    SmartTerminalTabs(SettingsSection.Terminal, R.string.smart_terminal_tabs, R.string.smart_terminal_tabs_hint, Icons.Rounded.FilterList),
    ReadAloud(SettingsSection.Voice, R.string.read_aloud, R.string.read_aloud_hint, Icons.AutoMirrored.Rounded.VolumeUp),
    VoiceLoop(SettingsSection.Voice, R.string.voice_loop, R.string.voice_loop_hint, Icons.Rounded.GraphicEq),
    // Its hint is the chosen mode's, shown under the segments.
    RunMode(SettingsSection.Background, R.string.run_mode, null, Icons.Rounded.BatterySaver),
    ChatBubble(SettingsSection.Background, R.string.chat_bubble, R.string.chat_bubble_hint, Icons.Rounded.ChatBubble),
    Bubble(SettingsSection.Background, R.string.bubble, R.string.bubble_hint, Icons.Rounded.BubbleChart),
    Lock(SettingsSection.Security, R.string.lock, R.string.lock_hint, Icons.Rounded.Fingerprint),
    TailnetTitle(SettingsSection.Network, R.string.tailnet_title, R.string.tailnet_hint, Icons.Rounded.VpnLock),
}

/** The titles of [section]'s rows, for their tints. */
internal fun settingTitles(section: SettingsSection): List<Int> =
    SettingRow.entries.filter { it.section == section }.map { it.title }
