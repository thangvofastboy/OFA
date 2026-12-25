package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp

// Its own list, not FeatureHue.entries: that one grows sorted and would recolour every device.
// Green is left out so a stripe never reads as a status.
internal val DEVICE_HUES = listOf(
    FeatureHue.Tailnet,
    FeatureHue.Cleanup,
    FeatureHue.Chat,
    FeatureHue.DevLoop,
    FeatureHue.Terminal,
    FeatureHue.PcControl,
)

/**
 * One colour per device: the host id's hash picks it, and a device whose pick is taken gets the
 * next free one, so a host only ever moves for one listed before it. Colours repeat only past
 * [DEVICE_HUES].size devices.
 */
internal fun deviceHues(hostIds: List<String?>): Map<String?, FeatureHue> = buildMap {
    val taken = mutableSetOf<Int>()
    hostIds.distinct().forEach { id ->
        if (taken.size == DEVICE_HUES.size) taken.clear()
        var slot = Math.floorMod(id.orEmpty().hashCode(), DEVICE_HUES.size)
        while (!taken.add(slot)) slot = (slot + 1) % DEVICE_HUES.size
        put(id, DEVICE_HUES[slot])
    }
}

/**
 * The colours to mark [entries] with, empty while they come from one device. [hostIds] is every
 * host the computer lists, so a host's colour does not depend on which hosts have tabs right now.
 */
internal fun deviceStripes(hostIds: List<String>, entries: List<TerminalTabEntry>): Map<String?, FeatureHue> {
    val present = entries.map { it.workspaceKey.first }.distinct()
    if (present.size < 2) return emptyMap()
    val unlisted = present.filterNot { it in hostIds }.sortedBy { it.orEmpty() }
    return deviceHues(hostIds + unlisted)
}

/** The section headers drawn above one row of the tab list. */
internal data class RowHeaders(val favorites: Boolean, val device: Boolean, val workspace: Boolean)

/** [entries] in list order, favourites first; each item answers for the row at its index. */
internal fun rowHeaders(entries: List<TerminalTabEntry>, multiDevice: Boolean, multiWorkspace: Boolean): List<RowHeaders> =
    entries.mapIndexed { index, entry ->
        val previous = entries.getOrNull(index - 1)
        if (entry.favorite) {
            RowHeaders(favorites = previous == null, device = false, workspace = false)
        } else {
            // The first row under the favourites starts its blocks again.
            val above = previous?.takeUnless { it.favorite }
            RowHeaders(
                favorites = false,
                device = multiDevice && (above == null || above.workspaceKey.first != entry.workspaceKey.first),
                workspace = multiWorkspace && (above == null || above.workspaceKey != entry.workspaceKey),
            )
        }
    }

/** The device stripe down a row's start edge. */
internal fun DrawScope.drawStartStripe(color: Color) {
    val width = 3.dp.toPx()
    val x = if (layoutDirection == LayoutDirection.Rtl) size.width - width else 0f
    drawRect(color, topLeft = Offset(x, 0f), size = Size(width, size.height))
}

@Composable
internal fun DeviceSectionHeader(label: String, hue: FeatureHue, hasTopDivider: Boolean) {
    if (hasTopDivider) {
        HorizontalDivider(thickness = 1.dp, color = Palette.outlineVariant)
    }
    Row(
        Modifier
            .fillMaxWidth()
            .background(hue.tint(Palette.theme))
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(hue.color))
        Text(
            label,
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.Bold,
            color = hue.color,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
