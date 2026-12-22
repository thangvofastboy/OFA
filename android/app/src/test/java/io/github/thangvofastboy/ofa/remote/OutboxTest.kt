package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException
import java.net.HttpURLConnection
import java.net.ServerSocket
import java.net.SocketTimeoutException
import java.net.URL
import java.net.UnknownHostException

class OutboxTest {
    private val hour = 60 * 60 * 1000L
    private fun queued(text: String, pane: String = "p1", at: Long = 0, label: String = "claude", workspace: String = "w1") =
        Queued(text, pane, workspace, label, at)

    private fun agent(pane: String, label: String = "claude", workspace: String = "w1") =
        Agent(pane, workspace, label, null, "idle", false)

    // --- classification ---------------------------------------------------

    @Test
    fun onlyAFirstPieceThatNeverLeftThePhoneIsQueued() {
        assertTrue(mayQueue(NotSent(IOException("refused"))))
        // Part of the text is already typed.
        assertFalse(mayQueue(PartlyTyped(NotSent(IOException("refused")))))
        // The reply never came, but the text may be typed.
        assertFalse(mayQueue(SocketTimeoutException("Read timed out")))
        assertFalse(mayQueue(IOException("Broken pipe")))
        assertFalse(mayQueue(ApiError(400, "bad", "bad")))
        assertFalse(mayQueue(ApiError(401, null, "no")))
        assertFalse(mayQueue(ApiError(503, null, "down")))
        assertFalse(mayQueue(NotPermitted("example.com")))
    }

    @Test
    fun beforeSendMarksOnlyIoFailuresAndKeepsTheCause() {
        val refused = java.net.ConnectException("refused")
        val wrapped = runCatching { beforeSend { throw refused } }.exceptionOrNull()
        assertTrue(wrapped is NotSent)
        assertSame(refused, wrapped?.cause)
        assertTrue(runCatching { beforeSend { throw UnknownHostException("x") } }.exceptionOrNull() is NotSent)
        val again = NotSent(refused)
        assertSame(again, runCatching { beforeSend { throw again } }.exceptionOrNull())
        // A refused address is not an I/O failure and is never queued.
        assertTrue(runCatching { beforeSend { throw NotPermitted("x") } }.exceptionOrNull() is NotPermitted)
        assertEquals(7, beforeSend { 7 })
    }

    @Test
    fun aClosedPortFailsBeforeSendingButASilentServerDoesNot() {
        val closed = ServerSocket(0).use { it.localPort }
        val refused = URL("http://127.0.0.1:$closed/").openConnection() as HttpURLConnection
        refused.requestMethod = "POST"
        refused.doOutput = true
        refused.connectTimeout = 1_000
        val failure = runCatching { beforeSend { refused.connect() } }.exceptionOrNull()
        assertTrue(failure is NotSent)
        assertTrue(mayQueue(failure!!))

        // Connects (the kernel accepts into the backlog), writes, then waits for a reply that never comes.
        ServerSocket(0).use { silent ->
            val connection = URL("http://127.0.0.1:${silent.localPort}/").openConnection() as HttpURLConnection
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.connectTimeout = 1_000
            connection.readTimeout = 200
            beforeSend { connection.connect() }
            connection.outputStream.use { it.write("{}".toByteArray()) }
            val timeout = runCatching { connection.responseCode }.exceptionOrNull()
            assertTrue(timeout is SocketTimeoutException)
            assertFalse(mayQueue(timeout!!))
            connection.disconnect()
        }
    }

    // --- limits and expiry -------------------------------------------------

    @Test
    fun enqueueKeepsOrderAndStopsAtTwentyItems() {
        var list = emptyList<Queued>()
        repeat(OUTBOX_MAX_ITEMS) { n ->
            list = (enqueue(list, queued("t$n", at = n.toLong())) as Enqueue.Added).list
        }
        assertEquals((0 until OUTBOX_MAX_ITEMS).map { "t$it" }, list.map { it.text })
        assertEquals(Enqueue.Full, enqueue(list, queued("one more")))
    }

