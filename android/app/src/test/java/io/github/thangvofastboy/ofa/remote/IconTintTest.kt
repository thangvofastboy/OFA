package io.github.thangvofastboy.ofa.remote

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.ui.graphics.compositeOver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class IconTintTest {
    private val moreMenu = ('a'..'m').map { "row_$it" }

    private fun assertAtLeast(min: Float, actual: Float, what: String) =
        assertTrue("$what: $actual < $min", actual >= min)

    @Test
    fun everyRowOfAMenuGetsItsOwnTint() {
        val tints = IconTint.distinct(moreMenu)
        assertEquals(moreMenu.toSet(), tints.keys)
        assertEquals(moreMenu.size, tints.values.toSet().size)
    }

    @Test
    fun aFullMenuStillFillsEverySlotOnce() {
        val keys = (1..IconTint.SLOTS).map { "row_$it" }
        assertEquals(IconTint.SLOTS, IconTint.distinct(keys).values.toSet().size)
    }

    @Test
    fun moreKeysThanSlotsStillGetATint() {
        val keys = (1..IconTint.SLOTS * 2).map { "row_$it" }
        val tints = IconTint.distinct(keys)
        assertEquals(keys.toSet(), tints.keys)
        assertTrue(tints.values.all { it.slot in 0 until IconTint.SLOTS })
    }

    @Test
    fun orderNeverChangesATint() {
        assertEquals(IconTint.distinct(moreMenu), IconTint.distinct(moreMenu.reversed()))
        assertEquals(IconTint.distinct(moreMenu), IconTint.distinct(moreMenu.shuffled(kotlin.random.Random(7))))
    }

    @Test
    fun aKeyAloneAlwaysGetsTheSameTint() {
        assertEquals(IconTint.of("settings"), IconTint.of("settings"))
        // A key nobody else claims keeps its own slot inside a menu too.
        assertEquals(IconTint.of("browser"), IconTint.distinct(listOf("browser")).getValue("browser"))
    }

    @Test
    fun everySlotReadsOnItsBadgeOnEverySurface() {
        THEMES.forEach { theme ->
            val surfaces = listOf("canvas" to theme.canvas, "card" to theme.card, "raised" to theme.raised)
            (0 until IconTint.SLOTS).map(::IconTint).forEach { tint ->
                val fg = tint.on(theme)
                surfaces.forEach { (name, surface) ->
                    val where = "${theme.key} slot ${tint.slot} $name"
                    assertAtLeast(3f, contrastRatio(fg, wash(fg, theme).compositeOver(surface)), "$where icon/badge")
                    assertAtLeast(3f, contrastRatio(fg, surface), "$where icon/surface")
                }
            }
        }
    }

    @Test
    fun everySlotIsItsOwnColourOnEveryTheme() {
        THEMES.forEach { theme ->
            val colors = (0 until IconTint.SLOTS).map { IconTint(it).on(theme) }
            assertEquals(theme.key, colors.size, colors.toSet().size)
            // The guard's last resort is the text colour; a tint that fell back to it would look like no tint.
            assertTrue(theme.key, colors.none { it == theme.text })
        }
    }

    @Test
    fun darkThemesKeepTheTintsSoft() {
        // Pastel: on a dark theme the base is light and not fully saturated.
        THEMES.filterNot { it.isLight }.forEach { theme ->
            (0 until IconTint.SLOTS).map(::IconTint).forEach { tint ->
                val base = tint.base(theme)
                val hi = maxOf(base.red, base.green, base.blue)
                val lo = minOf(base.red, base.green, base.blue)
                assertTrue("${theme.key} slot ${tint.slot} too loud", lo >= 0.5f && hi - lo <= 0.4f)
            }
        }
    }

    @Test
    fun customAccentLeavesTintsAlone() {
        THEMES.forEach { theme ->
            val custom = theme.withAccent(0xFFFF0000)
            (0 until IconTint.SLOTS).map(::IconTint).forEach { assertEquals(it.on(theme), it.on(custom)) }
        }
    }

    @Test
    fun aShortMenuSpreadsItsHuesFarApart() {
        (2..IconTint.HUES).forEach { n ->
            val hues = IconTint.distinct((1..n).map { "key_$it" }).values.map { it.slot }
            assertTrue("n=$n stays on the first level", hues.all { it < IconTint.HUES })
            val sorted = hues.sorted()
            val gaps = sorted.zipWithNext { a, b -> b - a } + (sorted.first() + IconTint.HUES - sorted.last())
            assertTrue("n=$n gaps $gaps", gaps.min() >= IconTint.HUES / n)
        }
    }

    @Test
    fun hiddenRowsKeepTheirTintAndDangerousOnesTakeNone() {
        val rows = MenuRows().apply {
            item(1, Icons.Default.Check) {}
            item(2, Icons.Default.Check, visible = false) {}
            divider()
            item(3, Icons.Default.Check, danger = true) {}
        }.rows
        assertEquals(listOf(1, 2), rows.tintLabels())
    }

    @Test
    fun everySettingsGroupFitsDistinctTints() {
        SettingsSection.entries.forEach { section ->
            val titles = settingTitles(section)
            assertEquals(section.name, titles.size, titles.toSet().size)
            assertTrue(section.name, titles.size <= IconTint.SLOTS)
        }
        assertEquals(SettingRow.entries.map { it.title }.toSet().size, SettingRow.entries.size)
    }
}
