package io.github.thangvofastboy.ofa.remote

import androidx.core.content.edit
import android.content.Context
import android.content.res.Configuration
import androidx.activity.SystemBarStyle
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat

/** One dark look: a canvas, its cards, text, one accent, and role colors. */
data class DarkTheme(
    val key: String,
    val name: String,
    val canvas: Color,
    val card: Color,
    val raised: Color,
    val line: Color,
    val text: Color,
    val muted: Color,
    val accent: Color,
    val accentSoft: Color,
    val good: Color = Color(0xFF22C55E),
    val bad: Color = Color(0xFFEF4444),
    val warn: Color = Color(0xFFF59E0B),
    val isLight: Boolean = false,
) {
    /** Text on the accent: dark where the accent is light, so it stays readable. */
    val onAccent: Color get() = on(accent)

    /** White or the canvas, whichever contrasts more with `fill`. */
    fun on(fill: Color): Color {
        val shade = fill.luminance() + 0.05f
        val white = 1.05f / shade
        val dark = shade / (canvas.luminance() + 0.05f)
        return if (white >= dark) Color.White else canvas
    }

    val surfaceContainerLow: Color get() = lerp(canvas, card, 0.45f)
    val surfaceContainer: Color get() = card
    val surfaceContainerHigh: Color get() = raised
    val surfaceContainerHighest: Color get() = lerp(raised, text, 0.08f)
    val outlineVariant: Color get() = line.copy(alpha = 0.5f)
    val glow: Color get() = accent.copy(alpha = 0.22f)
}

val THEMES = listOf(
    // The default: pure black canvas, cards lifted a step, hairlines that still show on black.
    DarkTheme(
        DEFAULT_DARK, "AMOLED", Color(0xFF000000), Color(0xFF0E0E10), Color(0xFF18181B), Color(0xFF3F3F46),
        Color(0xFFF4F4F5), Color(0xFFA1A1AA), Color(0xFF60A5FA), Color(0xFF0F1E33),
        good = Color(0xFF34D399), bad = Color(0xFFF87171), warn = Color(0xFFFBBF24),
    ),
    // Sci-Fi Tactical HUD: deep space canvas, clean cyan accent, crisp hairline contrast.
    DarkTheme(
        "cyber", "Cyber Cyan", Color(0xFF050912), Color(0xFF0B1324), Color(0xFF12203A), Color(0xFF1E3A5F),
        Color(0xFFE6F4FF), Color(0xFF7FA1C3), Color(0xFF22D3EE), Color(0xFF0D2B3E),
        good = Color(0xFF10B981), bad = Color(0xFFF43F5E), warn = Color(0xFFF59E0B),
    ),
    DarkTheme(
        "matrix", "Tactical Emerald", Color(0xFF050D0A), Color(0xFF0A1812), Color(0xFF11261D), Color(0xFF1D4233),
        Color(0xFFE4F7EE), Color(0xFF7DA693), Color(0xFF34D399), Color(0xFF0D3125),
        good = Color(0xFF22C55E), bad = Color(0xFFF43F5E), warn = Color(0xFFFBBF24),
    ),
    DarkTheme(
        "amber", "Amber Ops", Color(0xFF0D0A06), Color(0xFF17120B), Color(0xFF231B11), Color(0xFF3E2F1C),
        Color(0xFFF9F2E7), Color(0xFFB39D82), Color(0xFFF59E0B), Color(0xFF38250B),
        good = Color(0xFF22C55E), bad = Color(0xFFEF4444), warn = Color(0xFFFBBF24),
    ),
    DarkTheme(
        DEFAULT_LIGHT, "Tactical Light", Color(0xFFF1F5F9), Color(0xFFFFFFFF), Color(0xFFE2E8F0), Color(0xFFCBD5E1),
        Color(0xFF0F172A), Color(0xFF475569), Color(0xFF0284C7), Color(0xFFE0F2FE),
        good = Color(0xFF16A34A), bad = Color(0xFFE11D48), warn = Color(0xFFD97706),
        isLight = true,
    ),
    // Classic themes preserved for existing users.
    DarkTheme(
        "navy", "Navy", Color(0xFF070D1C), Color(0xFF0D1830), Color(0xFF152443), Color(0xFF22355E),
        Color(0xFFE6EDF7), Color(0xFF8FA3C4), Color(0xFF4F7BE8), Color(0xFF1B2D5A),
    ),
    DarkTheme(
        "midnight", "Midnight", Color(0xFF0B0F17), Color(0xFF111827), Color(0xFF1A2232), Color(0xFF263042),
        Color(0xFFE5E7EB), Color(0xFF8B95A7), Color(0xFF6366F1), Color(0xFF272A5C),
    ),
    // OFA's own colors: the icon's slate and teal.
    DarkTheme(
        "ofa", "OFA", Color(0xFF0D121D), Color(0xFF111827), Color(0xFF192232), Color(0xFF243044),
        Color(0xFFF4F1E9), Color(0xFF8E98A8), Color(0xFF2DD4BF), Color(0xFF123F3B),
    ),
    DarkTheme(
        "nord", "Nord", Color(0xFF242933), Color(0xFF2E3440), Color(0xFF3B4252), Color(0xFF434C5E),
        Color(0xFFECEFF4), Color(0xFF9AA5B8), Color(0xFF88C0D0), Color(0xFF2F4A55),
        good = Color(0xFFA3BE8C), bad = Color(0xFFBF616A), warn = Color(0xFFEBCB8B),
    ),
    DarkTheme(
        "dracula", "Dracula", Color(0xFF1E1F29), Color(0xFF282A36), Color(0xFF343746), Color(0xFF44475A),
        Color(0xFFF8F8F2), Color(0xFF9A9FBF), Color(0xFFBD93F9), Color(0xFF3E3460),
        good = Color(0xFF50FA7B), bad = Color(0xFFFF5555), warn = Color(0xFFFFB86C),
    ),
    DarkTheme(
        "forest", "Forest", Color(0xFF0C1410), Color(0xFF111C16), Color(0xFF18261E), Color(0xFF23362B),
        Color(0xFFE3EDE6), Color(0xFF88A193), Color(0xFF4ADE80), Color(0xFF1A3A26),
    ),
)

