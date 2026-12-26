package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

/**
 * The claude-swap, /mods and /tutien commands the computer offers the phone
 * (`GET /api/claude/commands`), a command previewed for one pane, and how its
 * failures read. The computer renders and checks every command; the checks here
 * only catch a mistake before a round trip.
 */

/** The longest message from the computer shown with a failure. */
private const val MAX_COMMAND_MESSAGE = 300

/** The most rows one group may list, so an odd answer cannot grow the sheet without bound. */
private const val MAX_COMMAND_ROWS = 200

/** How the phone confirms a command before it is typed. */
enum class CommandDanger {
    None,
    /** A plain confirm: it spends, keeps or changes something. */
    Confirm,
    /** Removes, replaces or updates something: a red confirm. */
    Destructive;

    companion object {
        /** An unknown word asks the most, so a newer computer's danger is never typed unasked. */
        fun of(name: String?): CommandDanger = when (name) {
            "none" -> None
            "confirm" -> Confirm
            else -> Destructive
        }
    }
}

/** One value a row fills in before it is typed. */
sealed interface CommandSlot {
    val name: String

    data class Choice(override val name: String, val options: List<String>) : CommandSlot
    data class Number(override val name: String, val min: Int, val max: Int) : CommandSlot
    data class Word(override val name: String) : CommandSlot
    /** A claude-swap profile name; the phone types it as a word. */
    data class ProfileName(override val name: String) : CommandSlot
    data class Prose(override val name: String, val max: Int) : CommandSlot
    /** The rest of a Custom command, words of the ASCII set separated by spaces. */
    data class Custom(override val name: String, val max: Int) : CommandSlot
}

data class CommandRow(
    val id: String,
    val label: String,
    val section: String,
    val template: String,
    val slots: List<CommandSlot>,
    val danger: CommandDanger,
    val idleOnly: Boolean,
    /** Opens a picker or board in Claude's pane, which then wants the keyboard there. */
    val opensInPane: Boolean,
) {
    val isCustom: Boolean get() = slots.any { it is CommandSlot.Custom }
}

data class CommandGroup(val id: String, val label: String, val prefix: String, val rows: List<CommandRow>)

data class CommandCatalog(val version: String, val groups: List<CommandGroup>)

/** A command the computer rendered and checked for one pane; [token] types exactly [text], once. */
data class CommandPreview(
    val text: String,
    val danger: CommandDanger,
    val host: String,
    val hostId: String,
    val tab: String,
    val token: String,
    val idleOnly: Boolean,
) {
    /** The token types the command; it stays out of logs and crash reports. */
    override fun toString(): String =
        "CommandPreview(text=$text, danger=$danger, host=$host, hostId=$hostId, tab=$tab, idleOnly=$idleOnly)"
}

internal fun JSONObject.toCommandCatalog(): CommandCatalog = CommandCatalog(
    version = text("version").orEmpty(),
    groups = (optJSONArray("groups") ?: JSONArray()).objects().map { group ->
        CommandGroup(
            id = group.text("id").orEmpty(),
            label = group.text("label").orEmpty(),
            prefix = group.text("prefix").orEmpty(),
            rows = (group.optJSONArray("rows") ?: JSONArray()).objects().take(MAX_COMMAND_ROWS).mapNotNull { it.toCommandRow() },
        )
    }.filter { it.id.isNotEmpty() },
)

/** A row, or null when the phone could not fill it in: a slot kind or surface this app does not know. */
internal fun JSONObject.toCommandRow(): CommandRow? {
    val id = text("id") ?: return null
    val slots = (optJSONArray("slots") ?: JSONArray()).objects().map { it.toCommandSlot() ?: return null }
    val opensInPane = when (text("surface")) {
        "inline" -> false
        "pane_interactive" -> true
        else -> return null
    }
    return CommandRow(
        id = id,
        label = text("label") ?: id,
        section = text("section").orEmpty(),
        template = text("template").orEmpty(),
        slots = slots,
        danger = CommandDanger.of(text("danger")),
        idleOnly = optBoolean("idle_only"),
        opensInPane = opensInPane,
    )
}

private fun JSONObject.toCommandSlot(): CommandSlot? {
    val name = text("name") ?: return null
    return when (text("kind")) {
        "choice" -> CommandSlot.Choice(name, (optJSONArray("options") ?: JSONArray()).strings().ifEmpty { return null })
        "number" -> CommandSlot.Number(name, optInt("min", 0), optInt("max", 0)).takeIf { it.min <= it.max }
        "word" -> CommandSlot.Word(name)
        "profile_name" -> CommandSlot.ProfileName(name)
        "prose" -> CommandSlot.Prose(name, optInt("max", 0)).takeIf { it.max > 0 }
        "custom" -> CommandSlot.Custom(name, optInt("max", 0)).takeIf { it.max > 0 }
        else -> null
    }
}

internal fun JSONObject.toCommandPreview(): CommandPreview = CommandPreview(
    text = text("text").orEmpty(),
    danger = CommandDanger.of(text("danger")),
    host = text("host").orEmpty(),
    hostId = text("host_id").orEmpty(),
    tab = text("tab").orEmpty(),
    token = text("token").orEmpty(),
    idleOnly = optBoolean("idle_only"),
)

internal fun previewBody(rowId: String, slots: List<String>, paneId: String, hostId: String?): JSONObject {
    val body = JSONObject().put("id", rowId).put("slots", JSONArray(slots)).put("pane_id", paneId)
    hostId?.let { body.put("host_id", it) }
    return body
}

