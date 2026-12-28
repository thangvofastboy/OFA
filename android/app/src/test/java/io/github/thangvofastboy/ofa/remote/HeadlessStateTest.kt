package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HeadlessStateTest {
    @Test
    fun the_overview_says_when_the_computer_waits_for_login() {
        assertTrue(JSONObject("""{"login": "waiting", "waiting": 0}""").toOverview().waitingForLogin)
        assertFalse(JSONObject("""{"waiting": 0}""").toOverview().waitingForLogin)
        assertFalse(JSONObject("""{"login": "other"}""").toOverview().waitingForLogin)
    }

    @Test
    fun the_header_leads_with_the_badge_only_while_waiting() {
        val waiting = JSONObject("""{"login": "waiting"}""").toOverview()
        assertEquals("Waiting · 10.0.0.2", headerSubtitle("10.0.0.2", waiting, "Waiting"))
        assertEquals("10.0.0.2", headerSubtitle("10.0.0.2", waiting.copy(waitingForLogin = false), "Waiting"))
        assertEquals("10.0.0.2", headerSubtitle("10.0.0.2", null, "Waiting"))
    }

    @Test
    fun a_refusal_until_login_is_said_in_the_phones_words() {
        val messages = Messages("a", "c", "q", "p", "unreachable", "waits for login")
        val refused = ApiError(503, WAITING_FOR_LOGIN, "The computer is waiting for its user to log in")
        assertEquals("waits for login", messages.describe(refused))
        assertEquals("busy", messages.describe(ApiError(503, "busy", "busy")))
    }
}
