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
