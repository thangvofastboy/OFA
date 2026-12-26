package io.github.thangvofastboy.ofa.remote

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.time.ZoneOffset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class TermSaveTest {
    @get:Rule val folder = TemporaryFolder()

    private val rule = "─".repeat(20)

    @Test
    fun copyIncludesTheLoadedHistoryAboveTheScreen() {
        val screen = listOf("now  ", rule, "> typed", rule, "")
        assertEquals("old\n\nnow", shownText(screen, hideInput = true, history = listOf("old   ", "")))
    }

    @Test
    fun copyOfAnEmptyScreenAndHistoryIsEmpty() {
        assertEquals("", shownText(listOf("  ", ""), hideInput = false, history = listOf("", " ")))
    }

    @Test
    fun aScrolledUpScreenIsReplacedByTheLastBottomOne() {
        val shown = listOf("older")
        val bottom = listOf("newest")
        assertEquals(bottom, bottomRows(shown, scrollOffset = 3, lastBottom = bottom))
        assertEquals(shown, bottomRows(shown, scrollOffset = 0, lastBottom = bottom))
        assertEquals(shown, bottomRows(shown, scrollOffset = 3, lastBottom = emptyList()))
    }

    @Test
    fun copyOfAScrolledUpPaneHasEveryLineExactlyOnce() {
        val cache = TermScrollCache()
        fun frame(revision: String, scrollOffset: Int, vararg lines: String) = Frame(
            lines.map { AnnotatedString(it) }, cols = 80, background = Color.Black, foreground = Color.White,
            revision = revision, scrollOffset = scrollOffset,
        )
        cache.recordLiveFrame("%1", frame("r1", 0, "a", "b", "c", "d", "e"))
        cache.recordLiveFrame("%1", frame("r2", 0, "c", "d", "e", "f", "g"))
        val scrolled = frame("r3", 2, "a", "b", "c", "d", "e")
        val state = cache.recordLiveFrame("%1", scrolled)

        val bottom = bottomRows(scrolled.lines, scrolled.scrollOffset, state.lastLiveTexts)
        val text = shownText(bottom, hideInput = false, history = state.historyRows.map { it.text })
        assertEquals(listOf("a", "b", "c", "d", "e", "f", "g"), text.split("\n"))
    }

    @Test
    fun clipKeepsTheNewestWholeLines() {
        assertEquals("aaa\nbbb", clipTail("aaa\nbbb", max = 7))
        assertEquals("bbb\nccc", clipTail("aaa\nbbb\nccc", max = 9))
        assertEquals("bbb\nccc", clipTail("aaa\nbbb\nccc", max = 7))
        assertEquals("cdef", clipTail("abcdef", max = 4))
        assertEquals("b", clipTail("a\uD83D\uDE00b", max = 2))
    }

    @Test
    fun savedNameCarriesTheStampAndExtension() {
        // 2026-11-20 03:04:05.006 UTC
        assertEquals("terminal-20261120-030405-006.txt", saveName("txt", 1_795_143_845_006L, ZoneOffset.UTC))
    }

    @Test
    fun savingCopiesThePreparedFileAndRemovesIt() {
        val staged = folder.newFile("pending").apply { writeText("xin chào\n") }
        val out = ByteArrayOutputStream()
        saveStaged(staged) { out }
        assertEquals("xin chào\n", out.toString("UTF-8"))
        assertFalse(staged.exists())
    }

    @Test
    fun savingFailsWhenThePickedFileCannotBeOpened() {
        val staged = folder.newFile("pending")
        assertThrows(IOException::class.java) { saveStaged(staged) { null } }
        assertFalse(staged.exists())
    }

    @Test
    fun savingFailsWhenNothingWasPrepared() {
        assertThrows(IOException::class.java) { saveStaged(folder.root.resolve("absent")) { ByteArrayOutputStream() } }
    }
}
