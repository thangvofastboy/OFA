package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ClaudeCommandsApiTest {
    private val catalog = JSONObject(
        """{"version": "abc", "groups": [
            {"id": "mods", "label": "Mods", "prefix": "/mods", "rows": [
              {"id": "mods.todo_add", "label": "Add a TODO", "section": "Notes", "template": "/mods todo {text}",
               "slots": [{"name": "text", "kind": "prose", "max": 200}], "danger": "confirm",
               "idle_only": false, "surface": "pane_interactive"},
              {"id": "mods.custom", "label": "Custom", "section": "Custom", "template": "/mods {rest}",
               "slots": [{"name": "rest", "kind": "custom", "max": 200}], "danger": "destructive",
               "idle_only": false, "surface": "inline"},
              {"id": "mods.future", "label": "New", "section": "", "template": "/mods new {x}",
               "slots": [{"name": "x", "kind": "colour"}], "danger": "none", "surface": "inline"},
              {"id": "mods.web", "label": "Web", "section": "", "template": "/mods web",
               "slots": [], "danger": "none", "surface": "host_desktop"}
            ]},
            {"id": "profile", "label": "Profile", "prefix": "/profile", "rows": [
              {"id": "profile.auto_threshold", "label": "Threshold", "section": "Auto", "template": "/profile auto threshold {n}",
               "slots": [{"name": "n", "kind": "number", "min": 50, "max": 99}], "danger": "none",
               "idle_only": true, "surface": "inline"},
              {"id": "profile.newer", "label": "Newer", "section": "", "template": "/profile x",
               "slots": [], "danger": "explosive", "surface": "inline"}
            ]}
        ]}""",
    ).toCommandCatalog()

    private fun rows(group: Int) = catalog.groups[group].rows

    @Test
    fun theCatalogKeepsTheRowsThePhoneCanFillIn() {
        assertEquals("abc", catalog.version)
        assertEquals(listOf("mods", "profile"), catalog.groups.map { it.id })
        // A slot kind this app does not know, and a computer-only row, are left out.
        assertEquals(listOf("mods.todo_add", "mods.custom"), rows(0).map { it.id })
        val todo = rows(0)[0]
        assertTrue(todo.opensInPane)
        assertEquals(CommandDanger.Confirm, todo.danger)
        assertEquals(CommandSlot.Prose("text", 200), todo.slots.single())
        assertTrue(rows(0)[1].isCustom)
        assertFalse(todo.isCustom)
        val threshold = rows(1)[0]
        assertEquals(CommandSlot.Number("n", 50, 99), threshold.slots.single())
        assertTrue(threshold.idleOnly)
    }

    @Test
    fun anUnknownDangerAsksTheMost() {
        assertEquals(CommandDanger.Destructive, rows(1)[1].danger)
        assertEquals(CommandDanger.Destructive, CommandDanger.of(null))
        assertEquals(CommandDanger.None, CommandDanger.of("none"))
    }

    @Test
    fun aPreviewAndItsSendCarryWhatTheComputerAsks() {
        val preview = JSONObject(
            """{"danger": "destructive", "host": "Laptop", "host_id": "local", "idle_only": false,
                "tab": "main", "text": "/mods x", "token": "0123456789abcdef0123456789abcdef"}""",
        ).toCommandPreview()
        assertEquals(CommandDanger.Destructive, preview.danger)
        assertEquals("Laptop" to "main", preview.host to preview.tab)
        assertEquals("local", preview.hostId)
        val body = previewBody("mods.custom", listOf("x"), "w1:p1", "local")
        assertEquals("mods.custom", body.getString("id"))
        assertEquals("x", body.getJSONArray("slots").getString(0))
        assertEquals("w1:p1" to "local", body.getString("pane_id") to body.getString("host_id"))
        assertFalse(previewBody("a", emptyList(), "p", null).has("host_id"))
        val send = sendBody(preview.token, confirmed = true)
        assertEquals(preview.token, send.getString("token"))
        assertTrue(send.getBoolean("confirmed"))
    }

    private fun problem(slot: CommandSlot, value: String): SlotProblem? =
        (checkSlot(slot, value).exceptionOrNull() as SlotRefused?)?.problem

    @Test
    fun aCustomCommandKeepsToTheAsciiWords() {
        val custom = CommandSlot.Custom("rest", 20)
        assertEquals("delete x --force", checkSlot(custom, "  delete  x --force ").getOrThrow())
        assertEquals(SlotProblem.Empty, problem(custom, "   "))
        // A space JavaScript splits on but this check does not would carry a second word past the computer's list.
        assertEquals(SlotProblem.NotAWord, problem(custom, "list\u00a0api-key"))
        assertEquals(SlotProblem.NotAWord, problem(custom, "list\ufeffapi-key"))
        assertEquals(SlotProblem.NotAWord, problem(custom, "list\tx"))
        assertEquals(SlotProblem.NotAWord, problem(custom, "đổi"))
        assertEquals(SlotProblem.TooLong, problem(custom, "a".repeat(21)))
    }

    @Test
    fun aWordIsOneArgument() {
        val word = CommandSlot.Word("name")
        assertEquals("work-2", checkSlot(word, "work-2").getOrThrow())
        assertEquals(SlotProblem.LeadingDash, problem(word, "--force"))
        assertEquals(SlotProblem.NotAWord, problem(word, "a b"))
        assertEquals(SlotProblem.NotAWord, problem(word, "a".repeat(65)))
        assertEquals(SlotProblem.Empty, problem(CommandSlot.ProfileName("name"), ""))
    }

    @Test
    fun proseIsOnePlainLineCountedInCharacters() {
        val prose = CommandSlot.Prose("text", 3)
        assertEquals("ề ề", checkSlot(prose, " ề ề ").getOrThrow())
        assertEquals(SlotProblem.TooLong, problem(prose, "ềềềề"))
        for (refused in listOf("a\"b", "a\\", "@f", "a\nb", "a\u2028")) {
            assertEquals(refused, SlotProblem.BadCharacter, problem(CommandSlot.Prose("text", 200), refused))
        }
    }

    @Test
    fun aNumberAndAChoiceStayInTheirBounds() {
        val number = CommandSlot.Number("n", 50, 99)
        assertEquals("80", checkSlot(number, "80").getOrThrow())
        assertEquals(SlotProblem.OutOfRange, problem(number, "100"))
        assertEquals(SlotProblem.OutOfRange, problem(number, "99999999999"))
        assertEquals(SlotProblem.NotANumber, problem(number, "-5"))
        assertEquals(SlotProblem.NotANumber, problem(number, ""))
        val choice = CommandSlot.Choice("state", listOf("on", "off"))
        assertEquals("off", checkSlot(choice, "off").getOrThrow())
        assertEquals(SlotProblem.NotAChoice, problem(choice, "ON"))
    }

    @Test
    fun failuresReadAsWhatToDoNext() {
        assertEquals(R.string.claude_cmd_stale, commandFailureText(ApiError(409, "stale_preview", "m")))
        assertEquals(R.string.claude_cmd_maybe_typed, commandFailureText(ApiError(404, "unknown_token", "m")))
        assertEquals(R.string.claude_cmd_partly_typed, commandFailureText(ApiError(500, "partly_typed", "m")))
        assertEquals(R.string.claude_cmd_busy, commandFailureText(ApiError(503, "busy", "m")))
        assertEquals(R.string.claude_cmd_blocked, commandFailureText(ApiError(409, "agent_blocked", "m")))
        // The computer's own words for a refusal the phone has no text for.
        val excluded = ApiError(403, "excluded", "x".repeat(500))
        assertNull(commandFailureText(excluded))
        assertEquals(300, commandFailureMessage(excluded).length)
    }

    @Test
    fun aLostAnswerMayHaveTypedTheCommand() {
        assertTrue(commandMayHaveTyped(java.net.SocketTimeoutException("read")))
        assertTrue(commandMayHaveTyped(ApiError(404, "unknown_token", "m")))
        assertTrue(commandMayHaveTyped(ApiError(500, "partly_typed", "m")))
        assertFalse(commandMayHaveTyped(NotSent(java.io.IOException("refused"))))
        assertFalse(commandMayHaveTyped(TailnetNotReady("starting")))
        assertFalse(commandMayHaveTyped(ApiError(409, "agent_blocked", "m")))
        assertFalse(commandMayHaveTyped(ApiError(503, "busy", "m")))
        // The window may still run a job the computer gave up waiting for.
        assertTrue(commandMayHaveTyped(ApiError(503, "unavailable", "m")))
    }

    @Test
    fun aPreviewNeverPrintsItsToken() {
        val preview = CommandPreview("/mods x", CommandDanger.None, "h", "local", "t", "0123456789abcdef0123456789abcdef", false)
        assertFalse(preview.toString().contains(preview.token))
        assertTrue(preview.toString().contains("/mods x"))
    }

    private fun row(danger: CommandDanger, vararg slots: CommandSlot) =
        CommandRow("r", "R", "", "/mods r", slots.toList(), danger, idleOnly = false, opensInPane = false)

    private fun preview(danger: CommandDanger) =
        CommandPreview("/mods r", danger, "h", "local", "t", "0123456789abcdef0123456789abcdef", false)

    @Test
    fun theStricterOfRowAndPreviewDecidesTheConfirm() {
        assertEquals(CommandConfirmation.None, confirmationOf(row(CommandDanger.None), preview(CommandDanger.None)))
        // A preview that came back without danger still asks for a row the catalog marks.
        assertEquals(CommandConfirmation.Plain, confirmationOf(row(CommandDanger.Confirm), preview(CommandDanger.None)))
        assertEquals(CommandConfirmation.Red, confirmationOf(row(CommandDanger.Destructive), preview(CommandDanger.None)))
        assertEquals(CommandConfirmation.Red, confirmationOf(row(CommandDanger.None), preview(CommandDanger.Destructive)))
        assertEquals(CommandConfirmation.Plain, confirmationOf(row(CommandDanger.None), preview(CommandDanger.Confirm)))
        // Custom is always red, whatever either says.
        val custom = row(CommandDanger.None, CommandSlot.Custom("rest", 200))
        assertEquals(CommandConfirmation.Red, confirmationOf(custom, preview(CommandDanger.None)))
    }
}
