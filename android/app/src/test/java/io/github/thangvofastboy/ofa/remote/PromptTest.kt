package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PromptTest {
    private val rule = "─".repeat(40)

    @Test
    fun findsTheAgentsInputBoxAtTheBottom() {
        val screen = listOf("output", "more output", rule, "❯ ", rule, "  ? for shortcuts")
        assertEquals(2..4, inputBox(screen))
        val boxed = listOf("output", "╭" + "─".repeat(30) + "╮", "│ > hello", "╰" + "─".repeat(30) + "╯")
        assertEquals(1..3, inputBox(boxed))
    }

    @Test
    fun aRuleWithoutAPromptIsNotAnInputBox() {
        assertNull(inputBox(listOf("a", rule, "just text", rule)))
        assertNull(inputBox(listOf("no box here", "at all")))
    }

    @Test
    fun readsTheNumberedAnswersOfAQuestion() {
        val screen = listOf(
            "Do you want to make this edit?",
            "❯ 1. Yes",
            "  2. Yes, and don't ask again this session",
            "  3. No, and tell Claude what to do differently (esc)",
        )
        assertEquals(
            listOf(
                Choice(1, "Yes"),
                Choice(2, "Yes, and don't ask again this session"),
                Choice(3, "No, and tell Claude what to do differently (esc)"),
            ),
            choices(screen),
        )
    }

    @Test
    fun aLoneNumberedLineOrABrokenSequenceIsNoQuestion() {
        assertEquals(emptyList<Choice>(), choices(listOf("1. only one")))
        assertEquals(emptyList<Choice>(), choices(listOf("1. a", "3. c")))
    }

    @Test
    fun theInputBoxsSuggestionIsReadWithoutItsFrameOrPlaceholderWording() {
        assertEquals("refactor <filepath>", inputSuggestion(listOf("out", rule, "❯ Try \"refactor <filepath>\"", rule)))
        assertEquals("git status", inputSuggestion(listOf(rule, "> git status", rule)))
        assertEquals("line one\nline two", inputSuggestion(listOf(rule, "❯ line one", "  line two", rule)))
        assertNull(inputSuggestion(listOf(rule, "❯ ", rule)))
        assertNull(inputSuggestion(listOf("no box")))
    }
}
