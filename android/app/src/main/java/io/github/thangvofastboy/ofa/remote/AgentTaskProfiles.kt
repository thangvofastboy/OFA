package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.json.JSONObject

/** The computer's pick of the least used profile the tree allows. */
internal const val AUTO_PROFILE = "auto"

/** What a profile switch answered: the profile the agent now runs under, and whether it resumed Herdr's session id. */
data class ProfileSwitch(val profile: String, val resumed: Boolean)

/** An approve or re-run body: `{}` keeps the profile the task asked for, else `{"profile": name|"auto"}`. */
internal fun profileBody(profile: String?): JSONObject =
    JSONObject().apply { profile?.let { put("profile", it) } }

/** Profiles a picker offers: the enabled ones, in the computer's order. */
internal fun enabledProfiles(profiles: List<TaskProfile>): List<String> =
    profiles.filterNot { it.disabled }.map { it.name }

/** Only a Claude agent on this computer has a profile; elsewhere the computer ignores it. */
internal fun profileApplies(task: AgentTask): Boolean = task.kind.equals("claude", ignoreCase = true) && task.local

/** Approve as and Re-run as are offered with claude-swap present and a Claude task on this computer. */
internal fun canPickProfile(task: AgentTask, profiles: List<TaskProfile>): Boolean =
    profiles.isNotEmpty() && profileApplies(task)

/**
 * Change profile: a running Claude agent on this computer with a pane, as `tasks/switch.rs` requires,
 * and claude-swap present. The computer still answers `no_other_profile` when nothing else is enabled.
 */
internal fun canSwitchProfile(task: AgentTask, profiles: List<TaskProfile>): Boolean =
    task.state == AgentTaskState.RUNNING && task.pane != null && canPickProfile(task, profiles)

/** The profile a task runs under, else the one it asked for; null when it has none. */
internal fun shownProfile(task: AgentTask): String? = task.launchProfile ?: task.profile

/**
 * The chips of an allowed-profile list: [was] first, in its order and with any name claude-swap no
 * longer lists (so an edit sends it back unchanged), then the other enabled profiles.
 */
internal fun allowedProfileChips(was: List<String>, profiles: List<TaskProfile>): List<String> =
    was + enabledProfiles(profiles).filterNot { it in was }

/** [selected] in the chips' order, so an unchanged edit compares equal to `was`. */
internal fun orderedSelection(chips: List<String>, selected: Set<String>): List<String> = chips.filter { it in selected }

/**
 * Whether [new] lets more profiles run than [was]: the computer's `Limits::widens_profiles`. An empty
 * list means any profile, so emptying a non-empty list widens it.
 */
internal fun widensProfiles(was: List<String>, new: List<String>): Boolean =
    was.isNotEmpty() && (new.isEmpty() || new.any { it !in was })

/** The supervisor pick kept inside [allowed]: a name the list leaves out falls back to auto. */
internal fun supervisorPick(pick: String, allowed: List<String>): String =
    if (pick == AUTO_PROFILE || allowed.isEmpty() || pick in allowed) pick else AUTO_PROFILE

/**
 * One row of single-choice profile chips. `keepLabel` adds a first chip that sends no profile
 * (null), for approve and re-run, which then keep the profile the task asked for.
 */
@Composable
internal fun ProfilePickRow(
    label: String,
    names: List<String>,
    picked: String?,
    keepLabel: String?,
    onPick: (String?) -> Unit,
) {
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        keepLabel?.let { GlassChip(label = it, onClick = { onPick(null) }, selected = picked == null) }
        GlassChip(label = stringResource(R.string.agent_tasks_profile_auto), onClick = { onPick(AUTO_PROFILE) }, selected = picked == AUTO_PROFILE)
        names.forEach { name -> GlassChip(label = name, onClick = { onPick(name) }, selected = picked == name) }
    }
}

/** Multi-choice chips of the profiles a tree's sub-agents may use; none picked means any. */
@Composable
internal fun AllowedProfilesRow(chips: List<String>, selected: Set<String>, onToggle: (String) -> Unit) {
    Text(stringResource(R.string.agent_tasks_allowed_profiles), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        chips.forEach { name -> GlassChip(label = name, onClick = { onToggle(name) }, selected = name in selected) }
    }
    if (selected.isEmpty()) {
        Text(stringResource(R.string.agent_tasks_allowed_profiles_any), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
    }
}
