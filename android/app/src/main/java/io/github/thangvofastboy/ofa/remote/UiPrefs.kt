package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit

enum class UiDensity(val key: String, val cardPadDp: Int, val listGapDp: Int) {
    Compact("compact", 10, 6),
    Standard("standard", 14, 10),
    Spacious("spacious", 18, 14),
}

enum class StartDestination(val key: String) {
    CommandCenter("hub"),
    LastComputer("last"),
}

enum class OverviewCard(val key: String) {
    Summary("summary"),
    Progress("progress"),
    Reports("reports"),
    Health("health"),
    PullRequest("pr"),
    QuickActions("actions"),
    Usage("usage"),
    Profiles("profiles"),
    Details("details"),
    Stop("stop"),
}

val ACCENT_SWATCHES: List<Pair<String, Long>> = listOf(
    "Cyan" to 0xFF22D3EE,
    "Emerald" to 0xFF34D399,
    "Sky" to 0xFF38BDF8,
    "Indigo" to 0xFF818CF8,
    "Violet" to 0xFFA78BFA,
    "Amber" to 0xFFF59E0B,
    "Rose" to 0xFFF43F5E,
    "Mint" to 0xFF2DD4BF,
)

/** Moves [card] by [delta] (-1 up, +1 down), preserving every card once. */
fun moveCard(order: List<OverviewCard>, card: OverviewCard, delta: Int): List<OverviewCard> {
    val idx = order.indexOf(card)
    if (idx < 0) return order
    val next = (idx + delta).coerceIn(0, order.lastIndex)
    if (next == idx) return order
    val mutable = order.toMutableList()
    mutable.removeAt(idx)
    mutable.add(next, card)
    return mutable
}

/** Decodes comma-separated card keys into a complete list containing every [OverviewCard] once. */
fun decodeCardOrder(raw: String?): List<OverviewCard> {
    val byKey = OverviewCard.entries.associateBy { it.key }
    val seen = LinkedHashSet<OverviewCard>()
    raw?.split(',')?.forEach { token ->
        byKey[token.trim()]?.let { seen.add(it) }
    }
    OverviewCard.entries.forEach { seen.add(it) }
    return seen.toList()
}

/**
 * Direct on-device UI & layout customization persisted to `SharedPreferences("ui_studio")`.
 * Every property is Compose snapshot state so changes repaint the live app immediately.
 */
object UiPrefs {
    private const val PREFS = "ui_studio"
    private const val K_DENSITY = "density"
    private const val K_FONT_SCALE = "font_scale"
    private const val K_ACCENT = "custom_accent"
    private const val K_HUD_ACCENTS = "hud_accents"
    private const val K_SPARKLINES = "sparklines"
    private const val K_START = "start_dest"
    private const val K_ORDER = "card_order"
    private const val K_HIDDEN = "hidden_cards"

    var density by mutableStateOf(UiDensity.Standard)
        private set
    var fontScale by mutableFloatStateOf(1.0f)
        private set
    var customAccent by mutableStateOf<Long?>(null)
        private set
    var hudAccents by mutableStateOf(true)
        private set
    var showSparklines by mutableStateOf(true)
        private set
    var startDestination by mutableStateOf(StartDestination.CommandCenter)
        private set
    var cardOrder by mutableStateOf(OverviewCard.entries.toList())
        private set
    var hiddenCards by mutableStateOf<Set<OverviewCard>>(emptySet())
        private set

    private fun of(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun load(context: Context) {
        val prefs = of(context)
        val densityKey = prefs.getString(K_DENSITY, null)
        density = UiDensity.entries.firstOrNull { it.key == densityKey } ?: UiDensity.Standard
        fontScale = prefs.getFloat(K_FONT_SCALE, 1.0f).coerceIn(0.85f, 1.25f)
        customAccent = if (prefs.contains(K_ACCENT)) prefs.getLong(K_ACCENT, 0L).takeIf { it != 0L } else null
        hudAccents = prefs.getBoolean(K_HUD_ACCENTS, true)
        showSparklines = prefs.getBoolean(K_SPARKLINES, true)
        val startKey = prefs.getString(K_START, null)
        startDestination = StartDestination.entries.firstOrNull { it.key == startKey } ?: StartDestination.CommandCenter
        cardOrder = decodeCardOrder(prefs.getString(K_ORDER, null))
        val byKey = OverviewCard.entries.associateBy { it.key }
        hiddenCards = prefs.getStringSet(K_HIDDEN, null).orEmpty().mapNotNull { byKey[it] }.toSet()
    }

    fun setDensity(context: Context, value: UiDensity) {
        density = value
        of(context).edit { putString(K_DENSITY, value.key) }
    }

    fun setFontScale(context: Context, value: Float) {
        val clamped = value.coerceIn(0.85f, 1.25f)
        fontScale = clamped
        of(context).edit { putFloat(K_FONT_SCALE, clamped) }
    }

    fun setCustomAccent(context: Context, argb: Long?) {
        customAccent = argb
        of(context).edit {
            if (argb == null) remove(K_ACCENT) else putLong(K_ACCENT, argb)
        }
    }

    fun setHudAccents(context: Context, on: Boolean) {
        hudAccents = on
        of(context).edit { putBoolean(K_HUD_ACCENTS, on) }
    }

    fun setShowSparklines(context: Context, on: Boolean) {
        showSparklines = on
        of(context).edit { putBoolean(K_SPARKLINES, on) }
    }

    fun setStartDestination(context: Context, dest: StartDestination) {
        startDestination = dest
        of(context).edit { putString(K_START, dest.key) }
    }

    fun moveCardOrder(context: Context, card: OverviewCard, delta: Int) {
        val next = moveCard(cardOrder, card, delta)
        cardOrder = next
        of(context).edit { putString(K_ORDER, next.joinToString(",") { it.key }) }
    }

    fun toggleCard(context: Context, card: OverviewCard) {
        val next = if (card in hiddenCards) hiddenCards - card else hiddenCards + card
        hiddenCards = next
        of(context).edit { putStringSet(K_HIDDEN, next.map { it.key }.toSet()) }
    }

    fun resetDefaults(context: Context) {
        density = UiDensity.Standard
        fontScale = 1.0f
        customAccent = null
        hudAccents = true
        showSparklines = true
        startDestination = StartDestination.CommandCenter
        cardOrder = OverviewCard.entries.toList()
        hiddenCards = emptySet()
        of(context).edit { clear() }
        Palette.choose(context, THEMES.first())
    }
}
