package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.max
import kotlin.math.min

/**
 * Each feature's own colour, defined once: [dark] on dark themes, [light] on
 * light ones. Identity only (badges, card edges, the selected tab, action
 * icons); status keeps the theme's good, warn and bad.
 */
enum class FeatureHue(private val dark: Long, private val light: Long) {
    // keep-sorted start
    Agents(0xFF4ADE80, 0xFF15803D),
    Chat(0xFFA78BFA, 0xFF6D28D9),
    Cleanup(0xFFFB923C, 0xFFC2410C),
    DevLoop(0xFFF472B6, 0xFFBE185D),
    General(0xFF94A3B8, 0xFF475569),
    Monitor(0xFF2DD4BF, 0xFF0F766E),
    PcControl(0xFFE879F9, 0xFFA21CAF),
    Tailnet(0xFF60A5FA, 0xFF1D4ED8),
    Tasks(0xFF818CF8, 0xFF4338CA),
    Terminal(0xFF22D3EE, 0xFF0E7490),
    // keep-sorted end
    ;

    /** The hue on [theme], lifted toward its text until an icon reads on its badge on every surface. */
    fun on(theme: DarkTheme): Color = guardedIcon(Color(if (theme.isLight) light else dark), theme)

    /** The badge's translucent fill; it composites over whatever surface it sits on. */
    fun tint(theme: DarkTheme): Color = wash(on(theme), theme)

    /** The badge fill as it looks over [surface]. */
    fun badgeFill(theme: DarkTheme, surface: Color): Color = badge(on(theme), theme, surface)

    /** A hairline border in the hue. */
    fun edge(theme: DarkTheme): Color = on(theme).copy(alpha = 0.30f)

    /** The hue on the theme in use. */
    val color: Color get() = on(Palette.theme)
}

/** What [guardedIcon] depends on; the accent is left out, so a custom accent adds no entries. */
private data class Resolved(val base: Color, val light: Boolean, val canvas: Color, val card: Color, val raised: Color, val text: Color)

// Bounded by base colours x themes; read from the UI thread and the bubble service.
private val resolved = ConcurrentHashMap<Resolved, Color>()

/** [base] on [theme], lifted toward its text until an icon reads on its badge on every surface. */
internal fun guardedIcon(base: Color, theme: DarkTheme): Color =
    resolved.getOrPut(Resolved(base, theme.isLight, theme.canvas, theme.card, theme.raised, theme.text)) { guard(base, theme) }

private fun guard(base: Color, theme: DarkTheme): Color {
    val surfaces = listOf(theme.canvas, theme.card, theme.raised)
    for (step in 0..GUARD_STEPS) {
        val color = lerp(base, theme.text, step / GUARD_STEPS.toFloat())
        if (surfaces.all { contrastRatio(color, badge(color, theme, it)) >= ICON_CONTRAST }) return color
    }
    return theme.text
}

private const val GUARD_STEPS = 20
private const val ICON_CONTRAST = 3f

internal fun wash(color: Color, theme: DarkTheme): Color = color.copy(alpha = if (theme.isLight) 0.12f else 0.16f)

internal fun badge(color: Color, theme: DarkTheme, surface: Color): Color = wash(color, theme).compositeOver(surface)

/** WCAG contrast ratio of two opaque colours, 1 to 21. */
fun contrastRatio(a: Color, b: Color): Float {
    val x = a.luminance()
    val y = b.luminance()
    return (max(x, y) + 0.05f) / (min(x, y) + 0.05f)
}

/** Overview is the app's own identity, so it keeps the theme accent. */
val ComputerTab.hue: FeatureHue?
    get() = when (this) {
        ComputerTab.Overview -> null
        ComputerTab.Workspaces -> FeatureHue.Terminal
        ComputerTab.Agents -> FeatureHue.Agents
        ComputerTab.Terminal -> FeatureHue.Terminal
        ComputerTab.Chat -> FeatureHue.Chat
    }

val HubTab.hue: FeatureHue
    get() = when (this) {
        HubTab.System -> FeatureHue.Monitor
        HubTab.Tasks -> FeatureHue.Tasks
        HubTab.Agents -> FeatureHue.Agents
        HubTab.Studio -> FeatureHue.General
    }

val AppFeature.hue: FeatureHue
    get() = when (this) {
        AppFeature.Browser -> FeatureHue.Tailnet
        AppFeature.Changes -> FeatureHue.DevLoop
        AppFeature.Cleanup -> FeatureHue.Cleanup
        AppFeature.Reports -> FeatureHue.DevLoop
        AppFeature.DevTools -> FeatureHue.DevLoop
        AppFeature.PcControl -> FeatureHue.PcControl
        AppFeature.SubAgents -> FeatureHue.Agents
        AppFeature.SubAgentsAll -> FeatureHue.Agents
        AppFeature.SubAgentsExpanded -> FeatureHue.Agents
    }

/** A feature's icon on a rounded badge of its hue. */
@Composable
fun FeatureIcon(
    icon: ImageVector,
    hue: FeatureHue,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    size: Dp = 28.dp,
) = HueBadge(icon, hue.on(Palette.theme), contentDescription, modifier, size)

/** [icon] in [fg] on a rounded badge washed in the same colour. */
@Composable
internal fun HueBadge(icon: ImageVector, fg: Color, contentDescription: String?, modifier: Modifier, size: Dp) {
    val theme = Palette.theme
    val shape = RoundedCornerShape(9.dp)
    Box(
        modifier.size(size).clip(shape).background(wash(fg, theme)).border(1.dp, fg.copy(alpha = 0.30f), shape),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription, Modifier.size(size * 0.58f), tint = fg)
    }
}