    @Test
    fun theSizeLimitCountsUtf8BytesNotCharacters() {
        assertTrue(enqueue(emptyList(), queued("a".repeat(OUTBOX_MAX_BYTES))) is Enqueue.Added)
        assertEquals(Enqueue.TooLong, enqueue(emptyList(), queued("a".repeat(OUTBOX_MAX_BYTES + 1))))
        // 'ế' is three bytes in UTF-8: 1366 of them are under 4096 characters but over 4096 bytes.
        assertEquals(Enqueue.TooLong, enqueue(emptyList(), queued("ế".repeat(1366))))
        assertTrue(enqueue(emptyList(), queued("ế".repeat(1365))) is Enqueue.Added)
    }

    @Test
    fun promptsOlderThanADayAreDropped() {
        val now = 100 * hour
        val list = listOf(
            queued("old", at = now - 24 * hour - 1),
            queued("edge", at = now - 24 * hour),
            queued("new", at = now - hour),
            // The clock was set back: kept rather than dropped by a negative age.
            queued("future", at = now + hour),
        )
        assertEquals(listOf("edge", "new", "future"), list.fresh(now).map { it.text })
    }

    // --- the stored form ---------------------------------------------------

    @Test
    fun roundTripKeepsNewlinesTabsSpacesAndVietnamese() {
        val items = listOf(
            queued("dòng một\nđường\tdẫn ế  %20 + &=", pane = "p-1", at = 1234, label = "Cô Ba"),
            queued("", pane = "p-2", at = 5, workspace = ""),
        )
        assertEquals(items, decodeOutbox(encodeOutbox(items)))
        assertEquals(emptyList<Queued>(), decodeOutbox(encodeOutbox(emptyList())))
        assertEquals(emptyList<Queued>(), decodeOutbox(null))
    }

    @Test
    fun aCorruptOrOversizeLineIsSkippedNotFatal() {
        val good = queued("ok", at = 9)
        val text = listOf(
            "not a line",
            "x p w l t",
            "1 p w l %ZZ",
            "1 %20 w l t",
            "1 p w l ${java.net.URLEncoder.encode("a".repeat(OUTBOX_MAX_BYTES + 1), "UTF-8")}",
            encodeOutbox(listOf(good)),
        ).joinToString("\n")
        assertEquals(listOf(good), decodeOutbox(text))
    }

    @Test
    fun aStoreHoldingTooManyIsCut() {
        val many = List(OUTBOX_MAX_ITEMS + 5) { queued("t$it") }
        assertEquals(OUTBOX_MAX_ITEMS, decodeOutbox(encodeOutbox(many)).size)
    }

    // --- the agent it was written for ---------------------------------------

    @Test
    fun aPaneIsTheSameAgentOnlyWhenIdWorkspaceAndNameMatch() {
        val item = queued("x", pane = "p1")
        assertTrue(item.stillThere(listOf(agent("p0"), agent("p1"))))
        assertFalse(item.stillThere(emptyList()))
        assertFalse(item.stillThere(listOf(agent("p2"))))
        // The daemon restarted and reused the id for another agent or workspace.
        assertFalse(item.stillThere(listOf(agent("p1", label = "codex"))))
        assertFalse(item.stillThere(listOf(agent("p1", workspace = "w2"))))
    }

    // --- flushing -----------------------------------------------------------

    private class Run(val items: List<Queued>, val agents: () -> List<Agent>, val now: Long = 0) {
        val typed = mutableListOf<Pair<String, Input>>()
        val saved = mutableListOf<List<Queued>>()
        var current = items
        var failWith: ((Int, String) -> Exception?)? = null

        fun flush(): Flushed = runBlocking {
            // Types piece by piece as Api.typeAll does against an older computer.
            flushQueue({ current }, now, agents, { pane, inputs ->
                var sent = 0
                for (input in inputs) {
                    failWith?.invoke(typed.size, pane)?.let { throw if (it is CancellationException) it else afterTyping(it, sent) }
                    typed += pane to input
                    sent++
                }
            }, {
                saved += it
                current = it
            })
        }
    }

    private fun texts(typed: List<Pair<String, Input>>) = typed.map { (pane, input) ->
        pane to if (input is Input.Text) input.text else (input as Input.Key).name
    }

