package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DraftsTest {
    @Test
    fun encodeAndDecodeRoundTripPreservesMultilineAndUnicode() {
        val now = 1_000_000L
        val entries = listOf(
            DraftEntry(draftKey("https://host-a:8443", "w1:p1"), "dòng 1\ndòng 2 | test 🚀", now - 1_000),
            DraftEntry(draftKey("https://host-b:8443", "w1:p2"), "run cargo test", now),
        )
        val decoded = decodeDrafts(encodeDrafts(entries), now)
        assertEquals(entries, decoded)
    }

    @Test
    fun expiredAndBlankDraftsAreDroppedAndLatestPerKeyWins() {
        val now = DRAFT_TTL_MS + 10_000L
        val entries = listOf(
            DraftEntry(draftKey("https://a", "p1"), "stale", 5_000L),
            DraftEntry(draftKey("https://a", "p2"), "first", now - 100),
            DraftEntry(draftKey("https://a", "p2"), "second", now - 50),
            DraftEntry(draftKey("https://a", "p3"), "   \n ", now),
        )
        val decoded = decodeDrafts(encodeDrafts(entries), now)
        assertEquals(1, decoded.size)
        assertEquals(draftKey("https://a", "p2"), decoded[0].key)
        assertEquals("second", decoded[0].text)
    }

    @Test
    fun enforcesMaxCountAndUtf8ByteLimit() {
        val now = 10_000L
        val bigText = "é".repeat(MAX_DRAFT_BYTES)
        val truncated = truncateUtf8(bigText)
        assertTrue(truncated.toByteArray(Charsets.UTF_8).size <= MAX_DRAFT_BYTES)
        assertTrue(truncated.isNotEmpty())

        val many = (1..(MAX_DRAFTS + 5)).map { idx ->
            DraftEntry(draftKey("https://a", "p$idx"), "text $idx", now + idx)
        }
        val decoded = decodeDrafts(encodeDrafts(many), now + 100)
        assertEquals(MAX_DRAFTS, decoded.size)
        assertEquals(draftKey("https://a", "p6"), decoded.first().key)
        assertEquals(draftKey("https://a", "p${MAX_DRAFTS + 5}"), decoded.last().key)
    }
}
