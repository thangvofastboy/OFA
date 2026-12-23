package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatSendTest {
    /** A landed send as ChatTab applies it: the store first (sendText), then the field shown (its effect). */
    private fun land(sent: ChatInFlight, store: MutableMap<String, String>, pane: String?, field: String): String {
        val pane0 = sent.paneId
        if (pane0 != null && clearsStoredDraft(store[pane0].orEmpty(), sent)) store[pane0] = ""
        val landed = sent.copy(landed = true)
        return if (clearsField(pane, field, landed)) "" else field
    }

    @Test
    fun aDraftEditedAfterReturningMidSendSurvivesTheSendLanding() {
        val store = mutableMapOf("P" to "A")
        val sent = ChatInFlight("P", "A")
        // Left the tab mid-send, came back: the field restored "A", then the user typed "B", which was saved.
        store["P"] = "B"
        val field = land(sent, store, pane = "P", field = "B")
        assertEquals("B", field)
        assertEquals("B", store["P"])
    }

    @Test
    fun anUntouchedRestoredFieldIsClearedWhenTheSendLands() {
        val store = mutableMapOf("P" to "A")
        val field = land(ChatInFlight("P", "A"), store, pane = "P", field = "A")
        assertEquals("", field)
        assertEquals("", store["P"])
    }

    @Test
    fun landingWhileAnotherPaneIsFocusedLeavesThatPanesField() {
        val store = mutableMapOf("P" to "A", "P2" to "A")
        val field = land(ChatInFlight("P", "A"), store, pane = "P2", field = "A")
        assertEquals("A", field)
        assertEquals("", store["P"])
        assertEquals("A", store["P2"])
    }

    @Test
    fun onlyALandedSendClearsTheField() {
        assertFalse(clearsField("P", "A", ChatInFlight("P", "A")))
        assertTrue(clearsField("P", "A", ChatInFlight("P", "A", landed = true)))
        assertTrue(clearsField(null, "A", ChatInFlight(null, "A", landed = true)))
    }
}
