package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.IOException

class OutboxSummaryTest {
    private fun queued(label: String) = Queued("hi", "p-$label", "w1", label, 0)

    private fun Flushed.text() = summary(
        lost = { "lost $it" },
        rejected = { label, reason -> "rejected $label: $reason" },
        absent = { "gone $it" },
        expired = { "expired $it" },
        sent = { "sent to $it" },
    )

    @Test
    fun aPassWithNothingToTellSaysNothing() {
        assertNull(Flushed(emptyList(), emptyList(), emptyList(), 0, emptyList(), lost = null, failure = null).text())
    }

    @Test
    fun everythingAPassDidIsOneMessageWithTheLostPromptFirst() {
        val result = Flushed(
            kept = emptyList(),
            sent = listOf(queued("a"), queued("b"), queued("a")),
            absent = listOf(queued("c")),
            expired = 2,
            rejected = listOf(Rejected(queued("d"), ApiError(400, "bad_request", "too long"))),
            lost = queued("e"),
            failure = IOException("reset"),
        )
        assertEquals(
            listOf("lost e", "rejected d: too long", "gone c", "expired 2", "sent to a, b"),
            result.text()?.lines(),
        )
    }
}
