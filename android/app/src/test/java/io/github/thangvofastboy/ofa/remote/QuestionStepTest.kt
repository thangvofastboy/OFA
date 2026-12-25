package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class QuestionStepTest {
    private fun prompt(step: String?): AgentQuestion {
        val stepField = step?.let { ",\"step\":$it" }.orEmpty()
        return JSONObject(
            """{"prompt":{"question":["←  ☐ Color  ☐ Size  ✔ Submit  →","Which color?"],
               "choices":[{"number":1,"label":"Red"},{"number":2,"label":"Blue"}],
               "selected":0$stepField}}""",
        ).toQuestion()!!
    }

    @Test
    fun aStepParsesWhenTheComputerSendsOne() {
        val step = prompt("""{"index":1,"total":2,"header":"Color"}""").step
        assertEquals(QuestionStep(1, 2, "Color", false), step)
    }

    @Test
    fun theReviewScreenHasNoIndex() {
        assertEquals(QuestionStep(null, 2, null, true), prompt("""{"total":2,"review":true}""").step)
    }

    @Test
    fun anOlderComputerSendsNoStep() {
        assertNull(prompt(null).step)
        assertNull(prompt("""{"index":3,"total":0}""").step)
        // An index outside the total is unknown, not trusted.
        assertNull(prompt("""{"index":5,"total":2}""").step!!.index)
    }

    @Test
    fun theAnsweredQuestionIsNeverTakenForTheNext() {
        val first = prompt("""{"index":1,"total":2,"header":"Color"}""")
        assertTrue(stillAnswered(first, first.copy()))
        val second = first.copy(question = listOf("←  ☒ Color  ☐ Size  ✔ Submit  →", "Which size?"))
        assertFalse(stillAnswered(first, second))
        // A moved highlight is still the question answered: a second tap would land on the next one.
        assertTrue(stillAnswered(first, first.copy(selected = 1)))
        assertTrue(sameQuestion(first, first.copy(selected = 1)))
        // A changed choice (a multi-select tick) is a change.
        val ticked = first.copy(choices = listOf(first.choices[0].copy(label = "[✔] Red"), first.choices[1]))
        assertFalse(stillAnswered(first, ticked))
        assertFalse(stillAnswered(first, null))
        assertFalse(stillAnswered(null, first))
    }

    @Test
    fun aStoredNotificationQuestionKeepsItsStep() {
        val first = prompt("""{"index":1,"total":2,"header":"Color"}""")
        assertEquals(first.step, decodeQuestion(encodeQuestion(first))!!.step)
        assertNull(decodeQuestion(encodeQuestion(first.copy(step = null)))!!.step)
    }

    @Test
    fun theCardHidesTheTabBarButSendsItBack() {
        val first = prompt("""{"index":1,"total":2,"header":"Color"}""")
        assertEquals(listOf("Which color?"), shownLines(first))
        assertEquals(first.question, prompt(null).let(::shownLines))
        assertEquals(first.question, answerBody(first, first.choices[0], null).getJSONArray("question").let { a -> (0 until a.length()).map(a::getString) })
    }

    @Test
    fun aQuestionChangedUnderItsNoticeRedrawsOnlyThatNotice() {
        val blocked = NoticeKey(NoticeKind.BLOCKED, "pc", "p1")
        val other = NoticeKey(NoticeKind.BLOCKED, "pc", "p2")
        val proposal = NoticeKey(NoticeKind.PROPOSAL, "pc", "p1")
        assertEquals(setOf(blocked), movedQuestions(listOf(blocked, other, proposal), setOf("pc" to "p1")))
        assertTrue(movedQuestions(listOf(blocked), emptySet()).isEmpty())
    }

    @Test
    fun aNoticeQuestionChangesOnlyWhenItsQuestionDoes() {
        val first = prompt("""{"index":1,"total":2,"header":"Color"}""")
        assertFalse(questionChanged(null, null))
        assertFalse(questionChanged(first, first.copy(selected = 1)))
        assertTrue(questionChanged(first, null))
        assertTrue(questionChanged(null, first))
        assertTrue(questionChanged(first, first.copy(question = listOf("Which size?"))))
    }

    @Test
    fun aCountdownIsReadWhenTheComputerSendsOne() {
        val json = JSONObject(
            """{"prompt":{"question":["Q?"],"choices":[{"number":1,"label":"A"}],"selected":0,"auto_continue_secs":12}}""",
        )
        assertEquals(12, json.toQuestion()!!.autoContinueSecs)
        assertNull(prompt(null).autoContinueSecs)
    }
}
