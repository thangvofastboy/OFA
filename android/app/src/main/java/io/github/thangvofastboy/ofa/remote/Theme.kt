package io.github.thangvofastboy.ofa.remote

import androidx.core.content.edit
import android.content.Context
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp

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
    // Sci-Fi Tactical HUD default: deep space canvas, clean cyan accent, crisp hairline contrast.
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
        "tactical-light", "Tactical Light", Color(0xFFF1F5F9), Color(0xFFFFFFFF), Color(0xFFE2E8F0), Color(0xFFCBD5E1),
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
        "amoled", "AMOLED", Color(0xFF000000), Color(0xFF0A0A0A), Color(0xFF161616), Color(0xFF262626),
        Color(0xFFEDEDED), Color(0xFF8A8A8A), Color(0xFF60A5FA), Color(0xFF16263D),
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

/**
 * The colors in use, read by every screen. Backed by snapshot state, so
 * picking a theme repaints at once without restarting.
 */
object Palette {
    private var baseTheme by mutableStateOf(THEMES.first())
    val theme: DarkTheme
        get() {
            val base = baseTheme
            val custom = UiPrefs.customAccent ?: return base
            val accent = Color(custom)
            val soft = lerp(base.canvas, accent, if (base.isLight) 0.14f else 0.20f)
            return base.copy(accent = accent, accentSoft = soft)
        }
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
    private const val KEY = "theme"

    fun load(context: Context) {
        val key = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null)
        baseTheme = THEMES.firstOrNull { it.key == key } ?: THEMES.first()
    }

    fun choose(context: Context, next: DarkTheme) {
        baseTheme = next
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putString(KEY, next.key) }
    }
}

val Hairline get() = BorderStroke(1.dp, Palette.outlineVariant)
val HudBorder get() = BorderStroke(1.dp, Palette.accent.copy(alpha = 0.26f))

@Composable
fun OfaTheme(content: @Composable () -> Unit) {
    val theme = Palette.theme
    val density = LocalDensity.current
    val scaled = Density(density.density, density.fontScale * UiPrefs.fontScale)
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
            onTertiary = Color.White,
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
            onError = Color.White,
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
            onTertiary = Color.White,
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
            onError = Color.White,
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
