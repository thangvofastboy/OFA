package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import org.junit.Assert.assertEquals
import org.junit.Test

class FindCountTest {
    private val rule = "─".repeat(20)
    private val lines = listOf("foo one", "two", rule, "> foo typed", rule, "Foo foo")
    private val frame = Frame(lines.map { AnnotatedString(it) }, 80, Color.Black, Color.White, "r1")
    private val history = listOf("old foo", "nothing", "FOO and foo").map { AnnotatedString(it) }

    /** The single count the find bar showed before it was split. */
    private fun combined(frame: Frame?, hideInput: Boolean, query: String): Int {
        if (query.isEmpty()) return 0
        val live = frame?.let { displayed ->
            val hidden = if (hideInput) inputBox(displayed.lines) else null
            keptRows(displayed.rows.size, hidden).sumOf { findAll(displayed.lines[it], query).size }
        } ?: 0
        return live + history.sumOf { findAll(it.text, query).size }
    }

    @Test
    fun splitCountsAddUpToTheCombinedCount() {
        for (hideInput in listOf(false, true)) {
            for (query in listOf("", "foo", "zzz")) {
                for (shown in listOf(frame, null)) {
                    assertEquals(
                        "hideInput=$hideInput query=$query frame=${shown != null}",
                        combined(shown, hideInput, query),
                        historyMatches(history, query) + liveMatches(shown, hideInput, query),
                    )
                }
            }
        }
    }

    @Test
    fun hiddenInputBoxIsNotCounted() {
        assertEquals(4, liveMatches(frame, hideInput = false, query = "foo"))
        assertEquals(3, liveMatches(frame, hideInput = true, query = "foo"))
        assertEquals(3, historyMatches(history, "foo"))
    }
}
