package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.Assignment
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.AssignmentInd
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.ChatBubble
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Cloud
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.Difference
import androidx.compose.material.icons.rounded.DisplaySettings
import androidx.compose.material.icons.rounded.Dns
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Handyman
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Lan
import androidx.compose.material.icons.rounded.Loop
import androidx.compose.material.icons.rounded.ManageAccounts
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.SelfImprovement
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.SwitchAccount
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Work
import androidx.compose.material.icons.rounded.Workspaces
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

/**
 * One feature the side panel opens; each leads to a screen or sheet the app already has. A command
 * entry opens the sheet of `commands`, a plugin group of `GET /api/claude/commands`.
 */
enum class DrawerEntry(val label: Int, val icon: ImageVector, val commands: String? = null) {
    AssignTask(R.string.dispatch_quick_action, Icons.Rounded.AssignmentInd),
    Orchestrator(R.string.orchestrator_title, Icons.Rounded.AccountTree),
    Tasks(R.string.hub_tab_tasks, Icons.AutoMirrored.Rounded.Assignment),
    Workspaces(R.string.drawer_workspaces, Icons.Rounded.Workspaces),
    FleetAgents(R.string.drawer_fleet_agents, Icons.Rounded.SmartToy),
    AgentsGrid(R.string.drawer_agents_grid, Icons.Rounded.GridView),
    Profiles(R.string.profiles, Icons.Rounded.SwitchAccount),
    ProfileCommands(R.string.drawer_claude_profile_commands, Icons.Rounded.Terminal, "profile"),
    ModsCommands(R.string.drawer_claude_mods_commands, Icons.Rounded.Terminal, "mods"),
    TutienCommands(R.string.drawer_claude_tutien_commands, Icons.Rounded.Terminal, "tutien"),
    Browser(R.string.browser, Icons.Rounded.Public),
    Changes(R.string.changes, Icons.Rounded.Difference),
    Services(R.string.services_title, Icons.Rounded.Cloud),
    Cleanup(R.string.cleanup_title, Icons.Rounded.CleaningServices),
    PcControl(R.string.pc_control_title, Icons.Rounded.Computer),
    Devices(R.string.tailnet_devices_title, Icons.Rounded.Devices),
    Reports(R.string.reports_title, Icons.Rounded.BarChart),
    CodeView(R.string.code_view_title, Icons.Rounded.Code),
    DevTools(R.string.dev_tools_title, Icons.Rounded.Build),
    Computers(R.string.servers_title, Icons.Rounded.Hub),
    HostsAndPorts(R.string.devices_hosts_title, Icons.Rounded.Lan),
    Studio(R.string.hub_tab_studio, Icons.Rounded.Tune),
    Theme(R.string.theme, Icons.Rounded.Palette),
    PcSettings(R.string.pc_settings_title, Icons.Rounded.DisplaySettings),
    ChatBubble(R.string.chat_bubble, Icons.Rounded.ChatBubble),
    Settings(R.string.settings, Icons.Rounded.Settings),
}

/** A titled group of the side panel, in the order shown. */
enum class DrawerGroupKind(val title: Int, val icon: ImageVector, val entries: List<DrawerEntry>) {
    Work(R.string.drawer_group_work, Icons.Rounded.Work, listOf(DrawerEntry.AssignTask, DrawerEntry.Orchestrator, DrawerEntry.CodeView, DrawerEntry.Tasks, DrawerEntry.Workspaces, DrawerEntry.AgentsGrid, DrawerEntry.FleetAgents)),
    Claude(R.string.drawer_group_claude, Icons.Rounded.AutoAwesome, listOf(DrawerEntry.Profiles)),
    ClaudeProfile(R.string.drawer_group_claude_profile, Icons.Rounded.ManageAccounts, listOf(DrawerEntry.ProfileCommands)),
    ClaudeMods(R.string.drawer_group_claude_mods, Icons.Rounded.Extension, listOf(DrawerEntry.ModsCommands)),
    ClaudeTutien(R.string.drawer_group_claude_tutien, Icons.Rounded.SelfImprovement, listOf(DrawerEntry.TutienCommands)),
    Tools(R.string.drawer_group_tools, Icons.Rounded.Handyman, listOf(DrawerEntry.Browser, DrawerEntry.Changes, DrawerEntry.Services, DrawerEntry.Cleanup, DrawerEntry.PcControl, DrawerEntry.Devices)),
    DevLoop(R.string.drawer_group_dev, Icons.Rounded.Loop, listOf(DrawerEntry.Reports, DrawerEntry.DevTools)),
    System(R.string.drawer_group_system, Icons.Rounded.Dns, listOf(DrawerEntry.Computers, DrawerEntry.HostsAndPorts, DrawerEntry.Studio)),
    App(R.string.drawer_group_app, Icons.Rounded.Apps, listOf(DrawerEntry.Theme, DrawerEntry.PcSettings, DrawerEntry.ChatBubble, DrawerEntry.Settings)),
}

/** What this phone and computer offer right now; an entry whose feature is missing or hidden is left out. */
data class DrawerAvailability(
    val shown: Set<AppFeature>,
    val profiles: Boolean,
    val chatBubble: Boolean,
    val devices: Boolean,
    /** The all-computers screen can be opened; the chat bubble's window has none. */
    val hub: Boolean,
    /** The Agents tab is in the tab bar, so its grid can be shown. */
    val agentsGrid: Boolean = true,
)

