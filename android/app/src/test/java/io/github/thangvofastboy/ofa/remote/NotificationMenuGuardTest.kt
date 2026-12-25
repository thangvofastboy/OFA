package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private const val GUARD_BUDGET = 8_000L

class NotificationMenuGuardTest {
    private val waiting = Agent("p1", "w1", "claude", "title", "blocked", false, stateSeq = 5)
    private val print = fingerprint(waiting)

    private suspend fun reply(text: String, question: AgentQuestion?, showsMenu: Boolean, typed: MutableList<Input>) =
        replyOrChooseOn(
            paneId = "p1",
            fingerprint = print,
            question = question,
            text = text,
            agents = { listOf(waiting) },
            timeLeft = { GUARD_BUDGET },
            budgetMs = GUARD_BUDGET,
            progress = ReplyProgress(),
            answer = { _, _, _ -> },
            type = { typed += it },
            showsMenu = { showsMenu },
        )

    @Test
    fun wordsAreNeverTypedIntoAMenuShowingOnTheComputer() = runBlocking {
        val typed = mutableListOf<Input>()
        // The notification holds no question (or not the one shown): the screen's menu refuses raw words.
        assertEquals(ActionOutcome.MenuShown, reply("2", null, showsMenu = true, typed))
        assertTrue(typed.isEmpty())
    }

    @Test
    fun wordsAreTypedWhereNoMenuShows() = runBlocking {
        val typed = mutableListOf<Input>()
        assertEquals(ActionOutcome.Replied, reply("go on", null, showsMenu = false, typed))
        assertEquals(2, typed.size)
    }
}
