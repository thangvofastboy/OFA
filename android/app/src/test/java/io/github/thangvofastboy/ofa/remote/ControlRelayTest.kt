package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ControlRelayTest {
    private fun refusal(status: Int, code: String?, extra: JSONObject = JSONObject()) =
        relayed(ApiError(status, code, "m", extra.put("error", code)))

    @Test
    fun theBodyIsTheWordsWithinTheComputersBounds() {
        assertEquals("""{"args":["tab","list"]}""", controlBody(listOf("tab", "list")).toString())
        assertNull(controlBody(emptyList()))
        assertNull(controlBody(List(MAX_CONTROL_WORDS + 1) { "x" }))
        assertNull(controlBody(listOf("a".repeat(MAX_CONTROL_BODY))))
    }

    @Test
    fun eachRefusalIsTyped() {
        assertEquals(Relayed.UseTypedRoute("m"), refusal(403, "use_typed_route"))
        assertEquals(Relayed.ConfirmOnComputer("m"), refusal(403, "confirm_on_computer"))
        assertEquals(Relayed.NeedsApproval, refusal(403, "needs_approval"))
        assertEquals(Relayed.NotNow("m"), refusal(503, "waiting_for_login"))
        assertEquals(Relayed.NotNow("m"), refusal(503, "switching"))
        assertEquals(Relayed.NeedsTerminal("terminal_secret", "m"), refusal(403, "terminal_secret"))
        assertEquals(Relayed.NeedsTerminal("terminal_disabled", "m"), refusal(403, "terminal_disabled"))
        assertEquals(Relayed.BadCommand("m"), refusal(400, "bad_command"))
        assertEquals(Relayed.BadCommand("m"), refusal(413, "too_large"))
        assertEquals(Relayed.Failed("not_found", "m"), refusal(422, "rejected", JSONObject().put("code", "not_found")))
        assertEquals(Relayed.Refused("remote_family", "m"), refusal(403, "remote_family"))
        assertEquals(Relayed.NotNow("m"), refusal(503, "unknown"))
    }
}
