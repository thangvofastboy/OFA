package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.core.content.edit

/** One stored view option: its key in the "look" file and how it maps onto [TermOptions]. */
internal class LookKey(
    val key: String,
    val get: (TermOptions) -> Boolean,
    val set: (TermOptions, Boolean) -> TermOptions,
)

/** The view options kept between launches. Freeze and Find are left out: a reopened app never starts frozen or searching. */
internal val LOOK_KEYS = listOf(
    LookKey("view_fit", { it.fit }) { o, v -> o.copy(fit = v) },
    LookKey("view_pane_only", { it.paneOnly }) { o, v -> o.copy(paneOnly = v) },
    LookKey("view_zen", { it.zen }) { o, v -> o.copy(zen = v) },
    LookKey("view_hide_input", { it.hideInput }) { o, v -> o.copy(hideInput = v) },
    LookKey("view_wrap", { it.wrap }) { o, v -> o.copy(wrap = v) },
    LookKey("view_nav_keys", { it.navKeys }) { o, v -> o.copy(navKeys = v) },
    LookKey("view_focus", { it.focus }) { o, v -> o.copy(focus = v) },
)

/** The defaults with every stored value applied; `read` gives null for a key not on disk. */
internal fun lookOf(read: (String) -> Boolean?): TermOptions =
    LOOK_KEYS.fold(TermOptions()) { options, look -> read(look.key)?.let { look.set(options, it) } ?: options }

/**
 * Each key with the value to store, or null to remove it because it equals the default, so a
 * default changed in a later release still reaches whoever never set that option.
 */
internal fun TermOptions.lookChanges(): List<Pair<String, Boolean?>> {
    val defaults = TermOptions()
    return LOOK_KEYS.map { look -> look.key to look.get(this).takeIf { it != look.get(defaults) } }
}

/** The terminal's view options, in the "look" file beside the zoom; nothing listens to it. */
object TermLook {
    private fun of(context: Context) = context.getSharedPreferences("look", Context.MODE_PRIVATE)

    fun load(context: Context): TermOptions {
        val prefs = of(context)
        return lookOf { key -> if (prefs.contains(key)) prefs.getBoolean(key, false) else null }
    }

    fun save(context: Context, options: TermOptions) = of(context).edit {
        options.lookChanges().forEach { (key, value) -> if (value == null) remove(key) else putBoolean(key, value) }
    }

    /** The Agents tab's filter and sort, two keys in the same file. */
    fun loadAgentList(context: Context): AgentListLook {
        val prefs = of(context)
        return agentListOf { key -> prefs.getString(key, null) }
    }

    fun saveAgentList(context: Context, look: AgentListLook) = of(context).edit {
        look.changes().forEach { (key, value) -> if (value == null) remove(key) else putString(key, value) }
    }

    /** The Agents tab's List or Grid view, in the same file. */
    fun loadAgentView(context: Context): AgentView = agentViewOf(of(context).getString(VIEW_KEY, null))

    fun saveAgentView(context: Context, view: AgentView) = of(context).edit {
        view.stored()?.let { putString(VIEW_KEY, it) } ?: remove(VIEW_KEY)
    }
}
