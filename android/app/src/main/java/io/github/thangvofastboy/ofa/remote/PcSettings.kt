package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

private const val MAX_CONFIG_KEY = 256
private const val MAX_CONFIG_VALUE = 512

private val SAFE_TOP_LEVEL_KEYS = setOf(
    "colorful_icons",
    "contrast",
    "corner_radius",
    "focus_follows_mouse",
    "hide_menu_bar",
    "interface",
    "keep_selection_after_copy",
    "language",
    "layout",
    "show_agent_branches",
    "show_agent_session_titles",
    "show_agents",
    "show_device_icons",
    "show_listening_ports",
    "show_repository_icons",
    "show_sidebar_search",
    "show_sub_agents",
    "show_sub_agents_all",
    "show_sub_agents_expanded",
    "show_system_load",
    "sidebar_layout",
    "sidebar_style",
    "smooth_scroll",
    "theme",
)

private val SAFE_CONFIG_SECTIONS = setOf(
    "bell",
    "colors",
    "layout",
    "notifications",
    "orchestrator",
    "panes",
    "power",
    "right_bar",
    "sidebar",
    "sound",
    "status_bar",
    "tabs",
    "terminal",
    "terminal_padding",
    "theme_schedule",
    "ui",
    "zen",
)

internal val COLOR_PARTS = listOf(
    "accent",
    "background",
    "surface",
    "active",
    "sidebar",
    "foreground",
    "muted",
    "danger",
    "warning",
    "cursor",
)

private val HEX_COLOR = Regex("^#?[0-9a-fA-F]{6}$")

/** Strict positive allow-list matching Rust's `control::remote_class::is_remote_writable_config_key`. */
internal fun isSafeRemoteConfigKey(key: String): Boolean {
    if (key.isEmpty() || key.length > MAX_CONFIG_KEY) return false
    val parts = key.split('.')
    if (parts.any { part -> part.isEmpty() || !part.all { it.isLetterOrDigit() && it.code < 128 || it == '_' || it == '-' } }) {
        return false
    }
    return if (parts.size == 1) {
        parts[0] in SAFE_TOP_LEVEL_KEYS
    } else {
        parts[0] in SAFE_CONFIG_SECTIONS
    }
}

internal fun isValidHexColor(text: String): Boolean = HEX_COLOR.matches(text.trim())

private fun cleanSettingText(text: String, maxLen: Int): String? {
    if (text.any { it.isISOControl() }) return null
    val trimmed = text.trim()
    if (trimmed.isEmpty() || trimmed.length > maxLen) return null
    return trimmed
}

internal fun configGetArgs(key: String): List<String>? {
    val clean = cleanSettingText(key, MAX_CONFIG_KEY) ?: return null
    if (!isSafeRemoteConfigKey(clean)) return null
    return listOf("config", "get", clean)
}

internal fun configSetArgs(key: String, value: String): List<String>? {
    val cleanKey = cleanSettingText(key, MAX_CONFIG_KEY) ?: return null
    val cleanValue = cleanSettingText(value, MAX_CONFIG_VALUE) ?: return null
    if (!isSafeRemoteConfigKey(cleanKey)) return null
    return listOf("config", "set", cleanKey, cleanValue)
}

internal fun configUnsetArgs(key: String): List<String>? {
    val cleanKey = cleanSettingText(key, MAX_CONFIG_KEY) ?: return null
    if (!isSafeRemoteConfigKey(cleanKey)) return null
    return listOf("config", "unset", cleanKey)
}

internal fun colorSetArgs(part: String, hex: String, shade: String? = null): List<String>? {
    if (part !in COLOR_PARTS || !isValidHexColor(hex)) return null
    val normalized = hex.trim().let { if (it.startsWith('#')) it.lowercase() else "#${it.lowercase()}" }
    val key = when (shade) {
        null -> "colors.$part"
        "light", "dark" -> "colors.$shade.$part"
        else -> return null
    }
    return listOf("config", "set", key, normalized)
}

