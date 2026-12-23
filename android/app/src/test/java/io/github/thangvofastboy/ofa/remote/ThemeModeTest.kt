package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ThemeModeTest {
    private fun theme(key: String) = THEMES.first { it.key == key }
    private val amoled = theme(DEFAULT_DARK)
    private val light = theme(DEFAULT_LIGHT)
    private val cyber = theme("cyber")
    private val nord = theme("nord")

    private fun assertShows(look: Look, onDark: DarkTheme, onLight: DarkTheme) {
        assertEquals(onDark.key, look.theme(systemDark = true).key)
        assertEquals(onLight.key, look.theme(systemDark = false).key)
    }

    @Test
    fun nothingSavedIsDarkAmoled() {
        val look = lookFrom(mode = null, legacy = null, dark = null, light = null)
        assertEquals(Look(ThemeMode.Dark, amoled, light), look)
        assertShows(look, amoled, amoled)
    }

    @Test
    fun legacyDarkThemeKeepsItAsTheDarkPick() {
        val look = lookFrom(null, "cyber", null, null)
        assertEquals(Look(ThemeMode.Dark, cyber, light), look)
        assertShows(look, cyber, cyber)
    }

    @Test
    fun legacyLightThemeBecomesLightMode() {
        val look = lookFrom(null, DEFAULT_LIGHT, null, null)
        assertEquals(Look(ThemeMode.Light, amoled, light), look)
        assertShows(look, light, light)
    }

    @Test
    fun unknownLegacyThemeFallsBackToDefault() {
        assertEquals(Look(ThemeMode.Dark, amoled, light), lookFrom(null, "gone", null, null))
    }

    @Test
    fun followSystemSwitchesBetweenPicks() {
        val look = lookFrom("system", null, "nord", DEFAULT_LIGHT)
        assertEquals(Look(ThemeMode.System, nord, light), look)
        assertShows(look, nord, light)
    }

    @Test
    fun unknownModeAndWrongSlotFallBack() {
        assertEquals(Look(ThemeMode.Dark, amoled, light), lookFrom("bogus", null, DEFAULT_LIGHT, "cyber"))
    }

    @Test
    fun savedKeysWinOverLegacy() {
        // A reset writes every key, so the legacy theme can't come back.
        assertEquals(Look(ThemeMode.Dark, amoled, light), lookFrom("dark", "cyber", DEFAULT_DARK, DEFAULT_LIGHT))
        assertEquals(DEFAULT_LOOK, lookFrom(DEFAULT_LOOK.mode.key, "cyber", DEFAULT_LOOK.dark.key, DEFAULT_LOOK.light.key))
    }

    @Test
    fun everyLegacyThemeBecomesItsModesPick() {
        THEMES.forEach { old ->
            val look = lookFrom(null, old.key, null, null)
            assertEquals(old.key, if (old.isLight) ThemeMode.Light else ThemeMode.Dark, look.mode)
            assertEquals(old.key, look.theme(systemDark = !old.isLight).key)
            val other = if (old.isLight) look.dark else look.light
            assertEquals(old.key, if (old.isLight) DEFAULT_DARK else DEFAULT_LIGHT, other.key)
        }
    }

    @Test
    fun customAccentRepaintsOnlyTheAccent() {
        assertEquals(amoled, amoled.withAccent(null))
        val red = Color(0xFFFF0000)
        listOf(amoled, light).forEach { theme ->
            val custom = theme.withAccent(0xFFFF0000)
            assertEquals(red, custom.accent)
            assertEquals(lerp(theme.canvas, red, if (theme.isLight) 0.14f else 0.20f), custom.accentSoft)
            assertEquals(theme.copy(accent = red, accentSoft = custom.accentSoft), custom)
        }
    }

    @Test
    fun modeKeysRoundTrip() {
        ThemeMode.entries.forEach { assertEquals(it, ThemeMode.fromKey(it.key)) }
        assertEquals(null, ThemeMode.fromKey("bogus"))
    }

    @Test
    fun pickStoresBySlotAndShowsThePick() {
        val dark = Look(ThemeMode.Dark, amoled, light)
        assertEquals(Look(ThemeMode.Dark, nord, light), dark.pick(nord))
        assertEquals(Look(ThemeMode.Light, amoled, light), dark.pick(light))
        assertEquals(Look(ThemeMode.Dark, cyber, light), Look(ThemeMode.Light, amoled, light).pick(cyber))
        val system = Look(ThemeMode.System, amoled, light)
        assertEquals(Look(ThemeMode.System, cyber, light), system.pick(cyber))
        assertEquals(Look(ThemeMode.System, amoled, light), system.pick(light))
    }

    @Test
    fun onlyNightNoIsLight() {
        // Configuration.UI_MODE_NIGHT_YES, _NO and _UNDEFINED, inlined: Configuration is a stub on the JVM.
        assertTrue(isNight(0x20))
        assertFalse(isNight(0x10))
        assertTrue(isNight(0x00))
        assertFalse(isNight(0x10 or 0x01))
    }

    @Test
    fun defaultsHaveTheirLightness() {
        assertFalse(amoled.isLight)
        assertTrue(light.isLight)
        assertEquals(THEMES.size, THEMES.map { it.key }.toSet().size)
        assertEquals(DEFAULT_DARK, THEMES.first().key)
    }

    @Test
    fun amoledIsBlackWithReadableText() {
        assertEquals(Color.Black, amoled.canvas)
        listOf(amoled.card, amoled.raised).forEach { surface ->
            assertTrue(contrastRatio(amoled.text, surface) >= 4.5f)
            assertTrue(contrastRatio(amoled.muted, surface) >= 4.5f)
        }
        val hairline = amoled.outlineVariant.compositeOver(amoled.card)
        assertTrue(contrastRatio(hairline, amoled.card) >= 1.25f)
    }
}
