package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatToolsFilterTest {
    private val sample = listOf(
        ChatItem.User("Please inspect README.md"),
        ChatItem.Tool("read_file", "README.md", "done"),
        ChatItem.Tool("edit_file", "src/main.rs", "running"),
        ChatItem.Assistant("Updated the file."),
        ChatItem.Note("Context compacted"),
    )

    @Test
    fun hidesToolItemsByDefaultWhenShowToolsIsFalse() {
        val filtered = filterChatItems(sample, showTools = false, query = "")
        assertEquals(3, filtered.size)
        assertTrue(filtered.none { it is ChatItem.Tool })
    }

    @Test
    fun includesToolItemsWhenShowToolsIsTrue() {
        val filtered = filterChatItems(sample, showTools = true, query = "")
        assertEquals(5, filtered.size)
        assertEquals(2, filtered.count { it is ChatItem.Tool })
    }

    @Test
    fun appliesCaseInsensitiveSearchAfterToolFilter() {
        val hiddenHit = filterChatItems(sample, showTools = false, query = "edit_file")
        assertTrue(hiddenHit.isEmpty())

        val shownHit = filterChatItems(sample, showTools = true, query = "EDIT_FILE")
        assertEquals(1, shownHit.size)
        assertEquals("edit_file", (shownHit[0] as ChatItem.Tool).name)

        val userHit = filterChatItems(sample, showTools = false, query = "readme")
        assertEquals(1, userHit.size)
        assertTrue(userHit[0] is ChatItem.User)
    }
}
