package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NoticeDedupeTest {
    private val origin = "http://10.0.0.1:8787"

    private fun notice(
        kind: NoticeKind,
        paneId: String? = "p1",
        title: String? = "Approve plan?",
        detail: String? = "Run cargo check",
        id: Int = 100,
    ) = Notice(
        id = id,
        kind = kind,
        origin = origin,
        group = groupOf(origin),
        computer = null,
        title = title,
        detail = detail,
        proposalId = null,
        paneId = paneId,
        fingerprint = null,
        actions = emptyList(),
        authRequired = false,
    )

    @Test
    fun deduplicatesIdenticalContentAcrossBlockedAndEventWithNormalizationAndCooldown() {
        val state = NoticeDedupeState()
        val now = 1_000_000L

        val blocked = notice(NoticeKind.BLOCKED, title = "Approve plan?", detail = "Run   cargo check")
        val sameAsEvent = notice(NoticeKind.EVENT, title = "  approve plan? ", detail = "run cargo   check", id = 200)
        val differentContent = notice(NoticeKind.EVENT, title = "Tests finished", detail = "All green", id = 201)

        assertTrue(state.tryRecordPost(blocked, now))
        assertFalse("Equivalent text across BLOCKED and EVENT must suppress", state.tryRecordPost(sameAsEvent, now + 10_000L))
        assertTrue("Distinct content posts immediately", state.tryRecordPost(differentContent, now + 10_000L))

        // After cooldown elapses, the same text may post again.
        assertTrue(state.tryRecordPost(sameAsEvent, now + NOTICE_CONTENT_COOLDOWN_MS + 1L))
    }

    @Test
    fun claimsSeedsAndReconcilesBlockedPanesAcrossForegroundAndBackground() {
        val state = NoticeDedupeState()
        state.seedBlocked(origin, setOf("p1" to 4L))
        assertFalse("Seeded blocked pane does not re-notify", state.tryClaimBlocked(origin, "p1", 4L))
        assertTrue("New stateSeq triggers fresh notification", state.tryClaimBlocked(origin, "p1", 5L))
        assertFalse("Same stateSeq cannot be claimed twice", state.tryClaimBlocked(origin, "p1", 5L))

        // Once pane resumes (no longer in activeBlocked), claim clears so blocking again at seq 5 alerts.
        state.reconcileBlocked(origin, emptySet())
        assertTrue(state.tryClaimBlocked(origin, "p1", 5L))
    }

    @Test
    fun encodesDecodesAndPrunesExpiredEntriesWithinBounds() {
        val state = NoticeDedupeState()
        val base = 5_000_000L
        state.setLastEventId(origin, 42L)
        state.tryRecordPost(notice(NoticeKind.EVENT, title = "Expired", detail = "Old"), base - NOTICE_CONTENT_COOLDOWN_MS - 1_000L)
        for (i in 0 until MAX_RECENT_NOTICES + 15) {
            state.tryRecordPost(notice(NoticeKind.EVENT, paneId = "p-$i", title = "Msg $i", detail = null, id = i), base + i)
        }

        val decoded = NoticeDedupeState.decode(state.encode(base + 200L), base + 200L)
        assertEquals(42L, decoded.lastEventId(origin))
        assertEquals(MAX_RECENT_NOTICES, decoded.recentContent.size)
        // Fresh msg within cooldown stays suppressed after reload.
        val lastIdx = MAX_RECENT_NOTICES + 14
        assertFalse(
            decoded.tryRecordPost(
                notice(NoticeKind.EVENT, paneId = "p-$lastIdx", title = "Msg $lastIdx", detail = null, id = lastIdx),
                base + 200L,
            ),
        )
    }
}
