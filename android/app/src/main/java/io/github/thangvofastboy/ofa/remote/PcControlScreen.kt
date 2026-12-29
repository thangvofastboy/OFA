package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.HorizontalSplit
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material.icons.rounded.VerticalSplit
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject
import kotlin.math.roundToInt

/** Live layout and appearance snapshot of the desktop OFA window. */
data class PcAppState(
    val sidebarVisible: Boolean = true,
    val statusBarVisible: Boolean = true,
    val zenMode: Boolean = false,
    val ideMode: Boolean = false,
    val explorerVisible: Boolean = false,
    val fullscreen: Boolean = false,
    val interfaceMode: String = "terminal",
    val fontSize: Float = 14f,
    val theme: String = "Default",
    val themes: List<String> = emptyList(),
    val caffeine: CaffeineMode = CaffeineMode.Off,
    val focusedHost: String? = null,
)

internal fun JSONObject.toPcAppState(): PcAppState {
    val arr = optJSONArray("themes")
    val themes = if (arr == null) {
        emptyList()
    } else {
        (0 until arr.length())
            .map { arr.optString(it).trim() }
            .filter { it.isNotEmpty() }
            .distinct()
    }
    val caf = when (text("caffeine")) {
        "indefinite" -> CaffeineMode.Indefinite
        "until_agents_finish" -> CaffeineMode.UntilAgentsFinish
        else -> CaffeineMode.Off
    }
    val parsedFont = optDouble("font_size", 14.0).let { if (it.isNaN() || it <= 0.0) 14f else it.toFloat() }
    return PcAppState(
        sidebarVisible = optBoolean("sidebar_visible", true),
        statusBarVisible = optBoolean("status_bar_visible", true),
        zenMode = optBoolean("zen_mode", false),
        ideMode = optBoolean("ide_mode", false),
        explorerVisible = optBoolean("explorer_visible", false),
        fullscreen = optBoolean("fullscreen", false),
        interfaceMode = text("interface") ?: "terminal",
        fontSize = parsedFont,
        theme = text("theme") ?: "Default",
        themes = themes,
        caffeine = caf,
        focusedHost = text("focused_host"),
    )
}

