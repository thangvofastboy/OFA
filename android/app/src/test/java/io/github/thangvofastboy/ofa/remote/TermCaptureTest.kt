package io.github.thangvofastboy.ofa.remote

import java.io.File
import java.time.ZoneOffset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class TermCaptureTest {
    @get:Rule val folder = TemporaryFolder()

    private val rule = "─".repeat(20)
    private val screen = listOf("output  ", rule, "> typed", rule, "")

    @Test
    fun textIsWhatTheScreenShowsWithoutTheHiddenInputBox() {
        assertEquals("output", shownText(screen, hideInput = true))
    }

    @Test
    fun textKeepsTheInputBoxWhenItIsShown() {
        assertEquals("output\n$rule\n> typed\n$rule", shownText(screen, hideInput = false))
    }

    @Test
    fun textTrimsRowEndsAndTrailingBlankRowsButKeepsInnerOnes() {
        assertEquals("a\n\nb", shownText(listOf("a   ", "", "b  ", "   ", ""), hideInput = false))
        assertEquals("", shownText(emptyList(), hideInput = true))
    }

    @Test
    fun nameIsStampedInTheGivenZoneAndMatchesTheCleanupPattern() {
        // 2026-11-20 03:04:05.006 UTC
        val at = 1_795_143_845_006L
        val name = captureName(at, ZoneOffset.UTC)
        assertEquals("terminal-20261120-030405-006.png", name)
        val file = folder.newFile(name)
        file.setLastModified(0)
        assertEquals(listOf(file), staleCaptures(listOf(file), now = CAPTURE_KEEP_MS + 1))
    }

    @Test
    fun sweepRemovesOnlyOldPicturesOfThisFeature() {
        val now = 10 * CAPTURE_KEEP_MS
        val dir = folder.newFolder("captures")
        fun file(name: String, modified: Long) = File(dir, name).apply { writeText("x"); setLastModified(modified) }
        val old = file("terminal-20260101-000000-000.png", now - CAPTURE_KEEP_MS - 1)
        val fresh = file("terminal-20260102-000000-000.png", now - 1)
        val foreign = file("notes.txt", 0)
        sweepCaptures(dir, now)
        assertFalse(old.exists())
        assertTrue(fresh.exists())
        assertTrue(foreign.exists())
    }

    @Test
    fun sweepOfAMissingDirectoryDoesNothing() {
        sweepCaptures(File(folder.root, "absent"), now = 1)
    }

    @Test
    fun fontFitsTheSideLimitAndStaysReadable() {
        val side = 2 * 12 + 1000
        // Wide: 1000 px across 100 columns at 0.6 per cell.
        assertEquals(1000 / (100 * CELL_WIDTH), captureFontPx(100, 10, side), 0.001f)
        // Few small rows: capped.
        assertEquals(28f, captureFontPx(20, 5), 0.001f)
        // Tall: 1000 px down 200 rows at 1.2 per row.
        assertEquals(1000 / (200 * 1.2f), captureFontPx(10, 200, side), 0.001f)
        // Degenerate sizes do not divide by zero.
        assertTrue(captureFontPx(0, 0) > 0f)
    }
}
