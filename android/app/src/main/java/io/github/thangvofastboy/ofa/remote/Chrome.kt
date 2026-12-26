package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.unit.Dp
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.blur.HazeBlurStyle
import dev.chrisbanes.haze.blur.HazeColorEffect
import dev.chrisbanes.haze.blur.hazeBlur
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowDropDown
import androidx.compose.material.icons.rounded.Menu
import androidx.compose.foundation.clickable
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Below this width the header drops its usage pill. */
private const val WIDE_HEADER_DP = 400

/** A narrow phone's terminal and chat headers leave Exit to the ⋮ menu, so the title keeps some room. */
fun exitInHeader(widthDp: Int, termOrChat: Boolean) = widthDp >= WIDE_HEADER_DP || !termOrChat

/** One computer in the header's switcher list. */
data class ComputerRow(val server: Server, val label: String, val origin: String, val current: Boolean)

/** The rows, in `computers` order; the current one (by origin) shows `currentTitle`, which is what the header shows. */
fun computerRows(computers: List<Server>, currentOrigin: String, currentTitle: String): List<ComputerRow> =
    computers.map {
        val current = it.origin == currentOrigin
        ComputerRow(it, if (current) currentTitle else it.label, it.origin, current)
    }

/** The header's computer switcher: `pick` gets a computer other than the current one, `all` opens the computers list. */
class ComputerMenu(val rows: List<ComputerRow>, val pick: (Server) -> Unit, val all: () -> Unit)

/**
 * A one-line header, 52 dp following Material 3 Expressive guidelines:
 * clear typography, distinct status pill, flat usage meters that open a quick
 * profile switcher, and screen actions.
 */
