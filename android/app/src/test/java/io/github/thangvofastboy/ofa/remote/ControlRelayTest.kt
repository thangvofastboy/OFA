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

    @Test
    fun aConfirmAskIsShownAsDataAndATicketGoesBackWithTheWords() {
        val body = JSONObject().put("ticket", "ab12").put("text", "On desk: Quit\u001b OFA").put("host", "desk").put("expires_in", 60)
        assertEquals(Relayed.ConfirmRequired("ab12", "On desk: Quit  OFA", "desk", 60), refusal(428, "confirm_required", body))
        assertEquals(Relayed.Refused("confirm_required", "m"), refusal(428, "confirm_required", JSONObject().put("ticket", "../x").put("text", "t")))
        assertEquals("""{"args":["app","quit"],"ticket":"ab12"}""", controlBody(listOf("app", "quit"), "ab12").toString())
        assertEquals(Relayed.TicketSpent("m"), refusal(409, "ticket_expired"))
        assertEquals(Relayed.TicketSpent("m"), refusal(409, "ticket_mismatch"))
        assertEquals(Relayed.TargetChanged("m"), refusal(409, "target_changed"))
        assertEquals(Relayed.Failed("run_failed", "m"), refusal(502, "run_failed", JSONObject().put("ran", true)))
        assertEquals(Relayed.Started("ab12"), ran(JSONObject().put("started", "ab12").put("ran", true)))
        assertEquals(
            Relayed.Started("ab12", queued = true),
            ran(JSONObject().put("started", "ab12").put("ran", false).put("queued", true)),
        )
        assertEquals(JSONObject().put("tabs", 1).toString(), (ran(JSONObject().put("tabs", 1)) as Relayed.Ran).output.toString())
    }

    @Test
    fun parseControlReplySupportsObjectsArraysAndRejectsMalformedJson() {
        val obj = parseControlReply("""{"tabs":1}""") as Relayed.Ran
        assertEquals("""{"tabs":1}""", obj.output.toString())
        assertNull(obj.list)

        val arr = parseControlReply("""[{"id":"reviewer"}]""") as Relayed.Ran
        assertEquals(1, arr.list?.length())
        assertEquals("reviewer", arr.list?.getJSONObject(0)?.getString("id"))

        assertEquals(Relayed.Started("ab12"), parseControlReply("""{"started":"ab12","ran":true}"""))

        val blank = parseControlReply("   ") as Relayed.Ran
        assertEquals("{}", blank.output.toString())
        assertNull(blank.list)

        val nullReply = parseControlReply("null") as Relayed.Ran
        assertEquals("{}", nullReply.output.toString())
        assertNull(nullReply.list)

        val error = try {
            parseControlReply("not json")
            null
        } catch (failure: ApiError) {
            failure
        }
        assertEquals("bad_response", error?.code)
    }
}
