package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class KeysTest {
    @Test
    fun categorizedKeyTablesHaveUniqueIdsAndValidInputs() {
        val groups = listOf(NAVIGATION_EDIT_KEYS, FUNCTION_KEYS, CTRL_KEYS, SYMBOL_KEYS)
        groups.forEach { group ->
            assertEquals(group.size, group.map { it.id }.distinct().size)
            group.forEach { key ->
                assertTrue("Empty label for ${key.id}", key.label.isNotEmpty())
                when (val input = key.input) {
                    is Input.Key -> assertTrue(input.name.isNotBlank())
                    is Input.Ctrl -> assertTrue(input.letter in 'a'..'z')
                    is Input.Text -> {
                        assertTrue(input.text.isNotEmpty())
                        assertFalse(input.text.any { it.isISOControl() })
                    }
                }
            }
        }
    }

    @Test
    fun functionKeysCoverF1ThroughF12InOrder() {
        assertEquals(12, FUNCTION_KEYS.size)
        assertEquals((1..12).map { "F$it" }, FUNCTION_KEYS.map { it.label })
        assertEquals((1..12).map { Input.Key("f$it") }, FUNCTION_KEYS.map { it.input })
        assertTrue(NAVIGATION_EDIT_KEYS.any { it.input == Input.Key("insert") })
        assertTrue(NAVIGATION_EDIT_KEYS.any { it.input == Input.Key("left") })
        assertTrue(NAVIGATION_EDIT_KEYS.any { it.input == Input.Key("pageup") })
    }

    @Test
    fun builtInIdsStayUniqueAndMovedClampsIndices() {
        assertEquals(BUILT_IN.size, BUILT_IN.map { it.id }.distinct().size)
        val items = listOf("a", "b", "c")
        assertEquals(listOf("b", "c", "a"), items.moved(0, 99))
        assertEquals(listOf("c", "a", "b"), items.moved(2, -5))
        assertEquals(items, items.moved(9, 0))
    }

    @Test
    fun specialKeyTypographyAndArrowEmphasisMatchMobileReadability() {
        listOf("left", "up", "down", "right").forEach { id ->
            assertTrue("Expected $id to be emphasized", isEmphasizedSpecialKey(id))
        }
        assertFalse(isEmphasizedSpecialKey("esc"))
        assertFalse(isEmphasizedSpecialKey("f1"))
        assertEquals(20, specialKeyFontSp("←"))
        assertEquals(20, specialKeyFontSp("|"))
        assertEquals(16, specialKeyFontSp("Esc"))
        assertEquals(16, specialKeyFontSp("Ctrl+C"))
    }

    @Test
    fun compactStripTypographyIsSmallerThanSheetCaps() {
        assertEquals(16, compactStripKeyFontSp("←"))
        assertEquals(16, compactStripKeyFontSp("|"))
        assertEquals(14, compactStripKeyFontSp("Esc"))
        assertEquals(14, compactStripKeyFontSp("^C"))
        listOf("←", "|", "Esc", "^C").forEach { label ->
            assertTrue(
                "Expected compact strip font for $label to be smaller than sheet cap",
                compactStripKeyFontSp(label) < specialKeyFontSp(label),
            )
        }
    }
}
