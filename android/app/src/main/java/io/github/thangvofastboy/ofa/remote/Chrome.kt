package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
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
import androidx.compose.material.icons.rounded.Menu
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

/**
 * A one-line header, 52 dp following Material 3 Expressive guidelines:
 * clear typography, distinct status pill, tonal usage badge, and screen actions.
 */
@Composable
fun CompactHeader(
    title: String,
    subtitle: String,
    online: Boolean,
    usage: String?,
    menu: () -> Unit,
    actions: @Composable RowScope.() -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(Palette.canvas)
            .windowInsetsPadding(WindowInsets.statusBars)
            .height(52.dp)
            .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = menu, modifier = Modifier.size(44.dp)) {
            Icon(Icons.Rounded.Menu, stringResource(R.string.sidebar), Modifier.size(24.dp), tint = Palette.text)
        }
        Column(Modifier.weight(1f).padding(start = 2.dp)) {
            Text(
                title,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                color = Palette.text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier
                        .size(7.dp)
                        .clip(CircleShape)
                        .background(if (online) Palette.good else Palette.bad)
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
        // A narrow phone keeps its width for the title and the actions; the
        // usage is on the Overview tab too.
        val width = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
        usage?.takeIf { width >= WIDE_HEADER_DP.dp }?.let {
            Text(
                it,
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                color = Palette.accent,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .padding(horizontal = 4.dp)
                    .widthIn(max = 140.dp)
                    .clip(RoundedCornerShape(50))
                    .background(Palette.surfaceContainerHigh)
                    .border(Hairline, RoundedCornerShape(50))
                    .padding(horizontal = 10.dp, vertical = 4.dp),
            )
        }
        actions()
    }
}

/** The current profile's usage in a few characters: `work · 5h 34% · 7d 12%`. */
fun usageHeadline(overview: Overview?): String? {
    val profiles = overview?.profiles
    val current = profiles?.list?.firstOrNull { it.name == profiles.current }
    if (current != null && (current.fiveHour != null || current.sevenDay != null)) {
        return listOfNotNull(
            current.name,
            current.fiveHour?.let { "5h ${it.toInt()}%" },
            current.sevenDay?.let { "7d ${it.toInt()}%" },
        ).joinToString(" · ")
    }
    val windows = overview?.usage?.providers?.firstOrNull { it.windows.isNotEmpty() }?.windows ?: return null
    return windows.take(2).joinToString(" · ") { "${shortTitle(it.title)} ${it.used.toInt()}%" }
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
            val itemShape = RoundedCornerShape(50)
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(itemShape)
                    .background(if (on) Palette.accentSoft else Color.Transparent)
                    // Read as a tab, with whether it is the one shown.
                    .selectable(selected = on, role = Role.Tab) { select(index) },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    icon,
                    contentDescription = stringResource(label),
                    modifier = Modifier.size(22.dp),
                    tint = if (on) Palette.accent else Palette.muted,
                )
            }
        }
    }
}

@Composable
fun ThemeDialog(dismiss: () -> Unit) {
    val context = LocalContext.current
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        title = { Text(stringResource(R.string.theme)) },
        text = {
            Column {
                THEMES.forEach { theme ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(MaterialTheme.shapes.small)
                            .selectable(selected = theme == Palette.theme, role = Role.RadioButton) { Palette.choose(context, theme) }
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
                        if (theme == Palette.theme) Icon(Icons.Default.Check, null, tint = Palette.accent)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.done)) } },
    )
}