    @Test
    fun theQueueIsSentInOrderEachToItsOwnPaneAndLeavesOneByOne() {
        val run = Run(listOf(queued("one", "p1"), queued("two", "p2")), { listOf(agent("p1"), agent("p2")) })
        val result = run.flush()
        assertEquals(listOf("p1" to "one", "p1" to "enter", "p2" to "two", "p2" to "enter"), texts(run.typed))
        assertEquals(listOf("one", "two"), result.sent.map { it.text })
        assertTrue(result.kept.isEmpty())
        assertNull(result.failure)
        // Each prompt is removed after its own last piece, not all at the end.
        assertEquals(listOf(listOf("two"), emptyList()), run.saved.map { list -> list.map { it.text } })
    }

    @Test
    fun aVanishedPaneKeepsItsPromptAndTheRestStillGo() {
        val gone = queued("lost", "p9")
        val run = Run(listOf(gone, queued("here", "p1")), { listOf(agent("p1")) })
        val result = run.flush()
        assertEquals(listOf("p1" to "here", "p1" to "enter"), texts(run.typed))
        assertEquals(listOf(gone), result.absent)
        assertEquals(listOf(gone), result.kept)
        assertTrue(run.typed.none { it.first == "p9" })
    }

    @Test
    fun aRelabelledPaneIsNotTypedInto() {
        val run = Run(listOf(queued("x", "p1")), { listOf(agent("p1", label = "codex")) })
        val result = run.flush()
        assertTrue(run.typed.isEmpty())
        assertEquals(1, result.kept.size)
        assertEquals(1, result.absent.size)
    }

    @Test
    fun theAgentsAreReadAtEachPromptNotOnce() {
        var calls = 0
        // The second pane disappears while the first is being typed.
        val run = Run(listOf(queued("a", "p1"), queued("b", "p2")), {
            calls++
            if (calls <= 1) listOf(agent("p1"), agent("p2")) else listOf(agent("p1"))
        })
        val result = run.flush()
        assertEquals(listOf("a"), result.sent.map { it.text })
        assertEquals(listOf("b"), result.absent.map { it.text })
    }

    @Test
    fun stillOfflineStopsAtTheFirstPromptAndKeepsEverythingInOrder() {
        val items = listOf(queued("a", "p1"), queued("b", "p1"))
        val run = Run(items, { listOf(agent("p1")) })
        run.failWith = { _, _ -> NotSent(IOException("down")) }
        val result = run.flush()
        assertEquals(items, result.kept)
        assertTrue(result.sent.isEmpty())
        assertNull(result.lost)
        assertTrue(result.failure is NotSent)
        assertTrue(run.saved.isEmpty())
    }

    @Test
    fun aRefusalFromTheComputerBeforeAnythingWasTypedKeepsThePrompt() {
        val run = Run(listOf(queued("a", "p1")), { listOf(agent("p1")) })
        run.failWith = { _, _ -> ApiError(403, "terminal_secret", "needs secret") }
        val result = run.flush()
        assertEquals(1, result.kept.size)
        assertNull(result.lost)
        assertEquals(403, (result.failure as ApiError).status)
    }

    @Test
    fun aFailureAfterPartOfAPromptWasTypedDropsItAndNeverResendsIt() {
        // "a" is one text piece plus Enter; the Enter fails.
        val first = queued("a", "p1")
        val second = queued("b", "p1")
        val run = Run(listOf(first, second), { listOf(agent("p1")) })
        run.failWith = { typedSoFar, _ -> if (typedSoFar == 1) NotSent(IOException("dropped")) else null }
        val result = run.flush()
        assertSame(first, result.lost)
        assertEquals(listOf(second), result.kept)
        assertTrue(result.sent.isEmpty())
        assertEquals(listOf(listOf(second)), run.saved)
    }

    @Test
    fun aTimeoutAtTheFirstPieceDropsThePromptBecauseItMayBeTyped() {
        val item = queued("a", "p1")
        val run = Run(listOf(item), { listOf(agent("p1")) })
        run.failWith = { _, _ -> SocketTimeoutException("Read timed out") }
        val result = run.flush()
        assertSame(item, result.lost)
        assertTrue(result.kept.isEmpty())
    }

