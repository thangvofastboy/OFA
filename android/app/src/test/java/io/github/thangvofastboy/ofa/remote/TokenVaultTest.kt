package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class TokenVaultTest {
    /** A stand-in cipher: "s:" + token, opened only when it carries that prefix. */
    private val seal: (String) -> String? = { "s:$it" }
    private val open: (String) -> Opened = { if (it.startsWith("s:")) Opened.Token(it.removePrefix("s:")) else Opened.Lost }
    private val unavailable: (String) -> Opened = { Opened.Unavailable }
    private val noSeal: (String) -> String? = { null }

    private fun plain(token: String) = StoredToken(token, null)
    private fun sealed(text: String) = StoredToken(null, text)

    @Test
    fun sealedTextRoundTrips() {
        val iv = ByteArray(12) { it.toByte() }
        val ciphertext = ByteArray(40) { (it * 7).toByte() }
        val text = sealedText(iv, ciphertext)
        assertNotNull(text)
        val parsed = parseSealed(text.orEmpty())
        assertNotNull(parsed)
        assertArrayEquals(iv, parsed?.first)
        assertArrayEquals(ciphertext, parsed?.second)
    }

    @Test
    fun sealedTextRefusesAnUnexpectedIv() {
        assertNull(sealedText(ByteArray(16), ByteArray(32)))
        assertNull(sealedText(ByteArray(12), ByteArray(15)))
    }

    @Test
    fun parseSealedRefusesMalformedText() {
        for (text in listOf("", "not base64!", "AAAA", java.util.Base64.getEncoder().encodeToString(ByteArray(27)))) {
            assertNull(text, parseSealed(text))
        }
    }

    @Test
    fun plaintextOnlyMovesToItsSealedForm() {
        assertEquals(TokenRead.Ready("t", "s:t"), readToken(plain("t"), open, seal))
    }

    @Test
    fun plaintextStaysUsableWhenSealingFails() {
        assertEquals(TokenRead.Ready("t"), readToken(plain("t"), open, noSeal))
    }

    @Test
    fun plaintextStaysWhenTheSealedFormDoesNotOpenBack() {
        assertEquals(TokenRead.Ready("t"), readToken(plain("t"), { Opened.Lost }, seal))
        assertEquals(TokenRead.Ready("t"), readToken(plain("t"), unavailable, seal))
    }

    @Test
    fun bothPresentAndMatchingDropsThePlaintext() {
        assertEquals(TokenRead.Ready("t", "s:t"), readToken(StoredToken("t", "s:t"), open, seal))
    }

    @Test
    fun bothPresentWithALostSealedFormSealsThePlaintextAgain() {
        assertEquals(TokenRead.Ready("t", "s:t"), readToken(StoredToken("t", "garbage"), open, seal))
    }

    @Test
    fun bothPresentWhileKeystoreFailsUsesThePlaintextAndWritesNothing() {
        assertEquals(TokenRead.Ready("t"), readToken(StoredToken("t", "s:t"), unavailable, seal))
    }

    @Test
    fun bothPresentButDifferingTrustsTheSealedForm() {
        assertEquals(TokenRead.Ready("new", "s:new"), readToken(StoredToken("old", "s:new"), open, seal))
    }

    @Test
    fun sealedOnlyAndReadableWritesNothing() {
        assertEquals(TokenRead.Ready("t"), readToken(sealed("s:t"), open, seal))
    }

    @Test
    fun sealedOnlyThatWillNeverOpenIsLost() {
        assertEquals(TokenRead.Lost, readToken(sealed("garbage"), open, seal))
    }

    @Test
    fun sealedOnlyWhileKeystoreFailsIsUnavailableNotLost() {
        assertEquals(TokenRead.Unavailable, readToken(sealed("s:t"), unavailable, seal))
    }

    @Test
    fun neitherIsMissing() {
        assertEquals(TokenRead.Missing, readToken(StoredToken(null, null), open, seal))
    }

    @Test
    fun migrationWritesBothThenTheSealedFormAlone() {
        val read = readToken(plain("t"), open, seal)
        assertEquals(TokenRead.Ready("t", "s:t"), read)
        val steps = migrationSteps(plain("t"), "s:t")
        assertEquals(listOf(StoredToken("t", "s:t"), sealed("s:t")), steps)
        // A crash after step one reads the sealed form and only asks to drop the plaintext.
        assertEquals(TokenRead.Ready("t", "s:t"), readToken(steps[0], open, seal))
        // After step two nothing more is written.
        assertEquals(TokenRead.Ready("t"), readToken(steps[1], open, seal))
    }

    @Test
    fun saveKeepsALostEntrysSealedBlob() {
        val earlier = LOST_TOKEN to sealed("blob")
        assertEquals(sealed("blob"), storedToken(LOST_TOKEN, earlier, seal))
    }

    @Test
    fun saveKeepsAnUnavailableEntrysSealedBlob() {
        val earlier = UNAVAILABLE_TOKEN to sealed("blob")
        assertEquals(sealed("blob"), storedToken(UNAVAILABLE_TOKEN, earlier, seal))
    }

    @Test
    fun saveKeepsAnUnchangedTokenWithoutSealingAgain() {
        assertEquals(sealed("s:t"), storedToken("t", "t" to sealed("s:t"), noSeal))
    }

    @Test
    fun saveSealsANewToken() {
        assertEquals(sealed("s:new"), storedToken("new", LOST_TOKEN to sealed("blob"), seal))
        assertEquals(sealed("s:new"), storedToken("new", null, seal))
    }

    @Test
    fun saveKeepsANewTokenInPlainTextWhenSealingFails() {
        assertEquals(plain("new"), storedToken("new", null, noSeal))
    }

    @Test
    fun aLostTokenIsRefusedAsAPairingWithoutARequest() {
        // 192.0.2.1 is TEST-NET-1: were a request sent, it would fail as unreachable, not as an ApiError.
        val failure = assertThrows(ApiError::class.java) { runBlocking { Api("http://192.0.2.1:8787", LOST_TOKEN).wakeInfo() } }
        assertEquals(401, failure.status)
        assertEquals(TOKEN_LOST, failure.code)
    }

    @Test
    fun anUnavailableTokenIsAPassingFailureWithoutARequest() {
        val failure = assertThrows(ApiError::class.java) { runBlocking { Api("http://192.0.2.1:8787", UNAVAILABLE_TOKEN).wakeInfo() } }
        assertEquals(503, failure.status)
        assertEquals(VAULT_UNAVAILABLE, failure.code)
    }

    @Test
    fun anUnavailableTokenNeverReadsAsUnpairedOnANotification() {
        assertEquals(ActionOutcome.Failed, outcomeOf(NoticeAction.APPROVE, ApiError(503, VAULT_UNAVAILABLE, "x")))
    }
}