private enum class PadArrange { None, Swap, Resize }

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PcControlScreen(
    api: Api,
    secret: String?,
    hostName: String,
    say: (String?) -> Unit,
    onPullClipboard: (() -> Unit)? = null,
    onPushClipboard: (() -> Unit)? = null,
    close: () -> Unit,
) {
    val messages = Messages.current()
    val scope = rememberCoroutineScope()
    var state by remember { mutableStateOf<PcAppState?>(null) }
    var loading by remember { mutableStateOf(true) }
    var reloads by remember { mutableIntStateOf(0) }
    var padArrange by remember { mutableStateOf(PadArrange.None) }
    var themeQuery by remember { mutableStateOf("") }
    var browserUrl by remember { mutableStateOf("") }
    var stateUnsupported by remember { mutableStateOf(false) }

    val bellSentText = stringResource(R.string.pc_bell_sent)
    val themeAppliedText = stringResource(R.string.pc_theme_applied)
    val browserOpenedTabText = stringResource(R.string.pc_browser_opened_tab)
    val browserOpenedSystemText = stringResource(R.string.pc_browser_opened_system)
    val windowFocusedText = stringResource(R.string.pc_window_focused)

    LaunchedEffect(api, reloads) {
        loading = true
        try {
            state = api.pcAppState()
            stateUnsupported = false
        } catch (c: CancellationException) {
            throw c
        } catch (e: ApiError) {
            if (e.status == 404) {
                stateUnsupported = true
            } else {
                say(messages.describe(e))
            }
        } catch (e: Exception) {
            say(messages.describe(e))
        } finally {
            loading = false
        }
    }

    fun runDesk(command: Desk, feedback: String? = null) {
        scope.launch {
            try {
                api.command(command, secret)
                feedback?.let(say)
                if (!stateUnsupported) {
                    delay(120)
                    reloads += 1
                }
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                say(messages.describe(e))
            }
        }
    }

    fun runWork(block: suspend () -> Unit) {
        scope.launch {
            try {
                block()
                if (!stateUnsupported) reloads += 1
            } catch (c: CancellationException) {
                throw c
            } catch (e: Exception) {
                say(messages.describe(e))
            }
        }
    }

    fun submitBrowserUrl() {
        val normalized = normalizePcBrowserUrl(browserUrl) ?: return
        runWork {
            val embedded = api.openPcBrowserTab(normalized, secret)
            say(if (embedded) browserOpenedTabText else browserOpenedSystemText)
        }
    }

    BackHandler(onBack = close)
    Column(Modifier.fillMaxSize()) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp + LocalReadableGutter.current, vertical = 10.dp),
        ) {
            FeatureIcon(Icons.Rounded.Computer, FeatureHue.PcControl, null, size = 30.dp)
            Spacer(Modifier.width(8.dp))
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.pc_control_title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                val targetHost = state?.focusedHost ?: hostName
                Text(targetHost, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            GlassIconButton(Icons.Rounded.Refresh, stringResource(R.string.refresh), { reloads += 1 }, size = 36.dp)
            Spacer(Modifier.width(8.dp))
            GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
        }
        if (loading) LinearProgressIndicator(Modifier.fillMaxWidth())

        LazyColumn(
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = readablePadding(horizontal = 12.dp, top = 8.dp, bottom = 16.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (stateUnsupported) {
                item(key = "legacy_hint") {
                    HudCard {
                        Text(stringResource(R.string.pc_control_older_host), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                }
            }

            item(key = "layout_toggles") {
                val cur = state
                HudCard(accentEdge = FeatureHue.PcControl.color) {
                    Text(stringResource(R.string.pc_section_layout), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(8.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        PcToggleChip(stringResource(R.string.pc_toggle_sidebar), cur?.sidebarVisible == true) { runDesk(Desk.ToggleSidebar) }
                        PcToggleChip(stringResource(R.string.pc_toggle_status_bar), cur?.statusBarVisible == true) { runDesk(Desk.ToggleStatusBar) }
                        PcToggleChip(stringResource(R.string.pc_toggle_zen), cur?.zenMode == true) { runDesk(Desk.ToggleZenMode) }
                        PcToggleChip(stringResource(R.string.pc_toggle_ide), cur?.ideMode == true) { runDesk(Desk.ToggleIdeMode) }
                        PcToggleChip(stringResource(R.string.pc_toggle_explorer), cur?.explorerVisible == true) { runDesk(Desk.ToggleExplorer) }
                        PcToggleChip(stringResource(R.string.pc_toggle_fullscreen), cur?.fullscreen == true) { runDesk(Desk.ToggleFullScreen) }
                    }
                    Spacer(Modifier.height(10.dp))
                    val modeLabel = when (cur?.interfaceMode) {
                        "app" -> stringResource(R.string.pc_interface_chat)
                        "ide" -> stringResource(R.string.pc_interface_ide)
                        else -> stringResource(R.string.pc_interface_terminal)
                    }
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(Palette.surfaceContainerHigh)
                            .border(Hairline, RoundedCornerShape(12.dp))
                            .clickable(role = Role.Button) { runDesk(Desk.ToggleInterface) }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Rounded.SwapHoriz, null, Modifier.size(18.dp), tint = FeatureHue.PcControl.color)
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.pc_toggle_interface), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                        StatusPill(modeLabel.uppercase(), Palette.accent)
                    }
                }
            }

            item(key = "font_awake") {
                val cur = state
                HudCard {
                    Text(stringResource(R.string.pc_section_display), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(8.dp))
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(stringResource(R.string.pc_font_size), style = MaterialTheme.typography.bodySmall, color = Palette.muted, modifier = Modifier.weight(1f))
                        GlassChip("A−", { runDesk(Desk.DecreaseFontSize) }, monospace = true)
                        GlassChip("${(cur?.fontSize ?: 14f).roundToInt()}pt · ${stringResource(R.string.linear_filter_reset)}", { runDesk(Desk.ResetFontSize) }, monospace = true)
                        GlassChip("A+", { runDesk(Desk.IncreaseFontSize) }, monospace = true)
                    }
                    Spacer(Modifier.height(10.dp))
                    HorizontalDivider(color = Palette.outlineVariant.copy(alpha = 0.5f))
                    Spacer(Modifier.height(10.dp))
                    Text(stringResource(R.string.dev_caffeine), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    Spacer(Modifier.height(6.dp))
                    val mode = cur?.caffeine ?: CaffeineMode.Off
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        GlassChip(stringResource(R.string.dev_caffeine_chip_off), { runWork { api.setCaffeine(CaffeineMode.Off, secret) } }, selected = mode == CaffeineMode.Off)
                        GlassChip(stringResource(R.string.dev_caffeine_chip_agents), { runWork { api.setCaffeine(CaffeineMode.UntilAgentsFinish, secret) } }, selected = mode == CaffeineMode.UntilAgentsFinish)
                        GlassChip(stringResource(R.string.dev_caffeine_chip_on), { runWork { api.setCaffeine(CaffeineMode.Indefinite, secret) } }, selected = mode == CaffeineMode.Indefinite)
                    }
                }
            }

            item(key = "pane_nav") {
                HudCard {
                    Text(stringResource(R.string.pc_section_panes), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(8.dp))
                    // Below the title, not beside it: three Vietnamese chips leave the title no width on a phone.
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        GlassChip(
                            stringResource(R.string.pc_pad_focus),
                            { padArrange = PadArrange.None },
                            selected = padArrange == PadArrange.None,
                        )
                        GlassChip(
                            stringResource(R.string.pc_pad_swap),
                            { padArrange = PadArrange.Swap },
                            selected = padArrange == PadArrange.Swap,
                        )
                        GlassChip(
                            stringResource(R.string.pc_pad_resize),
                            { padArrange = PadArrange.Resize },
                            selected = padArrange == PadArrange.Resize,
                        )
                    }
                    Spacer(Modifier.height(10.dp))
                    val upCmd = when (padArrange) {
                        PadArrange.None -> Desk.FocusUp
                        PadArrange.Swap -> Desk.SwapUp
                        PadArrange.Resize -> Desk.ResizeUp
                    }
                    val leftCmd = when (padArrange) {
                        PadArrange.None -> Desk.FocusLeft
                        PadArrange.Swap -> Desk.SwapLeft
                        PadArrange.Resize -> Desk.ResizeLeft
                    }
                    val rightCmd = when (padArrange) {
                        PadArrange.None -> Desk.FocusRight
                        PadArrange.Swap -> Desk.SwapRight
                        PadArrange.Resize -> Desk.ResizeRight
                    }
                    val downCmd = when (padArrange) {
                        PadArrange.None -> Desk.FocusDown
                        PadArrange.Swap -> Desk.SwapDown
                        PadArrange.Resize -> Desk.ResizeDown
                    }
                    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        SpecialKeyCap("↑", { runDesk(upCmd) }, emphasized = true)
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            SpecialKeyCap("←", { runDesk(leftCmd) }, emphasized = true)
                            SpecialKeyCap(stringResource(R.string.pc_zoom_pane), { runDesk(Desk.Zoom) })
                            SpecialKeyCap("→", { runDesk(rightCmd) }, emphasized = true)
                        }
                        SpecialKeyCap("↓", { runDesk(downCmd) }, emphasized = true)
                    }
                    Spacer(Modifier.height(12.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        GlassChip(stringResource(R.string.pc_split_right), { runDesk(Desk.SplitRight) }, hue = FeatureHue.Terminal, leading = { Icon(Icons.Rounded.VerticalSplit, null, Modifier.size(16.dp), tint = FeatureHue.Terminal.color) })
                        GlassChip(stringResource(R.string.pc_split_down), { runDesk(Desk.SplitDown) }, hue = FeatureHue.Terminal, leading = { Icon(Icons.Rounded.HorizontalSplit, null, Modifier.size(16.dp), tint = FeatureHue.Terminal.color) })
                        GlassChip(stringResource(R.string.new_tab_action), { runDesk(Desk.Tab) }, hue = FeatureHue.Terminal, leading = { Icon(Icons.Rounded.Tab, null, Modifier.size(16.dp), tint = FeatureHue.Terminal.color) })
                        GlassChip(stringResource(R.string.pc_prev_tab), { runDesk(Desk.PreviousTab) })
                        GlassChip(stringResource(R.string.pc_next_tab), { runDesk(Desk.NextTab) })
                        GlassChip(stringResource(R.string.pc_move_tab_prev), { runDesk(Desk.MoveTabPrevious) })
                        GlassChip(stringResource(R.string.pc_move_tab_next), { runDesk(Desk.MoveTabNext) })
                        GlassChip(stringResource(R.string.pc_reopen_tab), { runDesk(Desk.ReopenClosedTab) })
                        GlassChip(stringResource(R.string.pc_prev_pane), { runDesk(Desk.PreviousPane) })
                        GlassChip(stringResource(R.string.pc_next_pane), { runDesk(Desk.NextPane) })
                        GlassChip(stringResource(R.string.pc_last_pane), { runDesk(Desk.LastPane) })
                        GlassChip(stringResource(R.string.pc_clear_pane), { runDesk(Desk.ClearPane) })
                        GlassChip(stringResource(R.string.pc_prev_workspace), { runDesk(Desk.PreviousWorkspace) })
                        GlassChip(stringResource(R.string.pc_next_workspace), { runDesk(Desk.NextWorkspace) })
                        GlassChip(stringResource(R.string.pc_prev_agent), { runDesk(Desk.PreviousAgent) })
                        GlassChip(stringResource(R.string.pc_next_agent), { runDesk(Desk.NextAgent) })
                        GlassChip(stringResource(R.string.pc_nav_back), { runDesk(Desk.Back) }, leading = { Icon(Icons.AutoMirrored.Rounded.ArrowBack, null, Modifier.size(15.dp), tint = Palette.muted) })
                        GlassChip(stringResource(R.string.pc_nav_forward), { runDesk(Desk.Forward) }, leading = { Icon(Icons.AutoMirrored.Rounded.ArrowForward, null, Modifier.size(15.dp), tint = Palette.muted) })
                    }
                }
            }

            item(key = "pc_browser") {
                HudCard(accentEdge = AppFeature.Browser.hue.color) {
                    Text(stringResource(R.string.pc_section_browser), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(8.dp))
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = browserUrl,
                            onValueChange = { browserUrl = it.take(300) },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            placeholder = { Text(stringResource(R.string.pc_browser_url_hint)) },
                            leadingIcon = { Icon(Icons.Rounded.Public, null, tint = Palette.muted) },
                            trailingIcon = if (browserUrl.isNotEmpty()) {
                                {
                                    IconButton(onClick = { browserUrl = "" }) {
                                        Icon(Icons.Rounded.Close, stringResource(R.string.close), tint = Palette.muted)
                                    }
                                }
                            } else null,
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                            keyboardActions = KeyboardActions(onGo = { submitBrowserUrl() }),
                        )
                        GlassIconButton(
                            Icons.Rounded.Public,
                            stringResource(R.string.pc_open_url),
                            ::submitBrowserUrl,
                            size = 42.dp,
                            accent = normalizePcBrowserUrl(browserUrl) != null,
                        )
                    }
                    Spacer(Modifier.height(8.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        GlassChip(stringResource(R.string.pc_new_browser_tab), {
                            runWork {
                                val embedded = api.openPcBrowserTab(null, secret)
                                say(if (embedded) browserOpenedTabText else browserOpenedSystemText)
                            }
                        })
                        GlassChip("localhost:3000", {
                            runWork {
                                val embedded = api.openPcBrowserTab("http://localhost:3000", secret)
                                say(if (embedded) browserOpenedTabText else browserOpenedSystemText)
                            }
                        }, monospace = true)
                        GlassChip(
                            stringResource(R.string.pc_focus_window),
                            { runWork { api.focusPcWindow(secret); say(windowFocusedText) } },
                            hue = FeatureHue.PcControl,
                            leading = { Icon(Icons.Rounded.Computer, null, Modifier.size(15.dp), tint = FeatureHue.PcControl.color) },
                        )
                        if (onPullClipboard != null) {
                            GlassChip(
                                stringResource(R.string.clipboard_pull),
                                onPullClipboard,
                                leading = { Icon(Icons.Rounded.ContentPaste, null, Modifier.size(15.dp), tint = tintFor(R.string.clipboard_pull).on(Palette.theme)) },
                            )
                        }
                        if (onPushClipboard != null) {
                            GlassChip(
                                stringResource(R.string.clipboard_push),
                                onPushClipboard,
                                leading = { Icon(Icons.Rounded.ContentCopy, null, Modifier.size(15.dp), tint = tintFor(R.string.clipboard_push).on(Palette.theme)) },
                            )
                        }
                    }
                }
            }

            item(key = "pc_ide_worktrees") {
                HudCard {
                    Text(stringResource(R.string.pc_section_ide_worktrees), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(8.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        GlassChip(stringResource(R.string.pc_go_to_file), { runDesk(Desk.GoToFile) })
                        GlassChip(stringResource(R.string.pc_go_to_symbol), { runDesk(Desk.GoToSymbol) })
                        GlassChip(stringResource(R.string.pc_find_in_files), { runDesk(Desk.FindInFiles) })
                        GlassChip(stringResource(R.string.pc_split_editor), { runDesk(Desk.SplitEditor) })
                        GlassChip(stringResource(R.string.pc_resume_palette), { runDesk(Desk.ResumePalette) })
                        GlassChip(stringResource(R.string.pc_workspace_picker), { runDesk(Desk.WorkspacePicker) })
                        GlassChip(stringResource(R.string.pc_new_worktree), { runDesk(Desk.NewWorktree) })
                        GlassChip(stringResource(R.string.pc_open_worktree), { runDesk(Desk.OpenWorktree) })
                        GlassChip(stringResource(R.string.pc_new_window), { runDesk(Desk.NewWindow) })
                        GlassChip(stringResource(R.string.pc_cycle_windows), { runDesk(Desk.CycleWindows) })
                        GlassChip(stringResource(R.string.pc_keybindings), { runDesk(Desk.Keybinds) })
                    }
                }
            }

            item(key = "pc_panels") {
                HudCard {
                    Text(stringResource(R.string.pc_section_panels), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(8.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        GlassChip(stringResource(R.string.pc_open_palette), { runDesk(Desk.Palette) }, hue = FeatureHue.PcControl, leading = { Icon(Icons.Rounded.Search, null, Modifier.size(16.dp), tint = FeatureHue.PcControl.color) })
                        GlassChip(stringResource(R.string.pc_open_orchestrator), { runDesk(Desk.OpenOrchestrator) })
                        GlassChip(stringResource(R.string.pc_new_browser_tab), { runDesk(Desk.NewBrowserTab) })
                        GlassChip(stringResource(R.string.pc_find_in_pc), { runDesk(Desk.Find) })
                        GlassChip(stringResource(R.string.pc_open_devices), { runDesk(Desk.DevicesOverview) })
                        GlassChip(stringResource(R.string.pc_open_processes), { runDesk(Desk.AppProcesses) })
                        GlassChip(stringResource(R.string.pc_open_logs), { runDesk(Desk.Logs) })
                        GlassChip(stringResource(R.string.pc_open_sessions), { runDesk(Desk.Sessions) })
                        GlassChip(stringResource(R.string.pc_worktree_notes), { runDesk(Desk.WorktreeNotes) })
                        GlassChip(stringResource(R.string.settings), { runDesk(Desk.Settings) }, leading = { Icon(Icons.Rounded.Settings, null, Modifier.size(16.dp), tint = Palette.muted) })
                        GlassChip(stringResource(R.string.theme), { runDesk(Desk.Themes) }, leading = { Icon(Icons.Rounded.Palette, null, Modifier.size(16.dp), tint = Palette.muted) })
                        GlassChip(stringResource(R.string.pc_reload_config), { runDesk(Desk.ReloadConfig) })
                        GlassChip(stringResource(R.string.pc_reconnect_daemon), { runDesk(Desk.Reconnect) })
                        GlassChip(
                            stringResource(R.string.pc_ring_bell),
                            { runWork { api.ringPcBell(secret); say(bellSentText) } },
                            leading = { Icon(Icons.Rounded.NotificationsActive, null, Modifier.size(16.dp), tint = FeatureHue.General.color) },
                        )
                    }
                }
            }

            val themes = state?.themes.orEmpty()
            if (themes.isNotEmpty()) {
                item(key = "pc_themes") {
                    val activeTheme = state?.theme
                    val filteredThemes = remember(themes, themeQuery) {
                        val needle = themeQuery.trim().lowercase()
                        if (needle.isEmpty()) themes else themes.filter { it.lowercase().contains(needle) }
                    }
                    HudCard {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(stringResource(R.string.pc_section_themes), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                            activeTheme?.let {
                                Text(it, fontSize = 12.sp, fontFamily = FontFamily.Monospace, color = Palette.accent, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                            }
                        }
                        if (themes.size > 8) {
                            Spacer(Modifier.height(8.dp))
                            OutlinedTextField(
                                value = themeQuery,
                                onValueChange = { themeQuery = it.take(80) },
                                modifier = Modifier.fillMaxWidth(),
                                singleLine = true,
                                placeholder = { Text(stringResource(R.string.pc_theme_search_hint)) },
                                leadingIcon = { Icon(Icons.Rounded.Search, null, tint = Palette.muted) },
                            )
                        }
                        Spacer(Modifier.height(10.dp))
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            filteredThemes.forEach { name ->
                                GlassChip(
                                    label = name,
                                    onClick = {
                                        runWork {
                                            api.setPcTheme(name, secret)
                                            say(themeAppliedText.format(name))
                                        }
                                    },
                                    selected = name == activeTheme,
                                )
                            }
                        }
                    }
                }
            }
            item(key = "sessions_and_windows") {
                PcSessionsSection(api, secret, say)
            }
            item(key = "command_runner") {
                PcCommandRunnerSection(api, secret, say)
            }
            item(key = "updates_and_logs") {
                PcUpdatesAndLogsSection(api, secret, say)
            }
        }
    }
}

@Composable
private fun PcToggleChip(label: String, active: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(12.dp)
    val bg = if (active) Palette.accentSoft else Palette.surfaceContainerHigh
    val border = if (active) Palette.accent.copy(alpha = 0.65f) else Palette.outlineVariant
    Row(
        modifier = Modifier
            .defaultMinSize(minHeight = 44.dp)
            .clip(shape)
            .background(bg)
            .border(1.dp, border, shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Dot(if (active) Palette.good else Palette.muted)
        Text(
            label,
            fontSize = 14.sp,
            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
            color = if (active) Palette.accent else Palette.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