internal fun colorUnsetArgs(part: String, shade: String? = null): List<String>? {
    if (part !in COLOR_PARTS) return null
    val key = when (shade) {
        null -> "colors.$part"
        "light", "dark" -> "colors.$shade.$part"
        else -> return null
    }
    return listOf("config", "unset", key)
}

internal fun themeSetArgs(name: String): List<String>? =
    cleanSettingText(name, MAX_CONFIG_KEY)?.let { listOf("theme", "set", it) }

internal fun fontSetArgs(name: String): List<String>? =
    cleanSettingText(name, MAX_CONFIG_KEY)?.let { listOf("font", "set", it) }

internal fun fontResetArgs(): List<String> = listOf("font", "reset")

data class ThemesView(val current: String, val themes: List<String>)
data class BindingRow(val name: String, val label: String, val keys: List<String>)
data class CustomKeyRow(val label: String, val keys: String, val reach: String)
data class KeybindsView(val bindings: List<BindingRow>, val custom: List<CustomKeyRow>)
data class IntegrationRow(val id: String, val label: String, val status: String)

internal fun parseThemes(json: JSONObject): ThemesView {
    val arr = json.optJSONArray("themes")
    val list = buildList {
        if (arr != null) {
            for (i in 0 until arr.length()) {
                arr.optString(i).takeIf { it.isNotBlank() }?.let(this::add)
            }
        }
    }
    return ThemesView(current = json.optString("current", ""), themes = list)
}

internal fun parseFonts(list: JSONArray): List<String> = buildList {
    for (i in 0 until list.length()) {
        list.optString(i).takeIf { it.isNotBlank() }?.let(this::add)
    }
}

internal fun parseKeybinds(json: JSONObject): KeybindsView {
    val bindingsArr = json.optJSONArray("bindings")
    val bindings = buildList {
        if (bindingsArr != null) {
            for (i in 0 until bindingsArr.length()) {
                val obj = bindingsArr.optJSONObject(i) ?: continue
                val keysArr = obj.optJSONArray("keys")
                val keys = buildList {
                    if (keysArr != null) {
                        for (j in 0 until keysArr.length()) {
                            keysArr.optString(j).takeIf { it.isNotBlank() }?.let(this::add)
                        }
                    }
                }
                add(BindingRow(obj.optString("name"), obj.optString("label"), keys))
            }
        }
    }
    val customArr = json.optJSONArray("custom")
    val custom = buildList {
        if (customArr != null) {
            for (i in 0 until customArr.length()) {
                val obj = customArr.optJSONObject(i) ?: continue
                add(CustomKeyRow(obj.optString("label"), obj.optString("keys"), obj.optString("reach")))
            }
        }
    }
    return KeybindsView(bindings, custom)
}

internal fun parseIntegrations(list: JSONArray): List<IntegrationRow> = buildList {
    for (i in 0 until list.length()) {
        val obj = list.optJSONObject(i) ?: continue
        val id = obj.optString("id").takeIf { it.isNotBlank() } ?: continue
        add(IntegrationRow(id, obj.optString("label", id), obj.optString("status", "")))
    }
}

private enum class PcSettingsTab { Theme, Display, Keybinds, Integrations }

