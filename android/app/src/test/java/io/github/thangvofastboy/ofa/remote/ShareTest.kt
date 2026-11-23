package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class ShareTest {
    private val send = "android.intent.action.SEND"

    private fun server(name: String, origin: String = "http://$name:1", alias: String? = null) = Server(name, origin, "t", alias)

    @Test
    fun noComputerMeansNothingToChoose() {
        assertTrue(shareComputers(emptyList(), null).isEmpty())
    }

    @Test
    fun oneComputerIsTheOnlyChoice() {
        val only = server("a")
        assertEquals(listOf(only), shareComputers(listOf(only), "http://other:1"))
    }

    @Test
    fun manyComputersPutTheLastOpenedFirstThenSortByAliasName() {
        val work = server("zeta", alias = "Work")
        val home = server("alpha", alias = "home")
        val lab = server("beta")
        val ordered = shareComputers(listOf(work, home, lab), lab.origin)
        assertEquals(listOf("beta", "home", "Work"), ordered.map { it.label })
    }

    @Test
    fun textBecomesPlainPiecesWithNoKeys() {
        val shared = sharedText("one\ntwo\r\nthree\tfour\u001b[201~five\u0000 six")!!
        assertEquals("one two three four [201~five six", shared.shown)
        assertFalse(shared.clipped)
        val typed = shared.inputs.joinToString("") { it.text }
        assertTrue(typed.none(Char::isISOControl))
        assertFalse(typed.contains(' '))
    }

    @Test
    fun longTextIsCutAndSplitWithinTheServersLimit() {
        val shared = sharedText("é".repeat(MAX_SHARE_TEXT * 3))!!
        assertTrue(shared.clipped)
        assertTrue(shared.inputs.size > 1)
        assertTrue(shared.inputs.all { it.text.codePointCount(0, it.text.length) <= MAX_TEXT })
        assertTrue(shared.inputs.sumOf { it.text.length } <= MAX_SHARE_TEXT)
    }

    @Test
    fun anEmojiIsNeverSplitByTheCap() {
        val shared = sharedText("😀".repeat(MAX_SHARE_TEXT))!!
        assertTrue(shared.inputs.all { !it.text.last().isHighSurrogate() && !it.text.first().isLowSurrogate() })
        assertTrue(shared.shown.length <= MAX_SHARE_TEXT)
    }

    @Test
    fun blankTextIsNothingToSend() {
        assertNull(sharedText(null))
        assertNull(sharedText(" \n\t\u001b "))
    }

    @Test
    fun plainTextAndPicturesAreTaken() {
        assertEquals(ShareKind.Text, shareKind(send, "text/plain", true, null))
        assertEquals(ShareKind.Text, shareKind(send, "Text/Plain; charset=utf-8", true, null))
        assertEquals(ShareKind.Image, shareKind(send, "image/png", false, "content"))
        assertEquals(ShareKind.Image, shareKind(send, "image/jpeg", false, "CONTENT"))
    }

    @Test
    fun otherIntentsAreRefused() {
        assertEquals(ShareKind.Unsupported, shareKind("android.intent.action.SEND_MULTIPLE", "text/plain", true, null))
        assertEquals(ShareKind.Unsupported, shareKind(null, "text/plain", true, null))
        assertEquals(ShareKind.Unsupported, shareKind(send, "text/html", true, null))
        assertEquals(ShareKind.Unsupported, shareKind(send, "application/pdf", false, "content"))
        assertEquals(ShareKind.Unsupported, shareKind(send, "image/svg+xml", false, "content"))
        assertEquals(ShareKind.Unsupported, shareKind(send, "image/*", false, "content"))
        assertEquals(ShareKind.Unsupported, shareKind(send, null, true, null))
    }

    @Test
    fun missingExtrasAndFileUrisAreRefused() {
        assertEquals(ShareKind.Unsupported, shareKind(send, "text/plain", false, null))
        assertEquals(ShareKind.Unsupported, shareKind(send, "image/png", false, null))
        assertEquals(ShareKind.Unsupported, shareKind(send, "image/png", false, "file"))
        assertEquals(ShareKind.Unsupported, shareKind(send, "image/png", false, "http"))
    }

    @Test
    fun aFailedSendResumesWhereItStopped() = runBlocking {
        val chunks = List(5) { Input.Text("p$it") }
        val typed = mutableListOf<String>()
        var delivered = 0
        var failAt: Int? = 3
        val type: suspend (Input) -> Unit = {
            if (typed.size == failAt) throw NotSent(IOException("link lost"))
            typed += (it as Input.Text).text
        }
        try {
            typeChunks(chunks, delivered, type) { delivered = it }
        } catch (_: IOException) {
        }
        assertEquals(3, delivered)
        failAt = null
        typeChunks(chunks, delivered, type) { delivered = it }
        assertEquals(5, delivered)
        assertEquals(listOf("p0", "p1", "p2", "p3", "p4"), typed)
    }

    @Test
    fun onlyABlockedAgentIsOffLimits() {
        assertTrue(shareBlocked("blocked"))
        listOf("working", "idle", "done", "unknown", "").forEach { assertFalse(it, shareBlocked(it)) }
    }

    @Test
    fun aPictureWithinTheCapIsReadWhole() {
        val bytes = ByteArray(200_000) { it.toByte() }
        assertTrue(bytes.contentEquals(readBounded(bytes.inputStream(), bytes.size)!!))
        assertEquals(0, readBounded(ByteArray(0).inputStream(), 10)!!.size)
    }

    @Test
    fun aPictureOverTheCapIsRefusedWithoutReadingItAll() {
        val reads = intArrayOf(0)
        val endless = object : java.io.InputStream() {
            override fun read() = 0
            override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
                reads[0] += length
                return length
            }
        }
        assertNull(readBounded(endless, 100_000))
        assertTrue(reads[0] <= 100_000 + 64 * 1024)
        assertNull(readBounded(ByteArray(101).inputStream(), 100))
    }
}
