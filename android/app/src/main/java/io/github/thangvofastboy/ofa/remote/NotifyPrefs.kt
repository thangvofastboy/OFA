package io.github.thangvofastboy.ofa.remote

import java.util.Calendar

/**
 * Pure notification-filtering helpers for Quiet Hours and per-workspace / per-agent mutes.
 * Kept free of Android framework dependencies so every rule runs on the JVM test suite.
 */
internal fun isQuietHour(hourOfDay: Int, startHour: Int, endHour: Int): Boolean {
    val h = ((hourOfDay % 24) + 24) % 24
    val s = ((startHour % 24) + 24) % 24
    val e = ((endHour % 24) + 24) % 24
    return when {
        s == e -> false
        s < e -> h in s until e
        else -> h >= s || h < e
    }
}

internal fun currentHourOfDay(): Int = Calendar.getInstance().get(Calendar.HOUR_OF_DAY)

internal fun isAgentMuted(
    agent: Agent,
    mutedWorkspaces: Set<String>,
    mutedAgents: Set<String>,
): Boolean = agent.paneId in mutedAgents || (agent.workspaceId.isNotEmpty() && agent.workspaceId in mutedWorkspaces)

internal fun formatHourLabel(hour: Int): String = "%02d:00".format(((hour % 24) + 24) % 24)

/** User-selectable filter for which notification kinds and actions the phone should post. */
data class NotifyFilter(
    val blocked: Boolean = true,
    val proposals: Boolean = true,
    val finished: Boolean = true,
    val custom: Boolean = true,
    val onlyFavorites: Boolean = false,
    val quickActions: Boolean = true,
) {
    fun allowsBlocked(agent: Agent): Boolean = blocked && (!onlyFavorites || agent.favorite)

    fun allowsEventKind(kind: String): Boolean = when (kind) {
        "needs_attention" -> blocked
        "finished" -> finished
        // An agent task asking for approval is a proposal; a root task that ended, a finish.
        "task_approval" -> proposals
        "task_ended" -> finished
        else -> custom
    }

    fun allowsEvent(item: RemoteNotice, favoritePanes: Set<String>): Boolean =
        allowsEventKind(item.kind) && (!onlyFavorites || item.paneId.isNullOrEmpty() || item.paneId in favoritePanes)
}

enum class ChatPollMode(val key: String, val activeMs: Long, val idleMs: Long, val unavailableMs: Long) {
    Fast("fast", 1_000L, 2_500L, 5_000L),
    Normal("normal", 1_500L, 4_000L, 6_000L),
    Battery("battery", 3_000L, 8_000L, 10_000L),
    ;

    companion object {
        fun fromKey(raw: String?): ChatPollMode = entries.firstOrNull { it.key == raw } ?: Normal
    }
}

enum class DefaultComputerTab(val key: String, val tabIndex: Int) {
    Overview("overview", 0),
    Agents("agents", AGENTS_TAB),
    Terminal("terminal", TERMINAL_TAB),
    Chat("chat", CHAT_TAB),
    ;

    companion object {
        fun fromKey(raw: String?): DefaultComputerTab = entries.firstOrNull { it.key == raw } ?: Overview
    }
}

internal val BACKGROUND_POLL_OPTIONS = listOf(15, 30, 60, 120)
internal val SPEECH_RATE_OPTIONS = listOf(0.85f, 1.0f, 1.25f, 1.5f)

internal fun normalizeBackgroundPollSec(sec: Int): Int = sec.coerceIn(15, 300)

internal fun normalizeSpeechRate(rate: Float): Float = rate.coerceIn(0.5f, 2.0f)
