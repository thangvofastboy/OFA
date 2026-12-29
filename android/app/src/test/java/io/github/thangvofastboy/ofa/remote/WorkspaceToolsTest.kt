package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class WorkspaceToolsTest {
    @Test
    fun renamablePaneBuildsTabTargetFromAgent() {
        val agent = Agent("p_42", "w_1", "worker", null, "idle", true, tabId = "t_2", hostId = "ssh-1")
        val target = renamablePane(agent)!!
        assertEquals("p_42", target.id)
        assertEquals("worker", target.label)
        assertEquals("ssh-1", target.hostId)
        assertNull(renamablePane(agent.copy(paneId = "")))
    }

    @Test
    fun noteArgBuildersValidateWorkspaceAndText() {
        assertEquals(listOf("notes", "get", "--workspace", "w_1"), noteGetArgs(" w_1 "))
        assertEquals(listOf("notes", "set", "keep this", "--workspace", "w_1"), noteSetArgs("w_1", "keep this"))
        assertEquals(listOf("notes", "clear", "--workspace", "w_1"), noteClearArgs("w_1"))
        assertNull(noteGetArgs("  "))
        assertNull(noteGetArgs("w\n1"))
        assertNull(noteSetArgs("w_1", "   "))
        assertNull(noteSetArgs("w_1", "x".repeat(16 * 1024 + 1)))
        assertNull(noteClearArgs(""))
    }

    @Test
    fun parseWorkspaceNoteHandlesPresentAndNullNotes() {
        val present = JSONObject().put("note", JSONObject().put("text", "Remember migration"))
        assertEquals("Remember migration", parseWorkspaceNote(Relayed.Ran(present)))
        assertEquals("", parseWorkspaceNote(Relayed.Ran(JSONObject().put("note", JSONObject.NULL))))
        assertEquals("", parseWorkspaceNote(Relayed.Ran(JSONObject())))
    }
}
