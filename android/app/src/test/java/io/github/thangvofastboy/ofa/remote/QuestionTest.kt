package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class QuestionTest {
    private val read = JSONObject(
        """{"prompt":{"question":["Bash command","cargo test","Do you want to proceed?"],
           "choices":[{"number":1,"label":"Yes"},
                      {"number":2,"label":"Yes, and don't ask again for cargo","detail":"Saved for this folder"},
                      {"number":3,"label":"Type something.","text":true}],
           "selected":0}}""",
    )

    @Test
    fun aReadQuestionParsesWithItsChoices() {
        val question = read.toQuestion()!!
        assertEquals(listOf("Bash command", "cargo test", "Do you want to proceed?"), question.question)
        assertEquals(0, question.selected)
        assertEquals(listOf(1, 2, 3), question.choices.map { it.number })
        assertEquals("Saved for this folder", question.choices[1].detail)
        assertNull(question.choices[0].detail)
        assertTrue(question.choices[2].text)
        assertFalse(question.choices[0].text)
    }

    @Test
    fun noMenuOrAMalformedOneIsNull() {
        assertNull(JSONObject("""{"prompt":null}""").toQuestion())
        assertNull(JSONObject("""{}""").toQuestion())
        assertNull(JSONObject("""{"prompt":{"question":[],"choices":[],"selected":0}}""").toQuestion())
        assertNull(JSONObject("""{"prompt":{"question":[],"choices":[{"number":1,"label":"Yes"}],"selected":4}}""").toQuestion())
    }

    @Test
    fun theAnswerCarriesTheWholeQuestionAndWordsOnlyForAWordsChoice() {
        val question = read.toQuestion()!!
        val plain = answerBody(question, question.choices[1], "ignored")
        assertEquals(3, plain.getJSONArray("question").length())
        assertEquals(2, plain.getInt("number"))
        assertEquals("Yes, and don't ask again for cargo", plain.getString("label"))
        assertFalse(plain.has("text"))
        val words = answerBody(question, question.choices[2], "run the unit tests only")
        assertEquals("run the unit tests only", words.getString("text"))
    }

    @Test
    fun typedWordsMustBeOneShortLine() {
        assertTrue(answerFits("use git clean"))
        assertFalse(answerFits("   "))
        assertFalse(answerFits("one\nrm -rf /"))
        assertFalse(answerFits("x".repeat(MAX_ANSWER_BYTES + 1)))
    }

    @Test
    fun onlyAMissingRouteFallsBackToTheChips() {
        assertTrue(routeMissing(ApiError(404, "not_found", "Not found")))
        assertFalse(routeMissing(ApiError(409, "refused", "the question changed; look again")))
        assertFalse(routeMissing(ApiError(404, "no_reply", "The agent has no reply to read")))
        assertFalse(routeMissing(IllegalStateException()))
    }

    @Test
    fun thePathTakesOnlyAHerdrPaneId() {
        assertEquals("/api/agents/w1:p3/prompt", questionPath("w1:p3"))
        assertNull(questionPath("../etc"))
        assertNull(questionPath(""))
    }

    @Test
    fun theChipsWaitForTheScreenAfterAnAnswer() {
        assertTrue(chipsShown("r1", null))
        // The frame the answer went from still shows the menu the computer left.
        assertFalse(chipsShown("r1", "r1"))
        assertTrue(chipsShown("r2", "r1"))
    }
}
