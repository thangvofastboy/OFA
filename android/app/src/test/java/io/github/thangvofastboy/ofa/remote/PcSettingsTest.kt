package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PcSettingsTest {
    @Test
    fun enforcesStrictSafeConfigAllowList() {
        assertTrue(isSafeRemoteConfigKey("theme"))
        assertTrue(isSafeRemoteConfigKey("terminal.size"))
        assertTrue(isSafeRemoteConfigKey("colors.accent"))
        assertTrue(isSafeRemoteConfigKey("colors.dark.background"))
        assertTrue(isSafeRemoteConfigKey("status_bar.show"))
        assertTrue(isSafeRemoteConfigKey("notifications.enabled"))

        assertFalse(isSafeRemoteConfigKey(""))
        assertFalse(isSafeRemoteConfigKey("remote.enabled"))
        assertFalse(isSafeRemoteConfigKey("remote.terminal_secret"))
        assertFalse(isSafeRemoteConfigKey("remote.allow_remote_confirm"))
        assertFalse(isSafeRemoteConfigKey("updates.herdr"))
        assertFalse(isSafeRemoteConfigKey("features.mcp"))
        assertFalse(isSafeRemoteConfigKey("linear.api_key"))
        assertFalse(isSafeRemoteConfigKey("discord.token"))
        assertFalse(isSafeRemoteConfigKey("grafana.token"))
        assertFalse(isSafeRemoteConfigKey("github.token"))
        assertFalse(isSafeRemoteConfigKey("databases.prod"))
        assertFalse(isSafeRemoteConfigKey("cleanup.auto"))
        assertFalse(isSafeRemoteConfigKey("editor_command"))
        assertFalse(isSafeRemoteConfigKey("unknown.key"))
        assertFalse(isSafeRemoteConfigKey("terminal..size"))
    }

    @Test
    fun buildsConfigColorThemeAndFontArgs() {
        assertTrue(isValidHexColor("#3b82f6"))
        assertTrue(isValidHexColor("aabbcc"))
        assertFalse(isValidHexColor("#fff"))
        assertFalse(isValidHexColor("#zzzzzz"))

        assertEquals(listOf("config", "set", "colors.accent", "#3b82f6"), colorSetArgs("accent", "3B82F6"))
        assertEquals(listOf("config", "set", "colors.dark.background", "#111111"), colorSetArgs("background", "#111111", "dark"))
        assertEquals(listOf("config", "unset", "colors.light.surface"), colorUnsetArgs("surface", "light"))
        assertNull(colorSetArgs("unknown", "#111111"))
        assertNull(colorSetArgs("accent", "#111111", "sepia"))

        assertEquals(listOf("config", "set", "terminal.size", "14"), configSetArgs("terminal.size", "14"))
        assertNull(configSetArgs("remote.enabled", "true"))
        assertNull(configUnsetArgs("updates.herdr"))
        assertEquals(listOf("theme", "set", "nord"), themeSetArgs(" nord "))
        assertEquals(listOf("font", "set", "JetBrains Mono"), fontSetArgs("JetBrains Mono"))
        assertEquals(listOf("font", "reset"), fontResetArgs())
    }

    @Test
    fun parsesThemesFontsKeybindsAndIntegrations() {
        val themes = parseThemes(JSONObject("""{"current":"nord","themes":["nord","light"]}"""))
        assertEquals("nord", themes.current)
        assertEquals(listOf("nord", "light"), themes.themes)

        val fonts = parseFonts(JSONArray("""["JetBrains Mono","Inter"]"""))
        assertEquals(listOf("JetBrains Mono", "Inter"), fonts)

        val kb = parseKeybinds(
            JSONObject(
                """{"bindings":[{"name":"quit","label":"Quit","keys":["Ctrl+Q"]}],
                    "custom":[{"label":"Deploy","keys":"Ctrl+D","reach":"runs"}]}""",
            ),
        )
        assertEquals(1, kb.bindings.size)
        assertEquals("runs", kb.custom[0].reach)

        val ints = parseIntegrations(
            JSONArray("""[{"id":"skill","label":"Agent skill","status":"current"}]"""),
        )
        assertEquals(1, ints.size)
        assertEquals("current", ints[0].status)
    }
}
