package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class LinearEnhancementsTest {
    private val stOpen = LinearWorkflowState("s1", "Todo", "unstarted", null, 1.0)
    private val stProg = LinearWorkflowState("s2", "In Progress", "started", null, 2.0)
    private val stDone = LinearWorkflowState("s3", "Done", "completed", null, 3.0)

    private val issues = listOf(
        LinearIssue("1", "ENG-1", "API auth", null, 1, stProg, "Ada", "Bob", emptyList(), null, null, "t-eng", "ENG", "p-core", "Core"),
        LinearIssue("2", "ENG-2", "Fix UI", null, 2, stOpen, null, "Bob", emptyList(), null, null, "t-eng", "ENG", "p-core", "Core"),
        LinearIssue("3", "OPS-3", "Deploy", null, 3, stDone, "Grace", "Ada", emptyList(), null, null, "t-ops", "OPS", "p-infra", "Infra"),
        LinearIssue("4", "OPS-4", "Docs", null, 0, stOpen, "Ada", "Ada", emptyList(), null, null, "t-ops", "OPS", null, null),
    )

    private val projects = listOf(
        LinearProject("p-core", "Core", "started", 0.5, null, "Ada", listOf("t-eng")),
        LinearProject("p-infra", "Infra", "started", 0.9, null, "Grace", listOf("t-ops")),
    )

    @Test
    fun filtersByTeamsAssigneeUnassignedProjectAndPriority() {
        assertEquals(listOf("3", "4"), filterLinearIssues(issues, "", null, false, null, teamIds = setOf("t-ops")).map { it.id })
        assertEquals(listOf("2"), filterLinearIssues(issues, "", null, false, null, assigneeFilter = "__unassigned__").map { it.id })
        assertEquals(listOf("1", "4"), filterLinearIssues(issues, "", null, false, "Ada", assigneeFilter = "__mine__").map { it.id })
        assertEquals(listOf("1", "2"), filterLinearIssues(issues, "", null, false, null, projectId = "p-core").map { it.id })
        assertEquals(listOf("4"), filterLinearIssues(issues, "", null, false, null, projectId = "__none__").map { it.id })
        assertEquals(listOf("1"), filterLinearIssues(issues, "", null, false, null, priority = 1).map { it.id })
    }

    @Test
    fun summarizesProjectsScopedBySelectedTeamsAndQuery() {
        val all = summarizeLinearProjects(projects, issues, teamIds = emptySet())
        assertEquals(listOf("p-core", "p-infra"), all.map { it.project.id })
        assertEquals(2, all[0].total)
        assertEquals(1, all[0].active)
        assertEquals(0, all[0].done)

        val ops = summarizeLinearProjects(projects, issues, teamIds = setOf("t-ops"))
        assertEquals(listOf("p-infra"), ops.map { it.project.id })
        assertEquals(100, ops[0].percent)
    }

    @Test
    fun encodesAndDecodesPersistedTeamIdsSafely() {
        val encoded = encodeLinearTeamIds(setOf("t-ops", " ", "t-eng", "t-ops"))
        assertEquals(setOf("t-eng", "t-ops"), decodeLinearTeamIds(encoded))
        assertEquals(emptySet<String>(), decodeLinearTeamIds(null))
        assertEquals(emptySet<String>(), decodeLinearTeamIds("not json"))
        assertEquals(emptySet<String>(), decodeLinearTeamIds("[\"\", \"  \"]"))
    }

    @Test
    fun resolvesAndTogglesTeamSelectionsWithFallbackAndMinimumOne() {
        val eng = LinearTeam("t-eng", "ENG", "Engineering", emptyList(), null)
        val ops = LinearTeam("t-ops", "OPS", "Operations", emptyList(), null)
        val teams = listOf(eng, ops)

        assertEquals(setOf("t-ops"), resolveLinearTeamSelection(setOf("t-ops", "t-deleted"), teams))
        assertEquals(setOf("t-eng"), resolveLinearTeamSelection(setOf("t-deleted"), teams))
        assertEquals(setOf("t-eng"), resolveLinearTeamSelection(emptySet(), teams))
        assertEquals(emptySet<String>(), resolveLinearTeamSelection(setOf("t-eng"), emptyList()))

        val both = toggleLinearTeamSelection(setOf("t-eng"), "t-ops")
        assertEquals(setOf("t-eng", "t-ops"), both)
        val backToOps = toggleLinearTeamSelection(both, "t-eng")
        assertEquals(setOf("t-ops"), backToOps)
        assertEquals(setOf("t-ops"), toggleLinearTeamSelection(backToOps, "t-ops"))
    }
}
