package io.github.thangvofastboy.ofa.remote

import android.app.Activity
import android.app.LocaleManager
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.os.LocaleList
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import java.util.Locale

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

    /** Speech rate multiplier for ReadAloud text-to-speech. */
    var speechRate by mutableFloatStateOf(1.0f)
        private set

    /** Background/foreground agent & question system notifications (does not require floating bubble). */
    var alerts by mutableStateOf(true)
        private set
    var notifyBlocked by mutableStateOf(true)
        private set
    var notifyProposals by mutableStateOf(true)
        private set
    var notifyFinished by mutableStateOf(true)
        private set
    var notifyCustom by mutableStateOf(true)
        private set
    var notifyOnlyFavorites by mutableStateOf(false)
        private set
    var notifyInForeground by mutableStateOf(true)
        private set
    var notifyQuickActions by mutableStateOf(true)
        private set
    var notifyScreenOff by mutableStateOf(true)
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

    /** Background check interval (seconds) when the app is not visible. */
    var backgroundPollSec by mutableIntStateOf(30)
        private set

    /** What keeps running while the app is hidden; see [RunMode]. */
    var runMode by mutableStateOf(RunMode.Balanced)
        private set

    /** General UX preferences. */
    var defaultComputerTab by mutableStateOf(DefaultComputerTab.Overview)
        private set
    var compactHeaders by mutableStateOf(true)
        private set
    var confirmClose by mutableStateOf(true)
        private set

    /** Bottom tabs the user hid; empty shows every tab (see [toggleTab]). */
    var hiddenTabs by mutableStateOf<Set<ComputerTab>>(emptySet())
        private set
    var noticeOpens by mutableStateOf(NoticeOpens.Chat)
        private set
    var hiddenFeatures by mutableStateOf<Set<AppFeature>>(emptySet())
        private set

    /** True once the user has dismissed the "hold a tab's name to rename it" hint. */
    var renameHintSeen by mutableStateOf(true)
        private set

    /** When true, the Terminal tab dropdown shows only favorites, running agents, or unread finished tabs. */
    var smartTerminalTabs by mutableStateOf(false)
        private set

    /** When true, Terminal opens with the compact special keys strip expanded. */
    var terminalKeysDefault by mutableStateOf(false)
        private set

    /** When true, the Chat tab shows tool call pills (`edit_file`, `read_file`, ...). Default off. */
    var chatShowTools by mutableStateOf(false)
        private set

    /** When true, the Chat tab shows system notes and status pills. */
    var chatShowNotes by mutableStateOf(true)
        private set

    /** When true, Chat automatically scrolls down when new messages arrive. */
    var chatAutoScroll by mutableStateOf(true)
        private set

    /** When true, typing `/` in Chat or Terminal shows slash command suggestions. */
    var chatSlashSuggestions by mutableStateOf(true)
        private set

    /** Adaptive refresh speed for the Chat transcript feed. */
    var chatPollMode by mutableStateOf(ChatPollMode.Normal)
        private set

    /** The SharedPreferences file; BubbleService listens to it for the app lock and filters. */
    internal const val FILE = "settings"

    private fun of(context: Context) = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    fun notifyFilter(): NotifyFilter = NotifyFilter(
        blocked = notifyBlocked,
        proposals = notifyProposals,
        finished = notifyFinished,
        custom = notifyCustom,
        onlyFavorites = notifyOnlyFavorites,
        quickActions = notifyQuickActions,
    )

    fun load(context: Context) {
        val prefs = of(context)
        keepAwake = prefs.getBoolean("keep_awake", false)
        haptics = prefs.getBoolean("haptics", true)
        enterSends = prefs.getBoolean("enter_sends", false)
        showHealth = prefs.getBoolean("show_health", true)
        readAloud = prefs.getBoolean("read_aloud", false)
        voiceLoop = prefs.getBoolean("voice_loop", false)
        speechRate = normalizeSpeechRate(prefs.getFloat("speech_rate", 1.0f))
        alerts = prefs.getBoolean("alerts", true)
        notifyBlocked = prefs.getBoolean("notify_blocked", true)
        notifyProposals = prefs.getBoolean("notify_proposals", true)
        notifyFinished = prefs.getBoolean("notify_finished", true)
        notifyCustom = prefs.getBoolean("notify_custom", true)
        notifyOnlyFavorites = prefs.getBoolean("notify_only_favorites", false)
        notifyInForeground = prefs.getBoolean("notify_in_foreground", true)
        notifyQuickActions = prefs.getBoolean("notify_quick_actions", true)
        notifyScreenOff = prefs.getBoolean("notify_screen_off", true)
        quietEnabled = prefs.getBoolean("quiet_enabled", false)
        quietStart = prefs.getInt("quiet_start", 22)
        quietEnd = prefs.getInt("quiet_end", 7)
        mutedWorkspaces = prefs.getStringSet("muted_workspaces", emptySet())?.toSet().orEmpty()
        mutedAgents = prefs.getStringSet("muted_agents", emptySet())?.toSet().orEmpty()
        backgroundPollSec = normalizeBackgroundPollSec(prefs.getInt("background_poll_sec", 30))
        runMode = runMode(context)
        // Saved once, so a later pairing or poll setting does not move an existing install's mode.
        if (RunMode.fromKey(prefs.getString("run_mode", null)) == null) prefs.edit { putString("run_mode", runMode.key) }
        defaultComputerTab = DefaultComputerTab.fromKey(prefs.getString("default_computer_tab", null))
        compactHeaders = prefs.getBoolean("compact_headers", true)
        confirmClose = prefs.getBoolean("confirm_close", true)
        hiddenTabs = prefs.getStringSet("hidden_tabs", null).orEmpty().let { keys -> ComputerTab.entries.filter { it.key in keys }.toSet() }
        noticeOpens = NoticeOpens.fromKey(prefs.getString("notice_opens", null))
        hiddenFeatures = prefs.getStringSet("hidden_features", null).orEmpty().let { keys -> AppFeature.entries.filter { it.key in keys }.toSet() }
        renameHintSeen = prefs.getBoolean("rename_hint_seen", false)
        smartTerminalTabs = prefs.getBoolean("smart_terminal_tabs", false)
        terminalKeysDefault = prefs.getBoolean("terminal_keys_default", false)
        chatShowTools = prefs.getBoolean("chat_show_tools", false)
        chatShowNotes = prefs.getBoolean("chat_show_notes", true)
        chatAutoScroll = prefs.getBoolean("chat_auto_scroll", true)
        chatSlashSuggestions = prefs.getBoolean("chat_slash_suggestions", true)
        chatPollMode = ChatPollMode.fromKey(prefs.getString("chat_poll_mode", null))
    }

    fun markRenameHintSeen(context: Context) {
        renameHintSeen = true
        of(context).edit { putBoolean("rename_hint_seen", true) }
    }

    fun setSmartTerminalTabs(context: Context, on: Boolean) {
        smartTerminalTabs = on
        of(context).edit { putBoolean("smart_terminal_tabs", on) }
    }

    fun setTerminalKeysDefault(context: Context, on: Boolean) {
        terminalKeysDefault = on
        of(context).edit { putBoolean("terminal_keys_default", on) }
    }

    fun setChatShowTools(context: Context, on: Boolean) {
        chatShowTools = on
        of(context).edit { putBoolean("chat_show_tools", on) }
    }

    fun setChatShowNotes(context: Context, on: Boolean) {
        chatShowNotes = on
        of(context).edit { putBoolean("chat_show_notes", on) }
    }

    fun setChatAutoScroll(context: Context, on: Boolean) {
        chatAutoScroll = on
        of(context).edit { putBoolean("chat_auto_scroll", on) }
    }

    fun setChatSlashSuggestions(context: Context, on: Boolean) {
        chatSlashSuggestions = on
        of(context).edit { putBoolean("chat_slash_suggestions", on) }
    }

    fun setChatPollMode(context: Context, mode: ChatPollMode) {
        chatPollMode = mode
        of(context).edit { putString("chat_poll_mode", mode.key) }
    }

    fun setDefaultComputerTab(context: Context, tab: DefaultComputerTab) {
        defaultComputerTab = tab
        of(context).edit { putString("default_computer_tab", tab.key) }
    }

    fun toggleTabShown(context: Context, tab: ComputerTab) {
        hiddenTabs = toggleTab(hiddenTabs, tab)
        of(context).edit { putStringSet("hidden_tabs", hiddenTabs.map { it.key }.toSet()) }
    }

    fun setNoticeOpens(context: Context, opens: NoticeOpens) {
        noticeOpens = opens
        of(context).edit { putString("notice_opens", opens.key) }
    }

    fun shows(feature: AppFeature): Boolean = feature !in hiddenFeatures

    fun toggleFeatureShown(context: Context, feature: AppFeature) {
        hiddenFeatures = if (feature in hiddenFeatures) hiddenFeatures - feature else hiddenFeatures + feature
        of(context).edit { putStringSet("hidden_features", hiddenFeatures.map { it.key }.toSet()) }
    }

    fun setCompactHeaders(context: Context, on: Boolean) {
        compactHeaders = on
        of(context).edit { putBoolean("compact_headers", on) }
    }

    fun setConfirmClose(context: Context, on: Boolean) {
        confirmClose = on
        of(context).edit { putBoolean("confirm_close", on) }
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

    fun setSpeechRate(context: Context, rate: Float) {
        val normalized = normalizeSpeechRate(rate)
        speechRate = normalized
        of(context).edit { putFloat("speech_rate", normalized) }
    }

    fun alerts(context: Context) = of(context).getBoolean("alerts", true)

    fun setAlerts(context: Context, on: Boolean) {
        alerts = on
        of(context).edit { putBoolean("alerts", on) }
    }

    fun setNotifyBlocked(context: Context, on: Boolean) {
        notifyBlocked = on
        of(context).edit { putBoolean("notify_blocked", on) }
    }

    fun setNotifyProposals(context: Context, on: Boolean) {
        notifyProposals = on
        of(context).edit { putBoolean("notify_proposals", on) }
    }

    fun setNotifyFinished(context: Context, on: Boolean) {
        notifyFinished = on
        of(context).edit { putBoolean("notify_finished", on) }
    }

    fun setNotifyCustom(context: Context, on: Boolean) {
        notifyCustom = on
        of(context).edit { putBoolean("notify_custom", on) }
    }

    fun setNotifyOnlyFavorites(context: Context, on: Boolean) {
        notifyOnlyFavorites = on
        of(context).edit { putBoolean("notify_only_favorites", on) }
    }

    fun setNotifyInForeground(context: Context, on: Boolean) {
        notifyInForeground = on
        of(context).edit { putBoolean("notify_in_foreground", on) }
    }

    fun setNotifyQuickActions(context: Context, on: Boolean) {
        notifyQuickActions = on
        of(context).edit { putBoolean("notify_quick_actions", on) }
    }

    /** Whether the computers are checked with the screen off (alerts and that switch); read from the file, so it holds before [load]. */
    fun screenOffPolls(context: Context): Boolean = alerts(context) && of(context).getBoolean("notify_screen_off", true)

    fun setNotifyScreenOff(context: Context, on: Boolean) {
        notifyScreenOff = on
        of(context).edit { putBoolean("notify_screen_off", on) }
    }

    fun setBackgroundPollSec(context: Context, sec: Int) {
        val normalized = normalizeBackgroundPollSec(sec)
        backgroundPollSec = normalized
        of(context).edit { putInt("background_poll_sec", normalized) }
    }

    /**
     * The mode read from the file, for a caller that may run before [load] (a boot, a sticky
     * restart). Until a mode is saved, only the pairings' names are read: no Keystore work.
     */
    fun runMode(context: Context): RunMode {
        val prefs = of(context)
        val sec = normalizeBackgroundPollSec(prefs.getInt("background_poll_sec", 30))
        return resolveRunMode(prefs.getString("run_mode", null), sec) { Store(context).loadUnopened().isNotEmpty() }
    }

    /**
     * Resolves and saves the mode once, off the main thread (it may read the pairing store), so
     * a [runMode] on the main thread afterwards stops at the saved key. For a start that comes
     * before [load], such as a boot.
     */
    fun ensureRunMode(context: Context) {
        val prefs = of(context)
        if (RunMode.fromKey(prefs.getString("run_mode", null)) != null) return
        prefs.edit { putString("run_mode", runMode(context).key) }
    }

    fun setRunMode(context: Context, mode: RunMode) {
        runMode = mode
        of(context).edit { putString("run_mode", mode.key) }
    }

    fun askedNotify(context: Context) = of(context).getBoolean("asked_notify", false)

    fun markAskedNotify(context: Context) = of(context).edit { putBoolean("asked_notify", true) }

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

    /** Resets tunable preferences to defaults without disabling security lock or floating bubble. */
    fun resetDefaults(context: Context) {
        keepAwake = false
        haptics = true
        enterSends = false
        showHealth = true
        readAloud = false
        voiceLoop = false
        speechRate = 1.0f
        alerts = true
        notifyBlocked = true
        notifyProposals = true
        notifyFinished = true
        notifyCustom = true
        notifyOnlyFavorites = false
        notifyInForeground = true
        notifyQuickActions = true
        notifyScreenOff = true
        quietEnabled = false
        quietStart = 22
        quietEnd = 7
        mutedAgents = emptySet()
        mutedWorkspaces = emptySet()
        backgroundPollSec = 30
        runMode = RunMode.Balanced
        defaultComputerTab = DefaultComputerTab.Overview
        compactHeaders = true
        confirmClose = true
        hiddenTabs = emptySet()
        noticeOpens = NoticeOpens.Chat
        hiddenFeatures = emptySet()
        smartTerminalTabs = false
        terminalKeysDefault = false
        chatShowTools = false
        chatShowNotes = true
        chatAutoScroll = true
        chatSlashSuggestions = true
        chatPollMode = ChatPollMode.Normal
        of(context).edit {
            putBoolean("keep_awake", false)
            putBoolean("haptics", true)
            putBoolean("enter_sends", false)
            putBoolean("show_health", true)
            putBoolean("read_aloud", false)
            putBoolean("voice_loop", false)
            putFloat("speech_rate", 1.0f)
            putBoolean("alerts", true)
            putBoolean("notify_blocked", true)
            putBoolean("notify_proposals", true)
            putBoolean("notify_finished", true)
            putBoolean("notify_custom", true)
            putBoolean("notify_only_favorites", false)
            putBoolean("notify_in_foreground", true)
            putBoolean("notify_quick_actions", true)
            putBoolean("notify_screen_off", true)
            putBoolean("quiet_enabled", false)
            putInt("quiet_start", 22)
            putInt("quiet_end", 7)
            putStringSet("muted_agents", emptySet())
            putStringSet("muted_workspaces", emptySet())
            putInt("background_poll_sec", 30)
            putString("run_mode", RunMode.Balanced.key)
            putString("default_computer_tab", DefaultComputerTab.Overview.key)
            putBoolean("compact_headers", true)
            putBoolean("confirm_close", true)
            putStringSet("hidden_tabs", emptySet())
            putString("notice_opens", NoticeOpens.Chat.key)
            putStringSet("hidden_features", emptySet())
            putBoolean("smart_terminal_tabs", false)
            putBoolean("terminal_keys_default", false)
            putBoolean("chat_show_tools", false)
            putBoolean("chat_show_notes", true)
            putBoolean("chat_auto_scroll", true)
            putBoolean("chat_slash_suggestions", true)
            putString("chat_poll_mode", ChatPollMode.Normal.key)
        }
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
