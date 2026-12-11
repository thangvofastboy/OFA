package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class QuestionTest {
    private fun agent(status: String) = Agent(
        paneId = "p1",
        workspaceId = "w1",
        label = "claude",
        title = null,
        status = status,
        focused = true,
    )

    @Test
    fun pollingStartsOnlyWhenBlockedOnlineAndSupported() {
        assertTrue(shouldPollPrompt(agent("blocked"), online = true, unsupported = false))
        assertFalse(shouldPollPrompt(agent("working"), online = true, unsupported = false))
        assertFalse(shouldPollPrompt(agent("blocked"), online = false, unsupported = false))
        assertFalse(shouldPollPrompt(agent("blocked"), online = true, unsupported = true))
        assertFalse(shouldPollPrompt(null, online = true, unsupported = false))
    }

    @Test
    fun textChoicesRequireNonBlankBoundedWords() {
        val plain = PromptChoice(number = 1, label = "Yes", detail = null, text = false)
        val freeform = PromptChoice(number = 3, label = "Type something.", detail = null, text = true)

        assertTrue(canSubmitChoice(plain, ""))
        assertFalse(canSubmitChoice(freeform, "   "))
        assertTrue(canSubmitChoice(freeform, "use SQLite"))
        assertFalse(canSubmitChoice(freeform, "a".repeat(4_097)))
    }

    @Test
    fun encodesQuestionAndChoiceIntoStrictChooseJson() {
        val prompt = AgentPrompt(
            question = listOf("Bash command", "rm -rf \"build\""),
            choices = listOf(
                PromptChoice(1, "Yes", null, false),
                PromptChoice(3, "Type something.", null, true),
            ),
            selected = 0,
        )
        assertEquals(
            "{\"question\":[\"Bash command\",\"rm -rf \\\"build\\\"\"],\"number\":1,\"label\":\"Yes\"}",
            encodeChooseJson(prompt, prompt.choices[0], null),
        )
        assertEquals(
            "{\"question\":[\"Bash command\",\"rm -rf \\\"build\\\"\"],\"number\":3,\"label\":\"Type something.\",\"text\":\"skip build\"}",
            encodeChooseJson(prompt, prompt.choices[1], "skip build"),
        )
    }
}
