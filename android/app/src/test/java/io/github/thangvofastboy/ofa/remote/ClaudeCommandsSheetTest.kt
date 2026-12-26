package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ClaudeCommandsSheetTest {
    private fun agent(pane: String, host: String, focused: Boolean = true, kind: String? = "claude") =
        Agent(pane, "w1", pane, null, "idle", focused = focused, hostId = host, kind = kind)

    private fun row(id: String, label: String, section: String, template: String, vararg slots: CommandSlot) =
        CommandRow(id, label, section, template, slots.toList(), CommandDanger.None, idleOnly = false, opensInPane = false)

    private val rows = listOf(
        row("a", "Thư mục cấu hình", "Cài đặt", "/profile folder"),
        row("b", "List profiles", "Profiles", "/profile list"),
        row("c", "Switch", "Profiles", "/profile swap {name}", CommandSlot.ProfileName("name")),
        row("d", "Threshold", "Auto", "/profile auto threshold {n}", CommandSlot.Number("n", 50, 99)),
    )

    @Test
    fun theTargetIsTheFocusedClaudeOnTheSelectedComputer() {
        val agents = Agents(
            emptyList(),
            listOf(agent("p1", "ssh:box"), agent("p2", "local"), agent("p3", "local", focused = false), agent("p4", "local", kind = "codex")),
            selectedHostId = "local",
        )
        assertEquals("p2", commandTarget(agents)?.paneId)
        assertEquals("p1", commandTarget(agents.copy(selectedHostId = "other"))?.paneId)
        assertNull(commandTarget(agents.copy(agents = listOf(agent("p4", "local", kind = "codex")))))
    }

    @Test
    fun searchIgnoresCaseAndVietnameseMarks() {
        assertEquals(listOf("a"), matchingRows(rows, "thu muc").map { it.id })
        assertEquals(listOf("b", "c"), matchingRows(rows, "PROFILES").map { it.id })
        assertEquals(listOf("d"), matchingRows(rows, "auto thr").map { it.id })
        assertEquals(rows, matchingRows(rows, "  "))
    }

    @Test
    fun sectionsFollowTheCatalogsOrder() {
        assertEquals(listOf("Cài đặt", "Profiles", "Auto"), commandSections(rows).map { it.first })
        assertEquals(listOf("b", "c"), commandSections(rows)[1].second.map { it.id })
    }

    @Test
    fun aFormNamesTheFirstSlotItCannotType() {
        val threshold = rows[3]
        assertEquals(listOf("80"), checkForm(threshold, listOf("80")).getOrThrow())
        val refused = checkForm(threshold, listOf("120")).exceptionOrNull() as FormRefused
        assertEquals(0 to SlotProblem.OutOfRange, refused.index to refused.problem)
        assertTrue(checkForm(rows[2], listOf("--force")).isFailure)
    }
}
