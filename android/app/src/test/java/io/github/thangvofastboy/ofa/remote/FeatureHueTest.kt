package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FeatureHueTest {
    private fun DarkTheme.surfaces() = listOf("canvas" to canvas, "card" to card, "raised" to raised)

    private fun assertAtLeast(min: Float, actual: Float, what: String) =
        assertTrue("$what: $actual < $min", actual >= min)

    @Test
    fun contrastMatchesWcag() {
        assertEquals(21f, contrastRatio(Color.White, Color.Black), 0.01f)
        assertEquals(1f, contrastRatio(Color.Red, Color.Red), 0.001f)
        // WCAG's own reference: #767676 on white is the lightest grey that passes AA.
        assertEquals(4.54f, contrastRatio(Color(0xFF767676), Color.White), 0.01f)
    }

    @Test
    fun iconsReadOnTheTabBarAndOnASelectedChip() {
        THEMES.forEach { theme ->
            // GlassTabs tints the canvas with the card at 94%; a selected GlassChip sits on accentSoft.
            val bar = theme.surfaceContainer.copy(alpha = 0.94f).compositeOver(theme.canvas)
            FeatureHue.entries.forEach { hue ->
                val fg = hue.on(theme)
                assertAtLeast(3f, contrastRatio(fg, hue.badgeFill(theme, bar)), "${theme.key} ${hue.name} tab bar")
                assertAtLeast(3f, contrastRatio(fg, theme.accentSoft), "${theme.key} ${hue.name} accentSoft")
            }
        }
    }

    @Test
    fun customAccentLeavesHuesAlone() {
        THEMES.forEach { theme ->
            val custom = theme.withAccent(0xFFFF0000)
            FeatureHue.entries.forEach { assertEquals(it.on(theme), it.on(custom)) }
        }
    }

    @Test
    fun iconsReadOnTheirBadgeAndSurface() {
        THEMES.forEach { theme ->
            FeatureHue.entries.forEach { hue ->
                val fg = hue.on(theme)
                theme.surfaces().forEach { (name, surface) ->
                    val where = "${theme.key} ${hue.name} $name"
                    assertAtLeast(3f, contrastRatio(fg, hue.badgeFill(theme, surface)), "$where icon/badge")
                    assertAtLeast(3f, contrastRatio(fg, surface), "$where icon/surface")
                    assertAtLeast(4.5f, contrastRatio(theme.text, hue.badgeFill(theme, surface)), "$where text/badge")
                }
                assertAtLeast(4.5f, contrastRatio(theme.on(fg), fg), "${theme.key} ${hue.name} content/fill")
            }
        }
    }

    @Test
    fun contentReadsOnTheBadFill() {
        THEMES.forEach { assertAtLeast(4f, contrastRatio(it.on(it.bad), it.bad), "${it.key} on bad") }
    }

    @Test
    fun huesStayDistinctWithinATheme() {
        THEMES.forEach { theme ->
            val colors = FeatureHue.entries.map { it.on(theme) }
            assertEquals(theme.key, colors.size, colors.toSet().size)
        }
    }

    @Test
    fun guardLiftsAWeakHue() {
        val grey = Color(0xFF4A4A4A)
        val theme = THEMES.first().copy(key = "test", canvas = grey, card = grey, raised = grey)
        FeatureHue.entries.forEach { hue ->
            val fg = hue.on(theme)
            assertAtLeast(3f, contrastRatio(fg, hue.badgeFill(theme, grey)), "guard ${hue.name}")
        }
    }

    @Test
    fun guardEndsWhenNothingReaches() {
        val mid = Color(0xFF777777)
        val theme = THEMES.first().copy(key = "test", canvas = mid, card = mid, raised = mid, text = mid)
        assertEquals(mid, FeatureHue.Chat.on(theme))
    }
}
