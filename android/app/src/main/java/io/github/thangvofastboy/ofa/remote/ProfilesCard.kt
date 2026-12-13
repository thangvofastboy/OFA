package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** Orders profiles: active first, then enabled sorted by most remaining 5H/7D quota, disabled last. */
internal fun sortProfilesForDisplay(profiles: Profiles): List<Profile> =
    profiles.list.sortedWith(
        compareByDescending<Profile> { it.name == profiles.current }
            .thenBy { it.disabled }
            .thenBy { it.fiveHour == null }
            .thenBy { it.fiveHour ?: 0.0 }
            .thenBy { it.sevenDay ?: 0.0 }
            .thenBy { it.name },
    )

/** Best enabled profile when different from `profiles.current`, or null when current is already best. */
internal fun recommendedProfile(profiles: Profiles): String? {
    val best = profiles.best?.takeIf { candidate ->
        profiles.list.any { it.name == candidate && !it.disabled }
    } ?: profiles.list
        .filter { !it.disabled }
        .minWithOrNull(
            compareBy<Profile> { it.fiveHour == null }
                .thenBy { it.fiveHour ?: 0.0 }
                .thenBy { it.sevenDay ?: 0.0 }
                .thenBy { it.name },
        )?.name
    return best?.takeIf { it != profiles.current }
}

private fun quotaColor(used: Double): Color = when {
    used >= 85.0 -> Palette.bad
    used >= 60.0 -> Palette.warn
    else -> Palette.good
}

@Composable
internal fun ProfilesCard(profiles: Profiles, switch: (String) -> Unit) {
    val ordered = remember(profiles) { sortProfilesForDisplay(profiles) }
    val best = remember(profiles) { recommendedProfile(profiles) }
    val enabledCount = remember(profiles) { profiles.list.count { !it.disabled } }
    var expandedName by remember { mutableStateOf<String?>(null) }

    Panel {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                stringResource(R.string.profiles).uppercase(),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
                modifier = Modifier.weight(1f),
            )
            Text(
                "$enabledCount/${profiles.list.size}",
                style = MaterialTheme.typography.labelSmall,
                fontFamily = FontFamily.Monospace,
                color = Palette.muted,
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .background(Palette.surfaceContainerLow)
                    .border(Hairline, RoundedCornerShape(6.dp))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            )
            if (best != null) {
                GlassChip(
                    label = stringResource(R.string.profile_best_action),
                    onClick = { switch(best) },
                    selected = true,
                    leading = { Icon(Icons.Rounded.AutoAwesome, null, Modifier.size(14.dp), tint = Palette.accent) },
                )
            }
        }
        Spacer(Modifier.height(6.dp))
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ordered.forEach { profile ->
                val current = profile.name == profiles.current
                val isBest = profile.name == best
                val expanded = expandedName == profile.name
                val hasDetail = profile.limits.isNotEmpty() || profile.note != null
                val cardShape = RoundedCornerShape(12.dp)
                val border = when {
                    current -> BorderStroke(1.dp, Palette.accent.copy(alpha = 0.7f))
                    isBest -> BorderStroke(1.dp, Palette.good.copy(alpha = 0.5f))
                    else -> Hairline
                }
                val bg = if (current) Palette.accentSoft.copy(alpha = 0.65f) else Palette.surfaceContainerLow
                val dotColor = when {
                    profile.disabled -> Palette.muted
                    current -> Palette.accent
                    profile.fiveHour != null -> quotaColor(profile.fiveHour)
                    profile.sevenDay != null -> quotaColor(profile.sevenDay)
                    else -> Palette.muted
                }
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clip(cardShape)
                        .background(bg)
                        .border(border, cardShape)
                        .clickable(enabled = hasDetail || (!current && !profile.disabled)) {
                            if (hasDetail) {
                                expandedName = if (expanded) null else profile.name
                            } else if (!current && !profile.disabled) {
                                switch(profile.name)
                            }
                        }
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                ) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Dot(dotColor)
                        Spacer(Modifier.width(8.dp))
                        Column(Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text(
                                    profile.name,
                                    fontWeight = if (current) FontWeight.SemiBold else FontWeight.Medium,
                                    color = if (profile.disabled) Palette.muted else Palette.text,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f, fill = false),
                                )
                                when {
                                    profile.disabled -> StatusPill(stringResource(R.string.profile_disabled), Palette.muted)
                                    current -> StatusPill(stringResource(R.string.profile_active_badge), Palette.accent, dot = true)
                                    isBest -> StatusPill(stringResource(R.string.profile_best_badge), Palette.good)
                                }
                            }
                            profile.email?.let { email ->
                                Text(
                                    email,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = Palette.muted,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        if (current) {
                            Icon(Icons.Rounded.Check, null, Modifier.size(18.dp), tint = Palette.accent)
                        } else if (!profile.disabled) {
                            OutlinedButton(
                                onClick = { switch(profile.name) },
                                border = BorderStroke(1.dp, if (isBest) Palette.good else Palette.outlineVariant),
                                colors = ButtonDefaults.outlinedButtonColors(contentColor = if (isBest) Palette.good else Palette.text),
                                modifier = Modifier.height(32.dp),
                            ) {
                                Text(stringResource(R.string.profile_use_action), style = MaterialTheme.typography.labelSmall)
                            }
                        }
                        if (hasDetail) {
                            Spacer(Modifier.width(4.dp))
                            Icon(
                                if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                                null,
                                Modifier.size(18.dp),
                                tint = Palette.muted,
                            )
                        }
                    }
                    if (!profile.disabled && (profile.fiveHour != null || profile.sevenDay != null)) {
                        Spacer(Modifier.height(8.dp))
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            profile.fiveHour?.let { used ->
                                QuotaMiniBar("5H", used, Modifier.weight(1f))
                            }
                            profile.sevenDay?.let { used ->
                                QuotaMiniBar("7D", used, Modifier.weight(1f))
                            }
                        }
                    }
                    if (expanded && hasDetail) {
                        Spacer(Modifier.height(8.dp))
                        profile.limits.forEach { lim ->
                            QuotaMiniBar(lim.label, lim.used, Modifier.fillMaxWidth().padding(vertical = 2.dp))
                        }
                        profile.note?.let { note ->
                            Spacer(Modifier.height(4.dp))
                            Text(note, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun QuotaMiniBar(label: String, used: Double, modifier: Modifier = Modifier) {
    val leftPct = (100.0 - used).coerceIn(0.0, 100.0).toInt()
    val tint = quotaColor(used)
    Column(modifier) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(label, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                "$leftPct%",
                style = MaterialTheme.typography.labelSmall,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold,
                color = tint,
            )
        }
        Spacer(Modifier.height(3.dp))
        LinearProgressIndicator(
            progress = { (leftPct / 100f).coerceIn(0f, 1f) },
            modifier = Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(3.dp)),
            color = tint,
            trackColor = Palette.surfaceContainerHigh,
        )
    }
}