    @Test
    fun expiredPromptsAreDroppedAndCountedBeforeSending() {
        val now = 50 * hour
        val run = Run(listOf(queued("old", "p1", at = 0), queued("new", "p1", at = now)), { listOf(agent("p1")) }, now)
        val result = run.flush()
        assertEquals(1, result.expired)
        assertEquals(listOf("new"), result.sent.map { it.text })
        assertEquals(listOf("new"), run.saved.first().map { it.text })
    }

    @Test
    fun aLongPromptIsTypedInPiecesToItsOwnPane() {
        val text = "x".repeat(MAX_TEXT + 1)
        val run = Run(listOf(queued(text, "p3")), { listOf(agent("p3")) })
        run.flush()
        assertEquals(3, run.typed.size)
        assertTrue(run.typed.all { it.first == "p3" })
    }

    @Test
    fun cancellingDropsThePromptEvenBeforeAnyPieceFinished() {
        val first = queued("a", "p1")
        val second = queued("b", "p1")
        val run = Run(listOf(first, second), { listOf(agent("p1")) })
        run.failWith = { _, _ -> CancellationException("cancelled") }
        try {
            run.flush()
            org.junit.Assert.fail("the cancellation must propagate")
        } catch (expected: CancellationException) {
        }
        // The request in flight may have completed: never typed again.
        assertEquals(listOf(second), run.current)
    }

    @Test
    fun aPermanentRefusalDropsThatPromptAndTheRestGo() {
        val bad = queued("bad", "p1")
        val good = queued("good", "p1")
        val run = Run(listOf(bad, good), { listOf(agent("p1")) })
        var refused = false
        run.failWith = { _, _ ->
            if (refused) null else ApiError(400, "bad_request", "no").also { refused = true }
        }
        val result = run.flush()
        assertEquals(listOf(bad), result.rejected.map { it.item })
        assertEquals(400, result.rejected.single().error.status)
        assertEquals(listOf(good), result.sent)
        assertTrue(result.kept.isEmpty())
        assertNull(result.failure)
        assertNull(result.lost)
    }

    @Test
    fun refusalsTheUserCanFixKeepThePromptAndStopThePass() {
        val refusals = listOf(
            ApiError(401, null, "unpaired"),
            ApiError(404, null, "old OFA"),
            ApiError(403, "terminal_secret", "secret"),
            ApiError(403, "terminal_disabled", "off"),
        )
        for (refusal in refusals) {
            val items = listOf(queued("a", "p1"), queued("b", "p1"))
            val run = Run(items, { listOf(agent("p1")) })
            run.failWith = { _, _ -> refusal }
            val result = run.flush()
            assertEquals(items, result.kept)
            assertTrue(result.rejected.isEmpty())
            assertSame(refusal, result.failure)
        }
    }

    @Test
    fun aServerErrorMayHaveTypedSoItIsDroppedNotRejected() {
        val item = queued("a", "p1")
        val run = Run(listOf(item), { listOf(agent("p1")) })
        run.failWith = { _, _ -> ApiError(503, null, "down") }
        val result = run.flush()
        assertSame(item, result.lost)
        assertTrue(result.rejected.isEmpty())
    }

    @Test
    fun aPromptDiscardedMeanwhileIsNotSentAndStopsThePass() {
        val first = queued("a", "p1")
        val second = queued("b", "p1")
        val run = Run(listOf(first, second), { listOf(agent("p1")) })
        // The user discards the queue while the first prompt's Enter is being typed.
        run.failWith = { typedSoFar, _ ->
            if (typedSoFar == 1) run.current = emptyList()
            null
        }
        val result = run.flush()
        assertEquals(listOf(first), result.sent)
        assertTrue(result.kept.isEmpty())
        assertTrue(run.typed.none { (it.second as? Input.Text)?.text == "b" })
        // Nothing the user discarded is written back.
        assertTrue(run.saved.none { it.isNotEmpty() })
    }

    @Test
    fun flushingAnEmptyQueueTouchesNeitherThePaneNorTheStore() {
        val run = Run(emptyList(), { emptyList() })
        val result = run.flush()
        assertTrue(run.typed.isEmpty())
        assertTrue(run.saved.isEmpty())
        assertNull(result.failure)
    }
}