const val DEFAULT_DARK = "amoled"
const val DEFAULT_LIGHT = "tactical-light"

/** Which of the two picks shows; the order is the settings row's order. */
enum class ThemeMode(val key: String) {
    System("system"),
    Dark("dark"),
    Light("light"),
    ;

    companion object {
        fun fromKey(raw: String?): ThemeMode? = entries.firstOrNull { it.key == raw }
    }
}

/** The mode with a remembered dark pick and light pick. */
data class Look(val mode: ThemeMode, val dark: DarkTheme, val light: DarkTheme) {
    fun theme(systemDark: Boolean): DarkTheme = when (mode) {
        ThemeMode.Dark -> dark
        ThemeMode.Light -> light
        ThemeMode.System -> if (systemDark) dark else light
    }

    /** Stores [next] as its lightness's pick; a fixed mode follows it so the pick shows. */
    fun pick(next: DarkTheme): Look {
        val slotted = if (next.isLight) copy(light = next) else copy(dark = next)
        return when (mode) {
            ThemeMode.System -> slotted
            else -> slotted.copy(mode = if (next.isLight) ThemeMode.Light else ThemeMode.Dark)
        }
    }
}

private fun slot(key: String?, light: Boolean): DarkTheme? = THEMES.firstOrNull { it.key == key && it.isLight == light }

private fun fallback(light: Boolean): DarkTheme = THEMES.first { it.key == if (light) DEFAULT_LIGHT else DEFAULT_DARK }

/**
 * The look saved in prefs. Before modes there was one `theme` key ([legacy]): it
 * sets the mode by its lightness and becomes that mode's pick, until the new keys exist.
 */
