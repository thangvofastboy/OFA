package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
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
import androidx.compose.material.icons.automirrored.filled.ArrowBack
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

/**
 * A one-line header, 48 dp instead of Material's 64: the title, a status dot
 * with the address, the current profile's usage, then the screen's actions.
 */
@Composable
fun CompactHeader(
    title: String,
    subtitle: String,
    online: Boolean,
    usage: String?,
    back: () -> Unit,
    actions: @Composable RowScope.() -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(Palette.canvas)
            .windowInsetsPadding(WindowInsets.statusBars)
            .height(48.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = back, modifier = Modifier.size(44.dp)) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.servers_title), Modifier.size(20.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Dot(if (online) Palette.good else Palette.bad)
                Spacer(Modifier.width(5.dp))
                Text(subtitle, fontSize = 10.sp, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        usage?.let {
            Text(
                it,
                fontSize = 11.sp,
                color = Palette.text,
                maxLines = 1,
                modifier = Modifier
                    .padding(horizontal = 4.dp)
                    .clip(CircleShape)
                    .background(Palette.raised)
                    .padding(horizontal = 8.dp, vertical = 3.dp),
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

private val BAR_HEIGHT = 60.dp
private val BAR_MARGIN = 12.dp

/** The tab bar's height and margin, which screens pad their ends by. */
val GlassBarInset = BAR_HEIGHT + BAR_MARGIN * 2

/** Room to leave at the end of a scrolling screen: the bar and the gesture area. */
@Composable
fun bottomClearance(): Dp =
    LocalBarInset.current + WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

/**
 * The tabs as a floating pill of frosted glass: what scrolls beneath shows
 * through blurred and tinted with the theme, under a thin bright rim. Below
 * Android 12 the blur becomes a translucent scrim.
 */
@Composable
fun GlassTabs(
    items: List<Pair<ImageVector, Int>>,
    selected: Int,
    haze: HazeState,
    modifier: Modifier = Modifier,
    select: (Int) -> Unit,
) {
    val shape = RoundedCornerShape(30.dp)
    val tint = Palette.card.copy(alpha = 0.55f)
    Row(
        modifier
            .navigationBarsPadding()
            .padding(horizontal = 20.dp, vertical = BAR_MARGIN)
            .fillMaxWidth()
            .height(BAR_HEIGHT)
            .shadow(18.dp, shape, ambientColor = Color.Black, spotColor = Color.Black)
            .clip(shape)
            .hazeBlur(
                HazeInput.Sources(haze),
                HazeBlurStyle {
                    blurRadius(24.dp)
                    noiseFactor(0.08f)
                    backgroundColor(Palette.canvas)
                    colorEffects(listOf(HazeColorEffect.tint(tint)))
                },
            )
            .border(
                1.dp,
                Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.28f), Color.White.copy(alpha = 0.04f))),
                shape,
            )
            .padding(6.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        items.forEachIndexed { index, (icon, label) ->
            val on = index == selected
            val pill = RoundedCornerShape(24.dp)
            Column(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(pill)
                    .then(
                        if (on) {
                            Modifier
                                .background(Brush.verticalGradient(listOf(Palette.accent.copy(alpha = 0.32f), Palette.accent.copy(alpha = 0.16f))))
                                .border(1.dp, Color.White.copy(alpha = 0.18f), pill)
                        } else {
                            Modifier
                        },
                    )
                    .clickable { select(index) },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Icon(icon, null, Modifier.size(20.dp), tint = if (on) Palette.text else Palette.muted)
                Text(stringResource(label), fontSize = 10.sp, color = if (on) Palette.text else Palette.muted, maxLines = 1)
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
                            .clickable { Palette.choose(context, theme) }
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
