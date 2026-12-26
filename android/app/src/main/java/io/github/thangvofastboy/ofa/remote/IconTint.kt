package io.github.thangvofastboy.ofa.remote

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * A soft colour for one action or setting icon, picked from a fixed key (a
 * string resource's name) rather than the row's place in its list. It shares
 * [FeatureHue]'s contrast guard and badge, so it reads on every surface; like
 * [FeatureHue] it leaves a custom accent alone.
 */
@JvmInline
value class IconTint(val slot: Int) {
    /** 30 degree hue steps on two levels, so even the closest pair of tints is easy to tell apart. */
    private val hue: Int get() = slot % HUES
    private val deep: Boolean get() = slot / HUES % 2 == 1

    /** The pastel before the guard: light and airy on dark themes, a deeper shade on light ones. */
    fun base(theme: DarkTheme): Color = Color.hsl(
        hue = hue * 360f / HUES,
        saturation = when {
            theme.isLight -> 0.55f
            deep -> 0.55f
            else -> 0.70f
        },
        lightness = when {
            theme.isLight && deep -> 0.30f
            theme.isLight -> 0.42f
            deep -> 0.70f
            else -> 0.80f
        },
    )

    /** The icon colour on [theme], lifted until it reads on its badge. */
    fun on(theme: DarkTheme): Color = guardedIcon(base(theme), theme)

    companion object {
        const val HUES = 12

        /** Every hue on both levels: enough for the longest menu to give every row its own. */
        const val SLOTS = HUES * 2

        /** A key's own tint, alone: its hue on the first level. */
        fun of(key: String): IconTint = IconTint(hashHue(key))

        /**
         * One tint per key, distinct while there are at most [SLOTS] keys. The
         * first [HUES] keys spread evenly round the hue circle on the first level
         * and the rest round the second, so a short menu's tints sit far apart.
         * Keys are settled in the order of their own hue, starting at the first
         * one's, so where a row sits in its menu never changes a colour; the set
         * of keys does, which is why menus pass hidden rows too.
         */
        fun distinct(keys: Iterable<String>): Map<String, IconTint> {
            val sorted = keys.toSortedSet().sortedBy(::hashHue)
            if (sorted.isEmpty()) return emptyMap()
            val start = hashHue(sorted.first())
            val n = sorted.size
            return sorted.withIndex().associate { (i, key) ->
                val level = i / HUES
                val onLevel = minOf(HUES, n - level * HUES)
                val hue = (start + (i % HUES) * HUES / onLevel) % HUES
                key to IconTint(level % 2 * HUES + hue)
            }
        }

        // String.hashCode is fixed by the JVM spec; the mix spreads keys that differ only at the end.
        private fun hashHue(key: String): Int {
            var h = key.hashCode()
            h = h xor (h ushr 16)
            h *= 0x45d9f3b
            h = h xor (h ushr 16)
            return Math.floorMod(h, HUES)
        }
    }
}

/** Tints for a menu's rows, keyed by their label resources; distinct within the menu. */
@Composable
fun rememberTints(labels: List<Int>): Map<Int, IconTint> {
    val resources = LocalContext.current.resources
    return remember(labels, resources) {
        val names = labels.associateWith(resources::getResourceEntryName)
        val byName = IconTint.distinct(names.values)
        names.mapValues { byName.getValue(it.value) }
    }
}

/** The tint of a row outside [tints]: its own slot, from its label's name. */
@Composable
fun tintFor(label: Int, tints: Map<Int, IconTint> = emptyMap()): IconTint {
    val resources = LocalContext.current.resources
    return tints[label] ?: remember(label, resources) { IconTint.of(resources.getResourceEntryName(label)) }
}

/** An action icon on a soft badge of its own tint. */
@Composable
fun TintIcon(icon: ImageVector, tint: IconTint, modifier: Modifier = Modifier, size: Dp = 26.dp) =
    HueBadge(icon, tint.on(Palette.theme), null, modifier, size)