data class DrawerGroup(val kind: DrawerGroupKind, val entries: List<DrawerEntry>)

/** The side panel's groups, without empty ones. */
fun drawerGroups(available: DrawerAvailability): List<DrawerGroup> =
    DrawerGroupKind.entries.mapNotNull { kind ->
        kind.entries.filter { it.offered(available) }.takeIf { it.isNotEmpty() }?.let { DrawerGroup(kind, it) }
    }

private fun DrawerEntry.offered(available: DrawerAvailability): Boolean = when (this) {
    DrawerEntry.Browser -> AppFeature.Browser in available.shown
    DrawerEntry.Changes -> AppFeature.Changes in available.shown
    DrawerEntry.Cleanup -> AppFeature.Cleanup in available.shown
    DrawerEntry.PcControl -> AppFeature.PcControl in available.shown
    DrawerEntry.Reports -> AppFeature.Reports in available.shown
    DrawerEntry.DevTools -> AppFeature.DevTools in available.shown
    DrawerEntry.Profiles -> available.profiles
    DrawerEntry.ChatBubble -> available.chatBubble
    DrawerEntry.Devices -> available.devices
    DrawerEntry.AgentsGrid -> available.agentsGrid
    DrawerEntry.Tasks, DrawerEntry.FleetAgents, DrawerEntry.Studio, DrawerEntry.Computers -> available.hub
    DrawerEntry.AssignTask, DrawerEntry.Orchestrator, DrawerEntry.Services, DrawerEntry.CodeView, DrawerEntry.HostsAndPorts, DrawerEntry.PcSettings, DrawerEntry.Workspaces, DrawerEntry.Theme, DrawerEntry.Settings -> true
    // The computer answers for the pane; the sheet says when nothing can take a command.
    DrawerEntry.ProfileCommands, DrawerEntry.ModsCommands, DrawerEntry.TutienCommands -> true
}

/**
 * Group titles take their tints from one set and entries from another, so the entries alone may use every slot.
 * A command entry wears its own group's tint, so each plugin keeps one colour and the set stays within its slots.
 */
internal val DrawerTitleLabels = DrawerGroupKind.entries.map { it.title }
internal val DrawerEntryLabels = DrawerEntry.entries.filter { it.commands == null }.map { it.label }

/**
 * The hidden side panel: the app's features in groups. "Workspaces & agents"
 * turns it to [workspaces], the computer's sidebar it showed before, and a
 * closed panel opens on the groups again.
 */
@Composable
fun FeatureDrawer(
    open: Boolean,
    groups: List<DrawerGroup>,
    close: () -> Unit,
    pick: (DrawerEntry) -> Unit,
    workspaces: @Composable () -> Unit,
) {
    var onWorkspaces by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(open) { if (!open) onWorkspaces = false }
    BackHandler(onWorkspaces) { onWorkspaces = false }
    if (onWorkspaces) {
        // The padding here consumes the status bar inset, so the sidebar's own padding adds no second gap.
        Column(Modifier.statusBarsPadding()) {
            DrawerRow(stringResource(R.string.drawer_back), Modifier.padding(start = 12.dp, end = 12.dp, top = 12.dp), onClick = { onWorkspaces = false }) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, null, Modifier.size(26.dp), tint = Palette.muted)
            }
            workspaces()
        }
        return
    }
    val titleTints = rememberTints(DrawerTitleLabels)
    val tints = rememberTints(DrawerEntryLabels)
    LazyColumn(
        Modifier.statusBarsPadding().navigationBarsPadding(),
        contentPadding = PaddingValues(12.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        items(groups, key = { it.kind.name }) { group ->
            Column(Modifier.padding(top = 10.dp)) {
                Row(Modifier.padding(start = 6.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    TintIcon(group.kind.icon, titleTints.getValue(group.kind.title), size = 20.dp)
                    Spacer(Modifier.size(8.dp))
                    Text(
                        stringResource(group.kind.title).uppercase(),
                        style = MaterialTheme.typography.labelMedium,
                        color = Palette.muted,
                    )
                }
                group.entries.forEach { entry ->
                    DrawerRow(stringResource(entry.label), onClick = {
                        if (entry == DrawerEntry.Workspaces) {
                            onWorkspaces = true
                        } else {
                            close()
                            pick(entry)
                        }
                    }, trailing = entry == DrawerEntry.Workspaces) {
                        TintIcon(entry.icon, tints[entry.label] ?: titleTints.getValue(group.kind.title))
                    }
                }
            }
        }
    }
}

@Composable
private fun DrawerRow(
    label: String,
    modifier: Modifier = Modifier,
    trailing: Boolean = false,
    onClick: () -> Unit = {},
    icon: @Composable () -> Unit,
) {
    Row(
        modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).clickable(onClick = onClick).padding(horizontal = 10.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon()
        Spacer(Modifier.size(12.dp))
        Text(label, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
        if (trailing) Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = Palette.muted)
    }
}

/** claude-swap's profiles in a sheet, as the Overview card shows them. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ProfilesSheet(profiles: Profiles, switch: (String) -> Unit, dismiss: () -> Unit) {
    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 24.dp)) {
            ProfilesCard(profiles) { dismiss(); switch(it) }
        }
    }
}
