package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class DraftsTest {
    private val day = 24 * 60 * 60 * 1000L
    private val prefs = HashMap<String, String>()

    private fun drafts(origin: String = "https://a:7777") = Drafts(origin, { prefs.toMap() }) { changes ->
        changes.forEach { (key, value) -> if (value == null) prefs.remove(key) else prefs[key] = value }
    }

    @Test
    fun encodedDraftsDecodeAsTyped() {
        val draft = Draft("sửa test lỗi\n  rồi chạy lại ", 42)
        assertEquals(draft, decodeDraft(encodeDraft(draft), now = 42))
        val full = Draft("ă".repeat(DRAFTS_MAX_BYTES / 2), 0)
        assertEquals(full, decodeDraft(encodeDraft(full), now = 0))
    }

    @Test
    fun corruptBlankAndOversizeValuesAreNotDrafts() {
        assertNull(decodeDraft(null, 0))
        assertNull(decodeDraft(7, 0))
        assertNull(decodeDraft("", 0))
        assertNull(decodeDraft("soon run it", 0))
        assertNull(decodeDraft("5", 0))
        assertNull(decodeDraft("5    ", 0))
        assertNull(decodeDraft(encodeDraft(Draft("x".repeat(DRAFTS_MAX_BYTES + 1), 0)), 0))
        // Counted in UTF-8 bytes, not characters.
        assertNull(decodeDraft(encodeDraft(Draft("ă".repeat(DRAFTS_MAX_BYTES / 2 + 1), 0)), 0))
    }

    @Test
    fun draftsOlderThanSevenDaysAreGone() {
        val stored = encodeDraft(Draft("run it", 10 * day))
        assertEquals("run it", decodeDraft(stored, 17 * day)?.text)
        assertNull(decodeDraft(stored, 17 * day + 1))
        // A clock set back keeps it.
        assertEquals("run it", decodeDraft(stored, 0)?.text)
    }

    @Test
    fun evictionDropsDeadValuesAndKeepsTheNewest() {
        val stored = (1..DRAFTS_MAX_ITEMS + 3).associate { "o|p$it" to encodeDraft(Draft("t$it", it.toLong())) } +
            mapOf("o|bad" to "nonsense", "o|old" to encodeDraft(Draft("old", -2 * DRAFTS_MAX_AGE_MS)))
        val evicted = evictedDrafts(stored, now = 100).toSet()
        assertEquals(setOf("o|bad", "o|old", "o|p1", "o|p2", "o|p3"), evicted)
    }

    @Test
    fun storeKeepsOneDraftPerComputerAndPane() {
        val a = drafts("https://a:7777")
        val b = drafts("https://b:7777")
        a.save("p1", "run it", now = 1)
        a.save("p2", "other", now = 1)
        b.save("p1", "on b", now = 1)
        assertEquals("run it", a.load("p1", now = 2))
        assertEquals("other", a.load("p2", now = 2))
        assertEquals("on b", b.load("p1", now = 2))
        assertEquals(3, prefs.size)
        a.save("p1", "", now = 3)
        assertEquals("", a.load("p1", now = 3))
        assertEquals("on b", b.load("p1", now = 3))
    }

    @Test
    fun storeHoldsAtMostTheCapAndSkipsOversizeLines() {
        val store = drafts()
        (1..DRAFTS_MAX_ITEMS + 5).forEach { store.save("p$it", "t$it", now = it.toLong()) }
        assertTrue(prefs.size <= DRAFTS_MAX_ITEMS)
        assertEquals("", store.load("p1", now = 100))
        assertEquals("t${DRAFTS_MAX_ITEMS + 5}", store.load("p${DRAFTS_MAX_ITEMS + 5}", now = 100))
        // An oversize line is not kept, and the older draft stays.
        store.save("p9", "x".repeat(DRAFTS_MAX_BYTES + 1), now = 101)
        assertEquals("t9", store.load("p9", now = 101))
    }

    @Test
    fun aFailedSendKeepsTheDraft() = runBlocking {
        val store = drafts()
        store.save("p1", "run it")
        val failure = runCatching {
            store.send("p1", "run it") {
                // The line is cleared at once; that save must not forget the draft.
                store.save("p1", "")
                throw IOException("refused")
            }
        }.exceptionOrNull()
        assertTrue(failure is IOException)
        assertEquals("run it", store.load("p1"))
    }

    @Test
    fun aSentLineForgetsItsDraft() = runBlocking {
        val store = drafts()
        store.save("p1", "run it")
        store.send("p1", "run it") { store.save("p1", "") }
        assertEquals("", store.load("p1"))
        assertFalse(prefs.containsKey(draftKey("https://a:7777", "p1")))
        // Once sent, an emptied line forgets a draft again.
        store.save("p1", "next")
        store.save("p1", "")
        assertEquals("", store.load("p1"))
    }

    @Test
    fun textTypedDuringASendStays() = runBlocking {
        val store = drafts()
        store.save("p1", "run it")
        store.send("p1", "run it") { store.save("p1", "then this") }
        assertEquals("then this", store.load("p1"))
    }
}
