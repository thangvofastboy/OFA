package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CheckpointsTest {
    @Test
    fun validatesCheckpointRestoreAndLessonEditArgs() {
        assertEquals(listOf("checkpoint", "restore", "0001700000000000"), checkpointRestoreArgs(" 0001700000000000 "))
        assertNull(checkpointRestoreArgs(""))
        assertNull(checkpointRestoreArgs("abc"))
        assertNull(checkpointRestoreArgs("1".repeat(33)))

        assertEquals(
            listOf("lessons", "edit", "2", "updated text", "--repo", "/src/app"),
            lessonEditArgs(2, " updated text ", " /src/app "),
        )
        assertNull(lessonEditArgs(0, "text", "/src/app"))
        assertNull(lessonEditArgs(1, "   ", "/src/app"))
        assertNull(lessonEditArgs(1, "text", ""))
    }

    @Test
    fun validatesGitRevisions() {
        assertEquals("main", validRevision(" main "))
        assertEquals("HEAD~2", validRevision("HEAD~2"))
        assertNull(validRevision(""))
        assertNull(validRevision("-n"))
        assertNull(validRevision("main branch"))
        assertNull(validRevision("main\n"))
        assertNull(validRevision("a".repeat(257)))
    }

    @Test
    fun transitionsRemoteConfirmSteps() {
        val words = listOf("checkpoint", "restore", "0001700000000000")
        val ask = Relayed.ConfirmRequired("t1", "On desk: Restore checkpoint", "desk", 60)
        assertEquals(ConfirmStep.Ask(words, ask) to null, nextConfirmStep(words, ask))

        val spent = Relayed.TicketSpent("expired")
        assertEquals(ConfirmStep.NeedsReask(words, "expired") to null, nextConfirmStep(words, spent))

        val changed = Relayed.TargetChanged("HEAD moved")
        assertEquals(ConfirmStep.NeedsReask(words, "HEAD moved") to null, nextConfirmStep(words, changed))

        assertEquals(ConfirmStep.Idle to null, nextConfirmStep(words, Relayed.Started("t1")))
        assertEquals(
            ConfirmStep.Idle to "confirm on pc",
            nextConfirmStep(words, Relayed.ConfirmOnComputer("confirm on pc")),
        )
    }
}