fun lookFrom(mode: String?, legacy: String?, dark: String?, light: String?): Look {
    val old = THEMES.firstOrNull { it.key == legacy }
    return Look(
        mode = ThemeMode.fromKey(mode) ?: if (old?.isLight == true) ThemeMode.Light else ThemeMode.Dark,
        dark = slot(dark, light = false) ?: old?.takeUnless { it.isLight } ?: fallback(light = false),
        light = slot(light, light = true) ?: old?.takeIf { it.isLight } ?: fallback(light = true),
    )
}

val DEFAULT_LOOK = lookFrom(null, null, null, null)

/** This theme with the user's own accent, if one is set, and a soft tint of it over the canvas. */
fun DarkTheme.withAccent(custom: Long?): DarkTheme {
    custom ?: return this
    val accent = Color(custom)
    return copy(accent = accent, accentSoft = lerp(canvas, accent, if (isLight) 0.14f else 0.20f))
}

/** Only an explicit "night no" is light, so an undefined mode keeps the dark default. */
fun isNight(uiMode: Int): Boolean = uiMode and Configuration.UI_MODE_NIGHT_MASK != Configuration.UI_MODE_NIGHT_NO

/**
 * The colors in use, read by every screen. Backed by snapshot state, so
 * picking a theme or the system switching dark mode repaints at once.
 */
object Palette {
    private var look by mutableStateOf(DEFAULT_LOOK)
    private var systemDark by mutableStateOf(true)
    val mode: ThemeMode get() = look.mode
    val darkPick: DarkTheme get() = look.dark
    val lightPick: DarkTheme get() = look.light
    val theme: DarkTheme get() = look.theme(systemDark).withAccent(UiPrefs.customAccent)
    val canvas get() = theme.canvas
    val card get() = theme.card
    val raised get() = theme.raised
    val line get() = theme.line
    val text get() = theme.text
    val muted get() = theme.muted
    val accent get() = theme.accent
    val accentSoft get() = theme.accentSoft
    val good get() = theme.good
    val bad get() = theme.bad
    val warn get() = theme.warn
    val surfaceContainerLow get() = theme.surfaceContainerLow
    val surfaceContainer get() = theme.surfaceContainer
    val surfaceContainerHigh get() = theme.surfaceContainerHigh
    val surfaceContainerHighest get() = theme.surfaceContainerHighest
    val outlineVariant get() = theme.outlineVariant

    private const val PREFS = "look"
    private const val LEGACY = "theme"
    private const val MODE = "mode"
    private const val DARK = "dark"
    private const val LIGHT = "light"

    fun load(context: Context) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        look = lookFrom(prefs.getString(MODE, null), prefs.getString(LEGACY, null), prefs.getString(DARK, null), prefs.getString(LIGHT, null))
    }

    /** Whether [theme] is its lightness's pick. */
    fun picked(theme: DarkTheme): Boolean = theme.key == (if (theme.isLight) look.light else look.dark).key

    fun setMode(context: Context, mode: ThemeMode) = save(context, look.copy(mode = mode))

    fun choose(context: Context, next: DarkTheme) = save(context, look.pick(next))

    /** Writes the defaults rather than removing keys, so the legacy key can't bring an old theme back. */
    fun reset(context: Context) = save(context, DEFAULT_LOOK)

    fun followSystem(configuration: Configuration) {
        systemDark = isNight(configuration.uiMode)
    }

    private fun save(context: Context, next: Look) {
        look = next
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit {
            putString(MODE, next.mode.key)
            putString(DARK, next.dark.key)
            putString(LIGHT, next.light.key)
        }
    }
}

/**
 * Transparent bars whose icons follow the app's theme rather than the system's.
 * enableEdgeToEdge keeps the style it was given and re-runs it on every
 * configuration change (rotation, fold, font scale), so a fixed dark style
 * turned the icons white again on a light theme; `auto` asks the lambda each
 * time. `auto` also lets the system keep its contrast scrim behind
 * three-button navigation on API 29+; gesture navigation shows none.
 * [OfaTheme] covers theme changes that come without a configuration change.
 */
