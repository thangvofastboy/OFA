package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class Phase4LogicTest {

    @Test
    fun parseMarkdownBlocksHandlesCodeFencesHeadingsAndBullets() {
        val raw = """
            # Title
            Intro paragraph line.

            - First **item**
            * Second `code`

            ```rust
            fn main() {
                println!("hi");
            }
            ```
        """.trimIndent()

        val blocks = parseMarkdownBlocks(raw)
        assertEquals(5, blocks.size)
        assertEquals(MarkdownBlock.Heading(1, "Title"), blocks[0])
        assertEquals(MarkdownBlock.Paragraph("Intro paragraph line."), blocks[1])
        assertEquals(MarkdownBlock.Bullet("First **item**"), blocks[2])
        assertEquals(MarkdownBlock.Bullet("Second `code`"), blocks[3])
        assertEquals(
            MarkdownBlock.Code("rust", "fn main() {\n    println!(\"hi\");\n}"),
            blocks[4],
        )
    }

    @Test
    fun promptQueueEnforcesFifoCapAndAutoDispatchTransition() {
        var q = PromptQueueState()
        for (i in 1..15) {
            q = q.enqueue("%1", "prompt-$i")
        }
        assertEquals(MAX_QUEUED_PROMPTS, q.items("%1").size)
        assertEquals("prompt-1", q.items("%1").first().text)

        val (first, qAfterPop) = q.popNext("%1")
        assertEquals("prompt-1", first?.text)
        assertEquals("prompt-2", qAfterPop.items("%1").first().text)

        val qAfterRemove = qAfterPop.removeAt("%1", 0)
        assertEquals("prompt-3", qAfterRemove.items("%1").first().text)

        assertTrue(PromptQueueState.shouldAutoDispatch("working", "done"))
        assertTrue(PromptQueueState.shouldAutoDispatch("working", "idle"))
        assertFalse(PromptQueueState.shouldAutoDispatch("idle", "done"))
        assertFalse(PromptQueueState.shouldAutoDispatch("working", "blocked"))
    }

    @Test
    fun quietHoursHandlesWrapAroundAndSameDayAndEqualBounds() {
        // Overnight 22:00 -> 07:00
        assertTrue(isQuietHour(22, 22, 7))
        assertTrue(isQuietHour(23, 22, 7))
        assertTrue(isQuietHour(0, 22, 7))
        assertTrue(isQuietHour(6, 22, 7))
        assertFalse(isQuietHour(7, 22, 7))
        assertFalse(isQuietHour(15, 22, 7))

        // Same-day 13:00 -> 15:00
        assertTrue(isQuietHour(13, 13, 15))
        assertTrue(isQuietHour(14, 13, 15))
        assertFalse(isQuietHour(15, 13, 15))
        assertFalse(isQuietHour(12, 13, 15))

        // Equal bounds disable quiet window
        assertFalse(isQuietHour(10, 10, 10))
    }

    @Test
    fun agentMuteAndQuietHoursFilterFleetNotices() {
        val blockedA = Agent("%1", "ws-a", "Agent A", "Title A", "blocked", false, stateSeq = 1L)
        val blockedB = Agent("%2", "ws-b", "Agent B", "Title B", "blocked", false, stateSeq = 2L)
        assertTrue(isAgentMuted(blockedA, mutedWorkspaces = setOf("ws-a"), mutedAgents = emptySet()))
        assertTrue(isAgentMuted(blockedB, mutedWorkspaces = emptySet(), mutedAgents = setOf("%2")))
        assertFalse(isAgentMuted(blockedB, mutedWorkspaces = setOf("ws-a"), mutedAgents = setOf("%1")))

        val server = Server("s1", "https://host:7878", "tok")
        val fleet = Fleet()
            .next(listOf(server), emptyMap(), 0, 0)
            .next(listOf(server), mapOf(server to Poll.Done(Agents(emptyList(), listOf(blockedA, blockedB)), emptyList())), 0, 1)

        val mutedRound = fleet.notices(
            before = emptySet(),
            abilities = emptyMap(),
            locked = false,
            sdkBelow31 = false,
            mutedAgents = setOf("%1"),
        )
        assertEquals(listOf("%2"), mutedRound.show.map { it.paneId })

        val quietRound = fleet.notices(
            before = emptySet(),
            abilities = emptyMap(),
            locked = false,
            sdkBelow31 = false,
            quietNow = true,
        )
        assertTrue(quietRound.show.isEmpty())
    }

    @Test
    fun healthHistoryCapsAtMaxSamplesAndFlagsOverloadAndDisk() {
        var history = HealthHistory()
        for (i in 1..30) {
            history = history.append(
                Health(
                    cpu = i.toDouble(),
                    memoryUsed = i.toLong(),
                    memoryTotal = 100L,
                    diskPercent = 50.0,
                ),
            )
        }
        assertEquals(MAX_HEALTH_HISTORY, history.cpu.size)
        assertEquals(7f, history.cpu.first())
        assertEquals(30f, history.cpu.last())

        val ok = Health(cpu = 20.0, memoryUsed = 40, memoryTotal = 100, diskPercent = 60.0)
        assertFalse(isDiskHigh(ok))
        assertFalse(isSystemOverloaded(ok))

        val highDisk = ok.copy(diskPercent = 85.0)
        assertTrue(isDiskHigh(highDisk))
        assertFalse(isSystemOverloaded(highDisk))

        val highCpu = ok.copy(cpu = 95.0)
        assertTrue(isSystemOverloaded(highCpu))
    }
}
