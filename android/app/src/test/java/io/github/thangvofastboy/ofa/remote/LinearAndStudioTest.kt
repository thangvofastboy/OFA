package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LinearAndStudioTest {
    private val backlog = LinearWorkflowState("s1", "Backlog", "backlog", null, 0.0)
    private val todo = LinearWorkflowState("s2", "Todo", "unstarted", null, 1.0)
    private val started = LinearWorkflowState("s3", "In Progress", "started", null, 2.0)
    private val review = LinearWorkflowState("s4", "In Review", "started", null, 3.0)
    private val done = LinearWorkflowState("s5", "Done", "completed", null, 4.0)
    private val canceled = LinearWorkflowState("s6", "Canceled", "canceled", null, 5.0)

    private fun issue(id: String, state: LinearWorkflowState, priority: Int = 2, assignee: String? = "Thang") =
        LinearIssue(
            id = id,
            identifier = "ENG-$id",
            title = "Issue $id",
            description = "Details for $id",
            priority = priority,
            state = state,
            assigneeName = assignee,
            creatorName = "Ada",
            labels = listOf("android"),
            url = null,
            updatedAt = null,
            teamId = "t1",
            teamKey = "ENG",
        )

    @Test
    fun validatesLinearKeyAndFormatsAuthHeader() {
        assertNull(validLinearKey(""))
        assertNull(validLinearKey("   "))
        assertNull(validLinearKey("bad key with space"))
        assertEquals("lin_api_abc123", validLinearKey("  lin_api_abc123 \n"))
        assertEquals("lin_api_abc123", linearAuthHeader("lin_api_abc123"))
        assertEquals("Bearer lin_oauth_xyz", linearAuthHeader("lin_oauth_xyz"))
    }

    @Test
    fun summarizesLinearProgressExcludingCanceledFromDenominator() {
        val issues = listOf(
            issue("1", backlog),
            issue("2", todo),
            issue("3", started),
            issue("4", done),
            issue("5", done),
            issue("6", canceled),
        )
        val summary = summarizeLinearIssues(issues)
        assertEquals(6, summary.total)
        assertEquals(1, summary.backlog)
        assertEquals(1, summary.todo)
        assertEquals(1, summary.inProgress)
        assertEquals(2, summary.done)
        assertEquals(1, summary.canceled)
        assertEquals(40, summary.completionPercent)
    }

    @Test
    fun filtersLinearIssuesByQueryStateAndAssignee() {
        val issues = listOf(
            issue("1", started, assignee = "Thang"),
            issue("2", done, assignee = "Alex"),
        )
        assertEquals(listOf("1"), filterLinearIssues(issues, "ENG-1", null, false, null).map { it.id })
        assertEquals(listOf("2"), filterLinearIssues(issues, "", "completed", false, null).map { it.id })
        assertEquals(listOf("1"), filterLinearIssues(issues, "", null, true, "thang").map { it.id })
    }

    @Test
    fun findsEarliestStateOfTypeAndFormatsDispatchPrompt() {
        val earliest = earliestStateOfType(listOf(review, started, todo), "started")
        assertEquals("s3", earliest?.id)
        val prompt = buildDispatchPrompt(issue("42", todo, priority = 1), extraNote = "Add unit tests")
        assertTrue(prompt.contains("ENG-42"))
        assertTrue(prompt.contains("P0"))
        assertTrue(prompt.contains("Add unit tests"))
        assertEquals("—", priorityLabel(0))
        assertEquals("P1", priorityLabel(2))
    }

    @Test
    fun movesAndDecodesOverviewCardsCleanly() {
        val initial = OverviewCard.entries.toList()
        val second = initial[1]
        val moved = moveCard(initial, second, -1)
        assertEquals(second, moved[0])
        assertEquals(initial[0], moved[1])

        // Boundary clamp keeps card in range.
        assertEquals(moved, moveCard(moved, second, -1))

        val decoded = decodeCardOrder("usage,unknown,health,usage")
        assertEquals(OverviewCard.Usage, decoded[0])
        assertEquals(OverviewCard.Health, decoded[1])
        assertEquals(OverviewCard.entries.size, decoded.size)
        assertEquals(OverviewCard.entries.size, decoded.distinct().size)
    }
}