@Composable
fun CompactHeader(
    title: String,
    subtitle: String,
    online: Boolean,
    meters: HeaderMeters?,
    menu: () -> Unit,
    computers: ComputerMenu? = null,
    compact: Boolean = false,
    /** Show the meters on a narrow phone too: the terminal and chat tabs, where usage matters most. */
    metersWhenNarrow: Boolean = false,
    /** claude-swap's profiles; with any, a tap on the meters lists them for [switchProfile]. */
    profiles: Profiles? = null,
    switchProfile: (String) -> Unit = {},
    actions: @Composable RowScope.() -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(Palette.canvas)
            .windowInsetsPadding(WindowInsets.statusBars)
            .height(if (compact) 40.dp else 52.dp)
            .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = menu, modifier = Modifier.size(if (compact) 36.dp else 44.dp)) {
            Icon(Icons.Rounded.Menu, stringResource(R.string.sidebar), Modifier.size(if (compact) 20.dp else 24.dp), tint = Palette.text)
        }
        val switchable = computers != null && computers.rows.size > 1
        // Keyed on switchable, so the menu starts closed whenever the switcher appears or goes.
        var switching by remember(switchable) { mutableStateOf(false) }
        val expandedText = stringResource(R.string.pr_expanded)
        val collapsedText = stringResource(R.string.pr_collapsed)
        val statusText = stringResource(if (online) R.string.computer_online else R.string.computer_offline)
        val switchLabel = stringResource(R.string.switch_computer)
        Box(Modifier.weight(1f).padding(start = 2.dp)) {
            if (compact) {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .then(
                            if (switchable) Modifier
                                .heightIn(min = 36.dp)
                                .clickable(role = Role.Button, onClickLabel = switchLabel) { switching = true }
                                .semantics {
                                    stateDescription = if (switching) expandedText else collapsedText
                                }
                            else Modifier
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        Modifier
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(if (online) Palette.good else Palette.bad)
                            .semantics { contentDescription = statusText }
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        title,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = Palette.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (switchable) Icon(Icons.Rounded.ArrowDropDown, null, Modifier.size(18.dp), tint = Palette.muted)
                }
            } else {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .then(
                            if (switchable) Modifier
                                .heightIn(min = 48.dp)
                                .clickable(role = Role.Button, onClickLabel = switchLabel) { switching = true }
                                .semantics {
                                    stateDescription = if (switching) expandedText else collapsedText
                                }
                            else Modifier
                        ),
                    verticalArrangement = Arrangement.Center,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            title,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = Palette.text,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        if (switchable) Icon(Icons.Rounded.ArrowDropDown, null, Modifier.size(20.dp), tint = Palette.muted)
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            Modifier
                                .size(7.dp)
                                .clip(CircleShape)
                                .background(if (online) Palette.good else Palette.bad)
                                .semantics { contentDescription = statusText }
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            subtitle,
                            style = MaterialTheme.typography.bodySmall,
                            fontSize = 11.sp,
                            color = Palette.muted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            if (switchable) SaasMenu(expanded = switching, onDismissRequest = { switching = false }) {
                computers.rows.forEach { row ->
                    DropdownMenuItem(
                        modifier = Modifier.semantics { selected = row.current },
                        text = {
                            Column {
                                Text(
                                    row.label,
                                    color = if (row.current) Palette.accent else Palette.text,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    row.origin,
                                    fontSize = 11.sp,
                                    color = Palette.muted,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        },
                        trailingIcon = if (row.current) {
                            { Icon(Icons.Filled.Check, stringResource(R.string.current), Modifier.size(18.dp), tint = Palette.accent) }
                        } else null,
                        onClick = {
                            switching = false
                            if (!row.current) computers.pick(row.server)
                        },
                    )
                }
                HorizontalDivider(color = Palette.outlineVariant)
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.all_computers), color = Palette.text) },
                    onClick = { switching = false; computers.all() },
                )
            }
        }
        // A narrow phone shows the meters only on the terminal and chat tabs, and
        // without the profile name, which keeps room for the title and the actions.
        val width = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
        val wide = width >= WIDE_HEADER_DP.dp
        meters?.takeIf { wide || metersWhenNarrow }?.let { meters ->
            val picks = profilePicks(profiles)
            var picking by remember { mutableStateOf(false) }
            Box {
                Row(
                    Modifier
                        .padding(horizontal = 4.dp)
                        // Flat on the header, and as tall as it so the tap lands; the clip only shapes the ripple.
                        .fillMaxHeight()
                        .clip(RoundedCornerShape(50))
                        .then(
                            if (picks.isEmpty()) Modifier
                            else Modifier.clickable(onClickLabel = stringResource(R.string.switch_profile), role = Role.Button) { picking = true },
                        )
                        .padding(horizontal = if (compact) 6.dp else 10.dp, vertical = if (compact) 2.dp else 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(if (compact) 4.dp else 6.dp),
                ) {
                    meters.name?.takeIf { wide }?.let {
                        Text(it, fontSize = 11.sp, fontWeight = FontWeight.Medium, color = Palette.accent, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 64.dp))
                    }
                    meters.bars.forEach { (tag, percent) ->
                        val spoken = stringResource(
                            R.string.meter_used,
                            meterLabel(tag)?.let { stringResource(it) } ?: tag,
                            percent.toInt(),
                        )
                        Column(
                            Modifier.semantics { contentDescription = spoken },
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            // The number, not only the bar: a 22 dp bar cannot tell 60 % from 70 %.
                            Text("$tag ${percent.toInt()}%", fontSize = 9.sp, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Meter(percent, Modifier.width(if (compact) 26.dp else 30.dp), thickness = 4)
                        }
                    }
                }
                SaasMenu(expanded = picking && picks.isNotEmpty(), onDismissRequest = { picking = false }) {
                    picks.forEach { pick ->
                        val p = pick.profile
                        DropdownMenuItem(
                            modifier = Modifier.semantics { selected = pick.current },
                            enabled = pick.pickable || pick.current,
                            text = {
                                Column {
                                    Text(
                                        p.name,
                                        color = if (pick.current) Palette.accent else Palette.text,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    val quota = if (p.disabled) stringResource(R.string.profile_disabled)
                                    else listOfNotNull(p.fiveHour?.let { "5h ${it.toInt()}%" }, p.sevenDay?.let { "7d ${it.toInt()}%" }).joinToString(" · ")
                                    if (quota.isNotEmpty()) Text(quota, fontSize = 11.sp, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                            },
                            trailingIcon = if (pick.current) {
                                { Icon(Icons.Filled.Check, stringResource(R.string.current), Modifier.size(18.dp), tint = Palette.accent) }
                            } else null,
                            onClick = {
                                picking = false
                                if (pick.pickable) switchProfile(p.name)
                            },
                        )
                    }
                }
            }
        }
        if (compact) DenseTouch { actions() } else actions()
    }
}

/**
 * Header actions sit 40 dp apart instead of Material's 48 dp minimum touch
 * target, which spread small buttons far apart on the terminal and chat headers.
 */
@Composable
fun DenseTouch(content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides 40.dp, content = content)
}

/** The header's usage: the current profile's name and `(tag, percent)` bars. */
data class HeaderMeters(val name: String?, val bars: List<Pair<String, Float>>)

/**
 * The profile whose usage the header shows: the computer's focused Claude
 * agent's (the phone follows its focus), else the focused agent's as the
 * agents list last held it, else the one claude-swap starts from.
 */
fun shownProfile(overview: Overview?, agents: Agents? = null): String? {
    val shown = agents?.agents?.firstOrNull { it.focused && (agents.selectedHostId == null || it.hostId == agents.selectedHostId) }
    return overview?.paneProfile ?: shown?.profile ?: overview?.profiles?.current
}

/** The shown profile's 5h/7d quota first, else the status bar's usage, then the context. */
fun headerMeters(overview: Overview?, agents: Agents? = null): HeaderMeters? {
    val profiles = overview?.profiles
    val name = shownProfile(overview, agents)
    // A name not in the list (removed meanwhile) falls back to the default pointer's.
    val current = profiles?.list?.firstOrNull { it.name == name }
        ?: profiles?.list?.firstOrNull { it.name == profiles.current }
    val usage = if (current != null && (current.fiveHour != null || current.sevenDay != null)) {
        HeaderMeters(
            current.name,
            listOfNotNull(
                current.fiveHour?.let { "5h" to it.toFloat() },
                current.sevenDay?.let { "7d" to it.toFloat() },
            ),
        )
    } else {
        overview?.usage?.providers?.firstOrNull { it.windows.isNotEmpty() }?.windows
            ?.let { windows -> HeaderMeters(null, windows.take(2).map { shortTitle(it.title) to it.used }) }
    }
    val context = overview?.contextPercent?.let { "ctx" to it }
    if (usage == null && context == null) return null
    return HeaderMeters(usage?.name, usage?.bars.orEmpty() + listOfNotNull(context))
}

/** One row of the header's quick profile menu: only an enabled profile other than the current one can be picked. */
data class ProfilePick(val profile: Profile, val current: Boolean, val pickable: Boolean)

/** The quick menu's rows in the Overview card's order; empty without claude-swap. */
fun profilePicks(profiles: Profiles?): List<ProfilePick> =
    profiles?.let(::sortProfilesForDisplay).orEmpty().map {
        val current = it.name == profiles?.current
        ProfilePick(it, current, !current && !it.disabled)
    }

/** What a screen reader says for a bar's short tag; null for a tag read as it is. */
fun meterLabel(tag: String): Int? = when (tag) {
    "5h" -> R.string.meter_5h
    "7d" -> R.string.meter_7d
    "1d" -> R.string.meter_1d
    "30d" -> R.string.meter_30d
    "ctx" -> R.string.meter_ctx
    else -> null
}

private fun shortTitle(title: String) = when (title) {
    "Session" -> "5h"
    "Weekly" -> "7d"
    "Daily" -> "1d"
    "Monthly" -> "30d"
    else -> title.take(6)
}

/** How much a screen's end must stay clear of the floating tab bar; zero in Zen. */
val LocalBarInset = compositionLocalOf { 0.dp }

private val BAR_HEIGHT = 48.dp
private val BAR_MARGIN = 8.dp

/** The tab bar's height and margin, which screens pad their ends by. */
val GlassBarInset = BAR_HEIGHT + BAR_MARGIN + 4.dp

/** Room to leave at the end of a scrolling screen: the bar and the gesture area. */
@Composable
fun bottomClearance(): Dp =
    LocalBarInset.current + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

/**
 * Material 3 Expressive floating navigation bar:
 * Compact, highly ergonomic floating dock that does not crowd the main display.
 */
@Composable
fun GlassTabs(
    items: List<Pair<ImageVector, Int>>,
    selected: Int,
    haze: HazeState,
    modifier: Modifier = Modifier,
    badges: Map<Int, Int> = emptyMap(),
    hues: List<FeatureHue?> = emptyList(),
    select: (Int) -> Unit,
) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier
            .navigationBarsPadding()
            .padding(start = 24.dp, end = 24.dp, top = BAR_MARGIN, bottom = BAR_MARGIN)
            .fillMaxWidth()
            .height(BAR_HEIGHT)
            .shadow(
                elevation = 8.dp,
                shape = shape,
                ambientColor = Color.Black.copy(alpha = 0.35f),
                spotColor = Color.Black.copy(alpha = 0.20f),
            )
            .clip(shape)
            .hazeBlur(
                HazeInput.Sources(haze),
                HazeBlurStyle {
                    blurRadius(16.dp)
                    noiseFactor(0.02f)
                    backgroundColor(Palette.canvas)
                    colorEffects(listOf(HazeColorEffect.tint(Palette.surfaceContainer.copy(alpha = 0.94f))))
                },
            )
            .border(1.dp, Palette.outlineVariant, shape)
            .padding(horizontal = 6.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        items.forEachIndexed { index, (icon, label) ->
            val on = index == selected
            val hue = hues.getOrNull(index)
            val tone = hue?.color ?: Palette.accent
            val itemShape = RoundedCornerShape(50)
            val badgeCount = badges[index] ?: 0
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(itemShape)
                    .background(if (!on) Color.Transparent else hue?.tint(Palette.theme) ?: Palette.accentSoft)
                    .then(if (on) Modifier.border(1.dp, tone.copy(alpha = 0.45f), itemShape) else Modifier)
                    // Read as a tab, with whether it is the one shown.
                    .selectable(selected = on, role = Role.Tab) { select(index) },
                contentAlignment = Alignment.Center,
            ) {
                Box(contentAlignment = Alignment.TopEnd) {
                    Icon(
                        icon,
                        contentDescription = stringResource(label),
                        modifier = Modifier.size(22.dp).padding(1.dp),
                        tint = if (on) tone else Palette.muted,
                    )
                    if (badgeCount > 0) {
                        Box(
                            Modifier
                                .size(8.dp)
                                .clip(CircleShape)
                                .background(Palette.bad),
                        )
                    }
                }
            }
        }
    }
}

