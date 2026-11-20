package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SpeakTest {
    private fun agent(pane: String = "w1:p1", status: String, seq: Long?) =
        Agent(paneId = pane, workspaceId = "w1", label = "claude", title = null, status = status, focused = true, stateSeq = seq)

    // ---- when to speak ----

    @Test
    fun aTurnThatEndsIsReadOnce() {
        val trigger = SpeakTrigger()
        assertNull(trigger.observe(agent(status = "idle", seq = 1), 1_000))
        assertNull(trigger.observe(agent(status = "working", seq = 2), 2_000))
        assertEquals(Finished("w1:p1", 3, 2_000), trigger.observe(agent(status = "done", seq = 3), 9_000))
        // The same state again, as the live feed repeats it, reads nothing more.
        assertNull(trigger.observe(agent(status = "done", seq = 3), 9_500))
        assertNull(trigger.observe(agent(status = "idle", seq = 4), 10_000))
    }

    @Test
    fun idleCountsAsEndingAsDoneDoes() {
        val trigger = SpeakTrigger()
        trigger.observe(agent(status = "working", seq = 5), 0)
        assertEquals(Finished("w1:p1", 6, 0), trigger.observe(agent(status = "idle", seq = 6), 100))
    }

    @Test
    fun theFirstSightOfAnAgentNeverReads() {
        val trigger = SpeakTrigger()
        assertNull(trigger.observe(agent(status = "done", seq = 9), 0))
        assertNull(trigger.observe(null, 0))
        assertNull(trigger.observe(agent(status = "done", seq = 10), 0))
    }

    @Test
    fun changingTheFocusedAgentNeverReads() {
        val trigger = SpeakTrigger()
        trigger.observe(agent("w1:p1", "working", 1), 0)
        // Another agent that is done is a different pane, not the one that was working.
        assertNull(trigger.observe(agent("w1:p2", "done", 7), 100))
        // Back to the first: also a first sight.
        assertNull(trigger.observe(agent("w1:p1", "done", 2), 200))
    }

    @Test
    fun aStateSeqThatDidNotRiseOrIsMissingNeverReads() {
        val trigger = SpeakTrigger()
        trigger.observe(agent(status = "working", seq = 4), 0)
        assertNull(trigger.observe(agent(status = "done", seq = 4), 1))
        trigger.observe(agent(status = "working", seq = 5), 2)
        assertNull(trigger.observe(agent(status = "done", seq = 3), 3))
        // An OFA that predates state_seq sends none: nothing to tell a new state from the same.
        trigger.observe(agent(status = "working", seq = null), 4)
        assertNull(trigger.observe(agent(status = "done", seq = null), 5))
    }

    @Test
    fun aBlockedAgentIsNotAnEnd() {
        val trigger = SpeakTrigger()
        trigger.observe(agent(status = "working", seq = 1), 0)
        assertNull(trigger.observe(agent(status = "blocked", seq = 2), 10))
        // Answered, worked again, then finished: the turn began when it resumed.
        trigger.observe(agent(status = "working", seq = 3), 20)
        assertEquals(Finished("w1:p1", 4, 20), trigger.observe(agent(status = "done", seq = 4), 30))
    }

    @Test
    fun leavingTheFrontForgetsTheAgent() {
        val trigger = SpeakTrigger()
        trigger.observe(agent(status = "working", seq = 1), 0)
        trigger.reset()
        // Back in front, it already shows done: the phone was not there to see it end.
        assertNull(trigger.observe(agent(status = "done", seq = 2), 100))
    }

    // ---- is it the new reply ----

    private fun reply(id: String = "r1", at: String? = "2026-11-20T15:00:10.000Z", serverMs: Long = SERVER_NOW) =
        LastReply(id, "Hello", at, serverMs)

    @Test
    fun aReplyWrittenAfterTheTurnBeganIsFresh() {
        // The phone's clock is 40 s ahead of the computer's: 100_040 there is 100_000 here.
        val written = writtenAt("2026-11-20T15:00:10.000Z")!!
        val serverNow = written + 5_000
        val phoneNow = serverNow + 40_000
        val startedOnPhone = phoneNow - 8_000 // 3 s before the reply on the computer's clock
        assertTrue(isFresh(reply(serverMs = serverNow), startedOnPhone, phoneNow))
    }

    @Test
    fun aReplyFromBeforeTheTurnIsStaleWhateverTheClocksSay() {
        val written = writtenAt("2026-11-20T15:00:10.000Z")!!
        val serverNow = written + 60_000
        for (skew in listOf(-90_000L, 0L, 90_000L)) {
            val phoneNow = serverNow + skew
            val startedOnPhone = phoneNow - 30_000 // 30 s ago: 20 s after the reply was written
            assertFalse("skew $skew", isFresh(reply(serverMs = serverNow), startedOnPhone, phoneNow))
        }
    }

    @Test
    fun aReplyThatCannotBeJudgedIsNotFresh() {
        assertFalse(isFresh(reply(at = null), 0, SERVER_NOW))
        assertFalse(isFresh(reply(at = "yesterday"), 0, SERVER_NOW))
        assertFalse(isFresh(reply(serverMs = 0), 0, SERVER_NOW))
    }

    @Test
    fun timesAreReadAsRfc3339() {
        assertEquals(1_763_651_693_728L, writtenAt("2025-11-20T15:14:53.728Z"))
        assertNull(writtenAt(""))
    }

    private fun fresh(id: String) = reply(id = id, at = "2026-11-20T15:00:10.000Z", serverMs = writtenAt("2026-11-20T15:00:12.000Z")!!)

    private fun fetching(answers: List<LastReply?>, lastId: String? = null): Pair<LastReply?, Int> = runBlocking {
        var calls = 0
        val written = writtenAt("2026-11-20T15:00:12.000Z")!!
        val got = fetchFresh(startedMs = written - 5_000, lastReplyId = lastId, nowMs = { written }, pause = {}) {
            answers.getOrNull(calls++)
        }
        got to calls
    }

    @Test
    fun aLateTranscriptIsAskedAgainAFewTimes() {
        val (got, calls) = fetching(listOf(null, reply(id = "old", at = "2026-11-20T14:00:00.000Z", serverMs = writtenAt("2026-11-20T15:00:12.000Z")!!), fresh("new")))
        assertEquals("new", got?.id)
        assertEquals(3, calls)
    }

    @Test
    fun noReplyAtAllGivesUpAfterTheAttempts() {
        val (got, calls) = fetching(emptyList())
        assertNull(got)
        assertEquals(REPLY_ATTEMPTS, calls)
    }

    @Test
    fun aReplyAlreadySpokenIsNotSpokenAgain() {
        val (got, calls) = fetching(List(REPLY_ATTEMPTS) { fresh("same") }, lastId = "same")
        assertNull(got)
        assertEquals(REPLY_ATTEMPTS, calls)
    }

    // ---- what to say ----

    @Test
    fun markdownBecomesWords() {
        val markdown = """
            ## Result

            **Done.** I changed `Api.kt` and _two_ other files:

            - first item
            * second item
            1. numbered

            > quoted
            See [the docs](https://example.com/docs) or https://example.com/x now.
        """.trimIndent()
        assertEquals(
            "Result\n\nDone. I changed Api.kt and two other files:\n\nfirst item\nsecond item\nnumbered\n\nquoted\nSee the docs or  now.",
            speakable(markdown),
        )
    }

    @Test
    fun codeBlocksAreNotReadOut() {
        assertEquals("Run this:\n\nThen it works.", speakable("Run this:\n\n```bash\nrm -rf build\n```\n\nThen it works."))
        // An unfinished block, as a cut reply leaves, is dropped too.
        assertEquals("Start", speakable("Start\n```kotlin\nval x = 1"))
        assertEquals("", speakable("```\nonly code\n```"))
    }

    @Test
    fun identifiersKeepTheirUnderscores() {
        assertEquals("the state_seq field and snake_case_name", speakable("the state_seq field and snake_case_name"))
        assertEquals("italic word", speakable("_italic_ word"))
    }

    @Test
    fun tablesAreReadAsRows() {
        assertEquals("name, size\n\nfoo, 3", speakable("| name | size |\n|------|------|\n| foo | 3 |"))
    }

    @Test
    fun aLongRunOfDashesBeforeTextIsNotSlow() {
        val started = System.nanoTime()
        val input = "-".repeat(60) + " text\n" + "| " + "-".repeat(60) + " x |\n" + "-- ".repeat(40) + "z"
        speakable(input)
        speakable("-".repeat(5_000) + "x")
        speakable("- ".repeat(5_000) + "x")
        speakable("```" + "a".repeat(50_000))
        speakable("|".repeat(5_000) + "-x")
        assertTrue("took too long", (System.nanoTime() - started) / 1_000_000 < 1_000)
    }

    @Test
    fun tableRulesStillGo() {
        assertEquals("a, b", speakable("|:--|--:|\n| a | b |").trim())
        assertEquals("", speakable("---"))
        assertEquals("", speakable("* * *"))
        assertEquals("a\n\nb", speakable("a\n___\nb"))
        assertEquals("a - b", speakable("a - b"))
        assertEquals("", speakable("| --- | :---: |"))
    }

    @Test
    fun linesAreTidied() {
        assertEquals("a\n\nb", speakable("  a  \r\n\n\n\n\n  b  \n"))
        assertEquals("", speakable("   \n  "))
        assertEquals("Tiếng Việt vẫn đủ dấu", speakable("**Tiếng Việt** vẫn đủ dấu"))
    }

    // ---- the call ----

    @Test
    fun onlyAPaneIdHerdrMakesBecomesAPath() {
        assertEquals("/api/agents/w1:p8/last-reply", replyPath("w1:p8"))
        assertEquals("/api/agents/w1W:p1/last-reply", replyPath("w1W:p1"))
        for (bad in listOf("", "a/b", "../x", "a b", "a%3Ab", "a?b", "p".repeat(129))) assertNull(bad, replyPath(bad))
    }

    private companion object {
        const val SERVER_NOW = 1_763_650_500_000L
    }
}