/** Sending the preview's token with `confirmed` is the user's answer to the confirm the phone showed. */
internal fun sendBody(token: String, confirmed: Boolean): JSONObject =
    JSONObject().put("token", token).put("confirmed", confirmed)

private fun JSONArray.objects(): List<JSONObject> = (0 until length()).mapNotNull { optJSONObject(it) }

private fun JSONArray.strings(): List<String> = (0 until length()).mapNotNull { optString(it).takeIf(String::isNotEmpty) }

/** Why a value cannot be typed, found before asking the computer. */
enum class SlotProblem(val text: Int) {
    Empty(R.string.claude_cmd_slot_empty),
    NotAChoice(R.string.claude_cmd_slot_choice),
    NotANumber(R.string.claude_cmd_slot_number),
    OutOfRange(R.string.claude_cmd_slot_range),
    NotAWord(R.string.claude_cmd_slot_word),
    LeadingDash(R.string.claude_cmd_slot_dash),
    BadCharacter(R.string.claude_cmd_slot_character),
    TooLong(R.string.claude_cmd_slot_long),
}

/** Letters, digits, `.`, `_` and `-`: the only characters a word or a Custom command may carry. */
private fun Char.isWordChar(): Boolean = this in 'a'..'z' || this in 'A'..'Z' || this in '0'..'9' || this in "._-"

/**
 * The value as the computer would type it, trimmed as it trims it, or why it cannot be. Mirrors the
 * catalog's argument rules; a word that is a subcommand is still left to the computer to refuse.
 */
fun checkSlot(slot: CommandSlot, value: String): Result<String> = runCatching {
    when (slot) {
        is CommandSlot.Choice -> value.takeIf { it in slot.options } ?: fail(SlotProblem.NotAChoice)
        is CommandSlot.Number -> {
            if (value.isEmpty() || !value.all { it in '0'..'9' }) fail(SlotProblem.NotANumber)
            val number = value.toIntOrNull()?.takeIf { it in slot.min..slot.max } ?: fail(SlotProblem.OutOfRange)
            number.toString()
        }
        is CommandSlot.Word, is CommandSlot.ProfileName -> when {
            value.isEmpty() -> fail(SlotProblem.Empty)
            value.length > 64 || !value.all { it.isWordChar() } -> fail(SlotProblem.NotAWord)
            value.startsWith("-") -> fail(SlotProblem.LeadingDash)
            else -> value
        }
        is CommandSlot.Prose -> {
            val text = value.trim(' ')
            if (text.isEmpty()) fail(SlotProblem.Empty)
            if (text.any { it.isISOControl() || it in "\"\\@\u2028\u2029" }) fail(SlotProblem.BadCharacter)
            if (text.codePointCount(0, text.length) > slot.max) fail(SlotProblem.TooLong)
            text
        }
        is CommandSlot.Custom -> {
            // Counted in bytes, as the computer counts it; split on ASCII space alone, as it splits.
            if (value.toByteArray(Charsets.UTF_8).size > slot.max) fail(SlotProblem.TooLong)
            val words = value.split(' ').filter(String::isNotEmpty)
            if (words.isEmpty()) fail(SlotProblem.Empty)
            if (words.any { word -> !word.all { it.isWordChar() } }) fail(SlotProblem.NotAWord)
            words.joinToString(" ")
        }
    }
}

class SlotRefused(val problem: SlotProblem) : Exception(problem.name)

private fun fail(problem: SlotProblem): Nothing = throw SlotRefused(problem)

/** How a preview or send failure reads on the phone; null shows the computer's own message. */
fun commandFailureText(failure: ApiError): Int? = when (failure.code) {
    "stale_preview" -> R.string.claude_cmd_stale
    "unknown_token" -> R.string.claude_cmd_maybe_typed
    "partly_typed" -> R.string.claude_cmd_partly_typed
    "busy" -> R.string.claude_cmd_busy
    "not_claude" -> R.string.claude_cmd_not_claude
    "agent_blocked" -> R.string.claude_cmd_blocked
    "agent_busy" -> R.string.claude_cmd_agent_busy
    "host_desktop" -> R.string.claude_cmd_host_desktop
    else -> null
}

/** The computer's message for a failure, bounded. */
fun commandFailureMessage(failure: ApiError): String = failure.message.orEmpty().take(MAX_COMMAND_MESSAGE)

/**
 * Whether a command send that failed this way may still have typed it: as [mayHaveTyped] reads any
 * typing request, and also when the computer no longer knows the token, which a first send that
 * typed and lost its answer would have used. `busy` was refused before anything was queued.
 */
fun commandMayHaveTyped(failure: Exception): Boolean = when {
    failure is ApiError && failure.code == "unknown_token" -> true
    failure is ApiError && failure.code == "busy" -> false
    failure is TailnetNotReady -> false
    else -> mayHaveTyped(failure)
}

/** How the phone asks before typing a previewed command. */
enum class CommandConfirmation { None, Plain, Red }

/**
 * The confirm a command gets: the stricter of what the catalog row and the preview say, so a preview
 * that came back without danger never types a Custom or dangerous row unasked. Custom is always red.
 */
fun confirmationOf(row: CommandRow, preview: CommandPreview): CommandConfirmation = when {
    row.isCustom || row.danger == CommandDanger.Destructive || preview.danger == CommandDanger.Destructive -> CommandConfirmation.Red
    row.danger != CommandDanger.None || preview.danger != CommandDanger.None -> CommandConfirmation.Plain
    else -> CommandConfirmation.None
}