/** Non-secret PC settings: themes, custom colors, fonts, allow-listed config keys, keybinds and integrations. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PcSettingsScreen(
    api: Api,
    secret: String?,
    say: (String) -> Unit,
    onClose: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable { mutableStateOf(PcSettingsTab.Theme) }
    var refreshTick by remember { mutableIntStateOf(0) }
    var busy by remember { mutableStateOf(false) }
    var themes by remember { mutableStateOf<ThemesView?>(null) }
    var fonts by remember { mutableStateOf<List<String>>(emptyList()) }
    var keybinds by remember { mutableStateOf<KeybindsView?>(null) }
    var integrations by remember { mutableStateOf<List<IntegrationRow>>(emptyList()) }
    var colorPart by rememberSaveable { mutableStateOf("accent") }
    var colorShade by rememberSaveable { mutableStateOf<String?>(null) }
    var colorHex by rememberSaveable { mutableStateOf("#3b82f6") }
    var customKey by rememberSaveable { mutableStateOf("terminal.size") }
    var customValue by rememberSaveable { mutableStateOf("14") }
    var fontFilter by rememberSaveable { mutableStateOf("") }
    var loading by remember { mutableStateOf(true) }
    var loadNote by remember { mutableStateOf<String?>(null) }
    val appliedText = stringResource(R.string.pc_settings_applied)

    fun send(words: List<String>, refreshAfter: Boolean = false) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                when (val reply = runControl(api, words, secret)) {
                    is Relayed.Ran -> {
                        say(appliedText)
                        if (refreshAfter) refreshTick++
                    }
                    else -> relayedNote(reply)?.let(say)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                error.message?.let(say)
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(tab, refreshTick) {
        loading = true
        loadNote = null
        suspend fun load(words: List<String>): Relayed.Ran? {
            val reply = runControl(api, words, secret)
            if (reply !is Relayed.Ran) relayedNote(reply)?.let { loadNote = it }
            return reply as? Relayed.Ran
        }
        try {
            when (tab) {
                PcSettingsTab.Theme -> {
                    val r = load(listOf("theme", "list"))
                    if (r != null) themes = parseThemes(r.output)
                }
                PcSettingsTab.Display -> {
                    val r = load(listOf("font", "list"))
                    if (r != null) r.list?.let { fonts = parseFonts(it) }
                }
                PcSettingsTab.Keybinds -> {
                    val r = load(listOf("keybinds", "list"))
                    if (r != null) keybinds = parseKeybinds(r.output)
                }
                PcSettingsTab.Integrations -> {
                    val r = load(listOf("integrations", "list"))
                    if (r != null) r.list?.let { integrations = parseIntegrations(it) }
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            loadNote = error.message
            error.message?.let(say)
        } finally {
            loading = false
        }
    }

    BackHandler(onBack = onClose)
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onClose) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.back))
            }
            Text(
                stringResource(R.string.pc_settings_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = { refreshTick++ }) {
                Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh))
            }
        }

        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf(
                PcSettingsTab.Theme to R.string.pc_settings_tab_theme,
                PcSettingsTab.Display to R.string.pc_settings_tab_display,
                PcSettingsTab.Keybinds to R.string.pc_settings_tab_keybinds,
                PcSettingsTab.Integrations to R.string.pc_settings_tab_integrations,
            ).forEach { (item, label) ->
                GlassChip(stringResource(label), { tab = item }, selected = tab == item)
            }
        }

        LoadStatus(loading, loadNote)

        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (tab) {
                PcSettingsTab.Theme -> {
                    item {
                        SettingsCard(stringResource(R.string.pc_settings_custom_colors)) {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                listOf(null to R.string.pc_settings_shade_base, "light" to R.string.pc_settings_shade_light, "dark" to R.string.pc_settings_shade_dark).forEach { (shade, label) ->
                                    GlassChip(stringResource(label), { colorShade = shade }, selected = colorShade == shade)
                                }
                            }
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                COLOR_PARTS.forEach { part ->
                                    GlassChip(part, { colorPart = part }, selected = colorPart == part)
                                }
                            }
                            OutlinedTextField(
                                value = colorHex,
                                onValueChange = { colorHex = it },
                                label = { Text(stringResource(R.string.pc_settings_hex_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(
                                    onClick = { colorSetArgs(colorPart, colorHex, colorShade)?.let { send(it) } },
                                    enabled = !busy && colorSetArgs(colorPart, colorHex, colorShade) != null,
                                ) { Text(stringResource(R.string.save)) }
                                OutlinedButton(
                                    onClick = { colorUnsetArgs(colorPart, colorShade)?.let { send(it) } },
                                    enabled = !busy,
                                ) { Text(stringResource(R.string.pc_settings_reset)) }
                            }
                        }
                    }
                    item {
                        SettingsCard(stringResource(R.string.theme)) {
                            val current = themes?.current.orEmpty()
                            val list = themes?.themes.orEmpty()
                            if (list.isEmpty()) {
                                Text(emptyListText(loading), color = Palette.muted)
                            } else {
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    list.forEach { name ->
                                        GlassChip(
                                            name,
                                            { themeSetArgs(name)?.let { send(it, refreshAfter = true) } },
                                            selected = name == current,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
                PcSettingsTab.Display -> {
                    item {
                        SettingsCard(stringResource(R.string.pc_settings_safe_config)) {
                            Text(stringResource(R.string.pc_settings_safe_config_note), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            OutlinedTextField(
                                value = customKey,
                                onValueChange = { customKey = it },
                                label = { Text(stringResource(R.string.pc_settings_key_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                value = customValue,
                                onValueChange = { customValue = it },
                                label = { Text(stringResource(R.string.pc_settings_value_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(
                                    onClick = { configSetArgs(customKey, customValue)?.let { send(it) } },
                                    enabled = !busy && configSetArgs(customKey, customValue) != null,
                                ) { Text(stringResource(R.string.save)) }
                                OutlinedButton(
                                    onClick = { configUnsetArgs(customKey)?.let { send(it) } },
                                    enabled = !busy && configUnsetArgs(customKey) != null,
                                ) { Text(stringResource(R.string.pc_settings_reset)) }
                            }
                        }
                    }
                    item {
                        SettingsCard(stringResource(R.string.pc_settings_font)) {
                            OutlinedTextField(
                                value = fontFilter,
                                onValueChange = { fontFilter = it },
                                label = { Text(stringResource(R.string.pc_settings_font_filter_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedButton(onClick = { send(fontResetArgs()) }, enabled = !busy) {
                                Text(stringResource(R.string.pc_settings_reset))
                            }
                            val shown = fonts.filter { fontFilter.isBlank() || it.contains(fontFilter, ignoreCase = true) }.take(40)
                            if (shown.isEmpty()) {
                                Text(emptyListText(loading), color = Palette.muted)
                            } else {
                                shown.forEach { family ->
                                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                        Text(family, modifier = Modifier.weight(1f))
                                        TextButton(
                                            onClick = { fontSetArgs(family)?.let { send(it) } },
                                            enabled = !busy,
                                        ) { Text(stringResource(R.string.devices_select)) }
                                    }
                                }
                            }
                        }
                    }
                }
                PcSettingsTab.Keybinds -> {
                    item {
                        OutlinedButton(onClick = { send(listOf("keybinds", "check")) }, enabled = !busy) {
                            Text(stringResource(R.string.pc_settings_check_keybinds))
                        }
                    }
                    val view = keybinds
                    if (view == null || (view.bindings.isEmpty() && view.custom.isEmpty())) {
                        item {
                            SettingsCard(stringResource(R.string.pc_settings_tab_keybinds)) {
                                Text(emptyListText(loading), color = Palette.muted)
                            }
                        }
                    } else {
                        items(withUniqueKeys(view.bindings) { "b_${it.name}" }, key = { it.first }) { (_, row) ->
                            SettingsCard(row.label.ifBlank { row.name }) {
                                Text(
                                    row.keys.joinToString(", "),
                                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                                    color = Palette.muted,
                                )
                            }
                        }
                        items(withUniqueKeys(view.custom) { "c_${it.label}_${it.keys}" }, key = { it.first }) { (_, row) ->
                            SettingsCard(row.label) {
                                Text("${row.keys} · ${row.reach}", style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            }
                        }
                    }
                }
                PcSettingsTab.Integrations -> {
                    item {
                        SettingsCard(stringResource(R.string.pc_settings_tab_integrations)) {
                            Text(stringResource(R.string.pc_settings_integrations_note), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                            OutlinedButton(onClick = { send(listOf("integrations", "install-skill")) }, enabled = !busy) {
                                Text(stringResource(R.string.pc_settings_install_skill))
                            }
                        }
                    }
                    items(withUniqueKeys(integrations) { "i_${it.id}" }, key = { it.first }) { (_, row) ->
                        SettingsCard(row.label) {
                            Text("${row.id} · ${row.status}", style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                    }
                }
            }
            item { Spacer(Modifier.size(64.dp)) }
        }
    }
}

@Composable
private fun SettingsCard(title: String, content: @Composable () -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = Palette.raised,
        shape = RoundedCornerShape(14.dp),
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = Palette.text)
            content()
        }
    }
}
