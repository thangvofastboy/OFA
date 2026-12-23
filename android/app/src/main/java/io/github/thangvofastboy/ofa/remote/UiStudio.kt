package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.ChatBubble
import androidx.compose.material.icons.rounded.RestartAlt
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun UiStudioTab(
    machines: List<MachineTelemetry>,
    openChat: () -> Unit,
    openSettings: () -> Unit,
) {
    val context = LocalContext.current
    val order = UiPrefs.cardOrder
    val hidden = UiPrefs.hiddenCards

    LazyColumn(
        contentPadding = readablePadding(horizontal = 12.dp, top = 8.dp, bottom = 12.dp + bottomClearance()),
        verticalArrangement = Arrangement.spacedBy(UiPrefs.density.listGapDp.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        // Live preview reflecting current theme, accent, density, font scale, and HUD stripe.
        item(key = "preview") {
            HudCard(accentEdge = Palette.accent) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stringResource(R.string.studio_preview_title).uppercase(),
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Bold,
                        color = Palette.muted,
                        modifier = Modifier.weight(1f),
                    )
                    StatusPill(Palette.theme.name, Palette.accent, dot = true)
                }
                Spacer(Modifier.height(8.dp))
                Text(stringResource(R.string.studio_preview_body), style = MaterialTheme.typography.bodySmall, color = Palette.text)
                Spacer(Modifier.height(10.dp))
                HudMetricBar("HUD LOAD", "42%", 0.42f, Level.Ok)
            }
        }

        // Theme presets
        item(key = "themes_hdr") { SectionHeader(stringResource(R.string.theme)) }
        item(key = "themes_card") {
            HudCard(accentEdge = FeatureHue.General.color) {
                THEME_GROUPS.forEach { (light, themes) ->
                    ThemeGroupTitle(light)
                    Column(Modifier.selectableGroup()) {
                        themes.forEach { theme ->
                            val selected = Palette.picked(theme)
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(if (selected) Palette.accentSoft else Color.Transparent)
                                    .selectable(selected = selected, role = Role.RadioButton) { Palette.choose(context, theme) }
                                    .padding(horizontal = 10.dp, vertical = 9.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Box(
                                    Modifier.size(28.dp).clip(CircleShape).background(theme.canvas).border(1.dp, theme.line, CircleShape),
                                    contentAlignment = Alignment.Center,
                                ) { Box(Modifier.size(12.dp).clip(CircleShape).background(theme.accent)) }
                                Spacer(Modifier.width(12.dp))
                                Text(theme.name, modifier = Modifier.weight(1f), fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal)
                                if (selected) Icon(Icons.Default.Check, null, tint = Palette.accent)
                            }
                        }
                    }
                }
            }
        }

        // Custom Accent Color Swatches
        item(key = "accent_hdr") { SectionHeader(stringResource(R.string.studio_accent_title)) }
        item(key = "accent_card") {
            HudCard {
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GlassChip(
                        stringResource(R.string.studio_accent_default),
                        onClick = { UiPrefs.setCustomAccent(context, null) },
                        selected = UiPrefs.customAccent == null,
                    )
                    ACCENT_SWATCHES.forEach { (_, argb) ->
                        val picked = UiPrefs.customAccent == argb
                        Box(
                            Modifier
                                .size(34.dp)
                                .clip(CircleShape)
                                .background(Color(argb))
                                .border(if (picked) 2.5.dp else 1.dp, if (picked) Palette.text else Palette.outlineVariant, CircleShape)
                                .clickable { UiPrefs.setCustomAccent(context, argb) },
                            contentAlignment = Alignment.Center,
                        ) {
                            if (picked) Icon(Icons.Default.Check, null, Modifier.size(16.dp), tint = Palette.theme.on(Color(argb)))
                        }
                    }
                }
            }
        }

        // Layout Density, Font Scale, Start Screen, HUD Toggles
        item(key = "layout_hdr") { SectionHeader(stringResource(R.string.studio_layout_title)) }
        item(key = "layout_card") {
            HudCard {
                Text(stringResource(R.string.studio_density), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                Spacer(Modifier.height(6.dp))
                val densityLabels = listOf(
                    R.string.studio_density_compact,
                    R.string.studio_density_standard,
                    R.string.studio_density_spacious,
                )
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                    UiDensity.entries.forEachIndexed { index, d ->
                        SegmentedButton(
                            selected = UiPrefs.density == d,
                            onClick = { UiPrefs.setDensity(context, d) },
                            shape = SegmentedButtonDefaults.itemShape(index, UiDensity.entries.size),
                            modifier = Modifier.fillMaxHeight(),
                            contentPadding = SegmentTightPadding,
                        ) { SegmentLabel(stringResource(densityLabels[index])) }
                    }
                }

                Spacer(Modifier.height(14.dp))
                Text(stringResource(R.string.studio_font_scale), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                Spacer(Modifier.height(6.dp))
                val scales = listOf(
                    0.9f to R.string.studio_font_small,
                    1.0f to R.string.studio_font_normal,
                    1.12f to R.string.studio_font_large,
                )
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                    scales.forEachIndexed { index, (scale, labelRes) ->
                        SegmentedButton(
                            selected = kotlin.math.abs(UiPrefs.fontScale - scale) < 0.02f,
                            onClick = { UiPrefs.setFontScale(context, scale) },
                            shape = SegmentedButtonDefaults.itemShape(index, scales.size),
                            modifier = Modifier.fillMaxHeight(),
                            contentPadding = SegmentTightPadding,
                        ) { SegmentLabel(stringResource(labelRes)) }
                    }
                }

                Spacer(Modifier.height(14.dp))
                Text(stringResource(R.string.studio_start_screen), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                Spacer(Modifier.height(6.dp))
                val startLabels = listOf(R.string.studio_start_hub, R.string.studio_start_last)
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                    StartDestination.entries.forEachIndexed { index, dest ->
                        SegmentedButton(
                            selected = UiPrefs.startDestination == dest,
                            onClick = { UiPrefs.setStartDestination(context, dest) },
                            shape = SegmentedButtonDefaults.itemShape(index, StartDestination.entries.size),
                            modifier = Modifier.fillMaxHeight(),
                        ) { SegmentLabel(stringResource(startLabels[index])) }
                    }
                }

                Spacer(Modifier.height(12.dp))
                StudioSwitchRow(
                    title = stringResource(R.string.studio_hud_accents),
                    checked = UiPrefs.hudAccents,
                    onCheckedChange = { UiPrefs.setHudAccents(context, it) },
                )
                StudioSwitchRow(
                    title = stringResource(R.string.studio_sparklines),
                    checked = UiPrefs.showSparklines,
                    onCheckedChange = { UiPrefs.setShowSparklines(context, it) },
                )
            }
        }

        // Dashboard Cards Visibility & Ordering
        item(key = "cards_hdr") { SectionHeader(stringResource(R.string.studio_cards_title)) }
        items(order, key = { "card:${it.key}" }) { card ->
            val visible = card !in hidden
            val idx = order.indexOf(card)
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(Palette.surfaceContainer)
                    .border(Hairline, RoundedCornerShape(14.dp))
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(stringResource(overviewCardTitle(card)), modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
                IconButton(onClick = { UiPrefs.moveCardOrder(context, card, -1) }, enabled = idx > 0, modifier = Modifier.size(34.dp)) {
                    Icon(Icons.Rounded.ArrowUpward, stringResource(R.string.move_up), Modifier.size(18.dp), tint = if (idx > 0) Palette.muted else Palette.outlineVariant)
                }
                IconButton(onClick = { UiPrefs.moveCardOrder(context, card, +1) }, enabled = idx < order.lastIndex, modifier = Modifier.size(34.dp)) {
                    Icon(Icons.Rounded.ArrowDownward, stringResource(R.string.move_down), Modifier.size(18.dp), tint = if (idx < order.lastIndex) Palette.muted else Palette.outlineVariant)
                }
                Switch(checked = visible, onCheckedChange = { UiPrefs.toggleCard(context, card) })
            }
        }

        // Connection Boost Diagnostics
        item(key = "conn_hdr") { SectionHeader(stringResource(R.string.studio_network_title), hue = FeatureHue.Tailnet.color) }
        item(key = "conn_card") {
            HudCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.Speed, null, tint = FeatureHue.Tailnet.color, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.studio_network_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                }
                if (machines.isNotEmpty()) {
                    Spacer(Modifier.height(10.dp))
                    machines.forEach { m ->
                        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                            Dot(if (m.link == MachineLink.Online) Palette.good else Palette.bad)
                            Spacer(Modifier.width(8.dp))
                            Text(m.server.label, style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                m.rttMs?.takeIf { m.link == MachineLink.Online }?.let { "${it} ms" } ?: "—",
                                style = MaterialTheme.typography.labelSmall,
                                fontFamily = FontFamily.Monospace,
                                color = Palette.accent,
                            )
                        }
                    }
                }
            }
        }

        // Reset + System Settings / Chat Bubble
        item(key = "actions_row") {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = openSettings, shape = RoundedCornerShape(12.dp), modifier = Modifier.weight(1f)) {
                        Icon(Icons.Rounded.Settings, null, Modifier.size(16.dp), tint = Palette.accent)
                        Spacer(Modifier.width(6.dp))
                        Text(stringResource(R.string.settings), color = Palette.accent)
                    }
                    if (ChatBubble.supported) {
                        OutlinedButton(onClick = openChat, shape = RoundedCornerShape(12.dp), modifier = Modifier.weight(1f)) {
                            Icon(Icons.Rounded.ChatBubble, null, Modifier.size(16.dp), tint = Palette.accent)
                            Spacer(Modifier.width(6.dp))
                            Text(stringResource(R.string.chat_bubble), color = Palette.accent)
                        }
                    }
                }
                OutlinedButton(
                    onClick = { UiPrefs.resetDefaults(context) },
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Rounded.RestartAlt, null, Modifier.size(16.dp), tint = Palette.muted)
                    Spacer(Modifier.width(6.dp))
                    Text(stringResource(R.string.studio_reset), color = Palette.muted)
                }
            }
        }
    }
}

@Composable
private fun StudioSwitchRow(title: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

private fun overviewCardTitle(card: OverviewCard): Int = when (card) {
    OverviewCard.Summary -> R.string.studio_card_summary
    OverviewCard.Progress -> R.string.studio_card_progress
    OverviewCard.Reports -> R.string.studio_card_reports
    OverviewCard.Health -> R.string.show_load
    OverviewCard.PullRequest -> R.string.studio_card_pr
    OverviewCard.QuickActions -> R.string.actions
    OverviewCard.Usage -> R.string.usage
    OverviewCard.Profiles -> R.string.profiles
    OverviewCard.Details -> R.string.studio_card_details
    OverviewCard.Stop -> R.string.stop_button
}
