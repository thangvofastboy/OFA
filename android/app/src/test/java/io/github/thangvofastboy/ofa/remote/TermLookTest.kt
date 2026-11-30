package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TermLookTest {
    private fun stored(options: TermOptions): Map<String, Boolean> =
        options.lookChanges().mapNotNull { (key, value) -> value?.let { key to it } }.toMap()

    private fun roundTrip(options: TermOptions): TermOptions = stored(options).let { disk -> lookOf { disk[it] } }

    @Test
    fun keysAreTheSevenPersistedFields() {
        val keys = LOOK_KEYS.map { it.key }
        assertEquals(keys.size, keys.toSet().size)
        assertEquals(
            setOf("view_fit", "view_pane_only", "view_zen", "view_hide_input", "view_wrap", "view_nav_keys", "view_focus"),
            keys.toSet(),
        )
    }

    @Test
    fun everyOptionIsStoredOrDeliberatelyLeftOut() {
        // A new TermOptions field fails here until it joins LOOK_KEYS or the transient list.
        val fields = TermOptions::class.java.declaredFields.filterNot { java.lang.reflect.Modifier.isStatic(it.modifiers) }
        val stored = setOf("fit", "paneOnly", "zen", "hideInput", "wrap", "navKeys", "focus")
        assertEquals(LOOK_KEYS.size, stored.size)
        assertEquals(stored + setOf("freeze", "find"), fields.map { it.name }.toSet())
    }

    @Test
    fun eachFieldFlippedAloneSurvivesAndNothingElseMoves() {
        val base = TermOptions()
        val flips = listOf<(TermOptions) -> TermOptions>(
            { it.copy(fit = !it.fit) },
            { it.copy(paneOnly = !it.paneOnly) },
            { it.copy(zen = !it.zen) },
            { it.copy(hideInput = !it.hideInput) },
            { it.copy(wrap = !it.wrap) },
            { it.copy(navKeys = !it.navKeys) },
            { it.copy(focus = !it.focus) },
        )
        assertEquals(LOOK_KEYS.size, flips.size)
        flips.forEach { flip ->
            val changed = flip(base)
            assertEquals(changed, roundTrip(changed))
            assertEquals(1, stored(changed).size)
        }
    }

    @Test
    fun freezeAndFindAreNeverStored() {
        val options = TermOptions(freeze = true, find = true)
        assertTrue(stored(options).isEmpty())
        val back = roundTrip(options)
        assertFalse(back.freeze)
        assertFalse(back.find)
    }

    @Test
    fun defaultsRemoveEveryKey() {
        val changes = TermOptions().lookChanges()
        assertEquals(LOOK_KEYS.size, changes.size)
        assertTrue(changes.all { it.second == null })
    }

    @Test
    fun emptyReadGivesDefaults() {
        assertEquals(TermOptions(), lookOf { null })
    }
}
