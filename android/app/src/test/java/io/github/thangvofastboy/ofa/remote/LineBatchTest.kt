package io.github.thangvofastboy.ofa.remote

import com.sun.net.httpserver.HttpServer
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException
import java.net.InetSocketAddress
import java.util.Collections

class LineBatchTest {
    @Test
    fun aTypedLineIsOneBatchInOrder() {
        val batches = inputBatches(typing("ls\t-la", enter = true))
        assertEquals(1, batches.size)
        assertEquals(
            """{"inputs":[{"text":"ls"},{"key":"tab"},{"text":"-la"},{"key":"enter"}]}""",
            batchBody(batches.single()).toString(),
        )
        assertTrue(inputBatches(emptyList()).isEmpty())
    }

    @Test
    fun batchesStayUnderTheComputersCountAndTextLimits() {
        val keys = List(MAX_BATCH_INPUTS + 1) { Input.Key("enter") }
        assertEquals(listOf(MAX_BATCH_INPUTS, 1), inputBatches(keys).map { it.size })

        // 'ế' is one code point; nine 256-point pieces pass 2048.
        val long = typing("ế".repeat(MAX_TEXT * 9), enter = true)
        val split = inputBatches(long)
        assertEquals(long, split.flatten())
        for (batch in split) {
            val text = batch.sumOf { if (it is Input.Text) it.text.codePointCount(0, it.text.length) else 0 }
            assertTrue(text <= MAX_BATCH_TEXT)
            assertTrue(batch.size <= MAX_BATCH_INPUTS)
        }
        assertEquals(2, split.size)
    }

    @Test
    fun onlyAnOlderComputersAnswerMeansSendOneInputAtATime() {
        assertTrue(refusesBatch(ApiError(400, "bad_request", "That key cannot be sent from a phone")))
        assertFalse(refusesBatch(ApiError(400, "bad_inputs", "Input 1: no")))
        assertFalse(refusesBatch(ApiError(404, "not_found", "no pane")))
        assertFalse(refusesBatch(ApiError(403, "terminal_secret", "secret")))
    }

    @Test
    fun aFailureAfterAPartWasTypedIsNeverQueuedOrKept() {
        val notSent = NotSent(IOException("down"))
        assertSame(notSent, afterTyping(notSent, sent = 0))
        val partly = afterTyping(notSent, sent = 1)
        assertTrue(partly is PartlyTyped)
        assertFalse(mayQueue(partly))
        assertTrue(mayHaveTyped(partly))
        assertTrue(mayHaveTyped(afterTyping(ApiError(409, "refused", "blocked"), sent = 2)))
    }

    @Test
    fun aDroppedPairingSignsOutEvenAfterPartWasTyped() {
        assertTrue(signsOut(ApiError(401, null, "unpaired")))
        assertTrue(signsOut(PartlyTyped(ApiError(401, null, "unpaired"))))
        assertFalse(signsOut(PartlyTyped(ApiError(503, null, "down"))))
        assertFalse(signsOut(IOException("reset")))
    }

    /** A computer on loopback that records each input body and answers the nth (from 1) with `answer`. */
    private fun computer(answer: (JSONObject, Int) -> Pair<Int, String>, test: (Api, MutableList<JSONObject>) -> Unit) {
        val bodies = Collections.synchronizedList(mutableListOf<JSONObject>())
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        server.createContext("/api/terminal/input") { exchange ->
            val body = JSONObject(exchange.requestBody.readBytes().decodeToString())
            bodies += body
            val (status, reply) = answer(body, bodies.size)
            val bytes = reply.toByteArray()
            exchange.sendResponseHeaders(status, bytes.size.toLong())
            exchange.responseBody.use { it.write(bytes) }
        }
        server.start()
        try {
            test(Api("http://127.0.0.1:${server.address.port}", "tok"), bodies)
        } finally {
            server.stop(0)
        }
    }

    @Test
    fun aNewerComputerGetsTheLineInOneRequest() = computer({ _, _ -> 200 to "{}" }) { api, bodies ->
        runBlocking { api.typeInto("p1", typing("ls", enter = true), null, hostId = "h1") }
        assertEquals(1, bodies.size)
        assertEquals(2, bodies.single().getJSONArray("inputs").length())
        assertEquals("p1", bodies.single().getString("pane_id"))
        assertEquals("h1", bodies.single().getString("host_id"))
    }

    @Test
    fun anOlderComputerGetsOneInputPerRequestFromThenOn() = computer({ body, _ ->
        if (body.has("inputs")) 400 to """{"error":"bad_request","message":"That key cannot be sent from a phone"}""" else 200 to "{}"
    }) { api, bodies ->
        runBlocking { api.type(typing("ls", enter = true), null) }
        assertEquals(listOf("inputs", "text", "key"), bodies.map { it.keys().next() })
        bodies.clear()
        runBlocking { api.type(typing("pwd", enter = true), null) }
        assertEquals(listOf("text", "key"), bodies.map { it.keys().next() })
    }

    private val old = """{"error":"bad_request","message":"That key cannot be sent from a phone"}"""

    private fun failure(call: suspend () -> Unit): Throwable? = runCatching { runBlocking { call() } }.exceptionOrNull()

    @Test
    fun aLaterBatchFailingIsPartlyTyped() = computer({ _, n -> if (n == 2) 503 to """{"error":"busy"}""" else 200 to "{}" }) { api, bodies ->
        val keys = List(MAX_BATCH_INPUTS + 1) { Input.Key("enter") }
        val failure = failure { api.type(keys, null) }
        assertEquals(2, bodies.size)
        assertTrue(failure is PartlyTyped)
        assertEquals(503, ((failure as PartlyTyped).cause as ApiError).status)
        assertFalse(mayQueue(failure))
    }

    @Test
    fun aFirstBatchFailingIsPassedOnAsItIs() = computer({ _, _ -> 401 to """{"error":"unauthorized"}""" }) { api, _ ->
        val failure = failure { api.type(typing("ls", enter = true), null) }
        assertEquals(401, (failure as ApiError).status)
        assertTrue(signsOut(failure))
    }

    @Test
    fun aFallbackFailingPartwayIsPartlyTyped() = computer({ body, n ->
        when {
            body.has("inputs") -> 400 to old
            n == 3 -> 500 to """{"error":"oops"}"""
            else -> 200 to "{}"
        }
    }) { api, bodies ->
        val failure = failure { api.type(typing("ls", enter = true), null) }
        assertEquals(listOf("inputs", "text", "key"), bodies.map { it.keys().next() })
        assertTrue(failure is PartlyTyped)
        assertTrue(mayHaveTyped(failure!!))
    }

    @Test
    fun aFallbackFailingAtOnceIsNotRememberedAndNothingWasTyped() = computer({ body, n ->
        when {
            body.has("inputs") -> 400 to old
            n == 2 -> 403 to """{"error":"terminal_secret"}"""
            else -> 200 to "{}"
        }
    }) { api, bodies ->
        val failure = failure { api.type(typing("ls", enter = true), null) }
        assertEquals(403, (failure as ApiError).status)
        bodies.clear()
        // Not remembered: the old shape never worked, so the next line tries a batch again.
        failure { api.type(typing("pwd", enter = true), null) }
        assertEquals("inputs", bodies.first().keys().next())
    }
}