fun followingBars(): SystemBarStyle =
    SystemBarStyle.auto(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT) { !Palette.theme.isLight }

val Hairline get() = BorderStroke(1.dp, Palette.outlineVariant)
val HudBorder get() = BorderStroke(1.dp, Palette.accent.copy(alpha = 0.26f))

@Composable
fun OfaTheme(content: @Composable () -> Unit) {
    val theme = Palette.theme
    val density = LocalDensity.current
    val scaled = Density(density.density, density.fontScale * UiPrefs.fontScale)
    val activity = LocalActivity.current
    // Bar icons follow the theme: dark icons on a light canvas, light on dark.
    LaunchedEffect(activity, theme.isLight) {
        val window = activity?.window ?: return@LaunchedEffect
        WindowCompat.getInsetsController(window, window.decorView).run {
            isAppearanceLightStatusBars = theme.isLight
            isAppearanceLightNavigationBars = theme.isLight
        }
    }
    val scheme = if (theme.isLight) {
        lightColorScheme(
            primary = theme.accent,
            onPrimary = theme.onAccent,
            primaryContainer = theme.accentSoft,
            onPrimaryContainer = theme.text,
            secondary = theme.accent,
            onSecondary = theme.onAccent,
            secondaryContainer = theme.accentSoft,
            onSecondaryContainer = theme.text,
            tertiary = theme.good,
            onTertiary = theme.on(theme.good),
            background = theme.canvas,
            onBackground = theme.text,
            surface = theme.canvas,
            onSurface = theme.text,
            surfaceVariant = theme.card,
            onSurfaceVariant = theme.muted,
            surfaceContainerLowest = theme.canvas,
            surfaceContainerLow = theme.surfaceContainerLow,
            surfaceContainer = theme.card,
            surfaceContainerHigh = theme.raised,
            surfaceContainerHighest = theme.surfaceContainerHighest,
            outline = theme.line,
            outlineVariant = theme.outlineVariant,
            error = theme.bad,
            errorContainer = lerp(theme.canvas, theme.bad, 0.14f),
            onError = theme.on(theme.bad),
        )
    } else {
        darkColorScheme(
            primary = theme.accent,
            onPrimary = theme.onAccent,
            primaryContainer = theme.accentSoft,
            onPrimaryContainer = theme.text,
            secondary = theme.accent,
            onSecondary = theme.onAccent,
            secondaryContainer = theme.accentSoft,
            onSecondaryContainer = theme.text,
            tertiary = theme.good,
            onTertiary = theme.on(theme.good),
            background = theme.canvas,
            onBackground = theme.text,
            surface = theme.canvas,
            onSurface = theme.text,
            surfaceVariant = theme.card,
            onSurfaceVariant = theme.muted,
            surfaceContainerLowest = theme.canvas,
            surfaceContainerLow = theme.surfaceContainerLow,
            surfaceContainer = theme.card,
            surfaceContainerHigh = theme.raised,
            surfaceContainerHighest = theme.surfaceContainerHighest,
            outline = theme.line,
            outlineVariant = theme.outlineVariant,
            error = theme.bad,
            errorContainer = lerp(theme.canvas, theme.bad, 0.22f),
            onError = theme.on(theme.bad),
        )
    }
    CompositionLocalProvider(LocalDensity provides scaled) {
        MaterialTheme(
            colorScheme = scheme,
            // Material 3 Expressive shapes: softer, highly tactile geometry throughout.
            shapes = Shapes(
                extraSmall = RoundedCornerShape(8.dp),
                small = RoundedCornerShape(12.dp),
                medium = RoundedCornerShape(18.dp),
                large = RoundedCornerShape(24.dp),
                extraLarge = RoundedCornerShape(32.dp),
            ),
            content = content,
        )
    }
}