/** The theme list split by lightness, dark first; each half keeps its own pick. */
val THEME_GROUPS: List<Pair<Boolean, List<DarkTheme>>> = listOf(false, true).map { light -> light to THEMES.filter { it.isLight == light } }

/** A theme group's title, marked when its pick is the one shown now. */
@Composable
fun ThemeGroupTitle(light: Boolean, modifier: Modifier = Modifier) {
    val title = stringResource(if (light) R.string.themes_light else R.string.themes_dark)
    val inUse = stringResource(R.string.theme_in_use_now)
    Text(
        if (Palette.theme.isLight == light) "$title · $inUse" else title,
        style = MaterialTheme.typography.labelMedium,
        color = Palette.muted,
        modifier = modifier.padding(start = 10.dp, top = 8.dp, bottom = 2.dp).semantics { heading() },
    )
}

@Composable
fun ThemeDialog(dismiss: () -> Unit) {
    val context = LocalContext.current
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.theme)) },
        text = {
            // Two group titles join the eleven rows, which no longer fit a short phone.
            Column(Modifier.verticalScroll(rememberScrollState())) {
                THEME_GROUPS.forEach { (light, themes) ->
                    ThemeGroupTitle(light)
                    Column(Modifier.selectableGroup()) {
                        themes.forEach { theme ->
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .clip(MaterialTheme.shapes.small)
                                    .selectable(selected = Palette.picked(theme), role = Role.RadioButton) { Palette.choose(context, theme) }
                                    .padding(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                // A swatch: the canvas with its accent inside.
                                Box(
                                    Modifier.size(28.dp).clip(CircleShape).background(theme.canvas),
                                    contentAlignment = Alignment.Center,
                                ) { Box(Modifier.size(12.dp).clip(CircleShape).background(theme.accent)) }
                                Spacer(Modifier.width(12.dp))
                                Text(theme.name, modifier = Modifier.weight(1f))
                                if (Palette.picked(theme)) Icon(Icons.Default.Check, null, tint = Palette.accent)
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.done)) } },
    )
}
