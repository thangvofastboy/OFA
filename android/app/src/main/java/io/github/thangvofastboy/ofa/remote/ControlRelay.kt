package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

/** The most words one command may have, as the computer takes them. */
internal const val MAX_CONTROL_WORDS = 64

/** The most bytes the request body may have. */
internal const val MAX_CONTROL_BODY = 4096

/**
 * What the computer did with an `ofa` command sent to `/api/control`. The computer classifies the words:
 * nothing here confirms anything, and what needs a confirm is answered [ConfirmOnComputer].
 */
sealed interface Relayed {
    /** The command ran; [output] is its JSON object output, or [list] when it returned a top-level JSON array. */
    data class Ran(val output: JSONObject, val list: JSONArray? = null) : Relayed

    /**
     * A confirmed action ran on the computer, or, when [queued], was handed to Herdr, which has not answered yet.
     */
    data class Started(val id: String, val queued: Boolean = false) : Relayed

    /**
     * The computer lets this phone confirm the action itself: show [text], which names the computer and the
     * exact action, and on yes send the same words again with [ticket] within [expiresIn] seconds.
     */
    data class ConfirmRequired(val ticket: String, val text: String, val host: String, val expiresIn: Int) : Relayed

    /** The confirmation expired, was used, or was for another command: ask again, nothing ran. */
    data class TicketSpent(val message: String) : Relayed

    /** What the confirmation named changed since; nothing ran. */
    data class TargetChanged(val message: String) : Relayed

    /** The command has its own screen with a confirm on the phone; use that instead. */
    data class UseTypedRoute(val message: String) : Relayed

    /** The command needs a confirm in OFA on the computer. */
    data class ConfirmOnComputer(val message: String) : Relayed

    /** The computer has not approved this phone yet. */
    data object NeedsApproval : Relayed

    /** Nobody is logged in on the computer, or it is switching to the display. */
    data class NotNow(val message: String) : Relayed

    /** The command types into a terminal: turn terminal control on there, and give the secret key. */
    data class NeedsTerminal(val code: String, val message: String) : Relayed

    /** The words are not a command the computer runs, or are too long. */
    data class BadCommand(val message: String) : Relayed

    /** The command ran and failed, with the computer's [code] for why. */
    data class Failed(val code: String?, val message: String) : Relayed

    /** The computer will not run this command for a phone; [reason] says why. */
    data class Refused(val reason: String?, val message: String) : Relayed
}

/** The body for `words`, with the [ticket] a confirm gave, or null when the computer would refuse it unread. */
internal fun controlBody(words: List<String>, ticket: String? = null): JSONObject? {
    if (words.isEmpty() || words.size > MAX_CONTROL_WORDS) return null
    val body = JSONObject().put("args", JSONArray(words))
    if (ticket != null) body.put("ticket", ticket)
    return body.takeIf { it.toString().toByteArray().size <= MAX_CONTROL_BODY }
}

/** What a refusal of `/api/control` means. */
internal fun relayed(failure: ApiError): Relayed {
    val message = failure.message ?: "HTTP ${failure.status}"
    return when (failure.code) {
        "confirm_required" -> confirmRequired(failure.body) ?: Relayed.Refused(failure.code, message)
        "ticket_expired", "ticket_mismatch" -> Relayed.TicketSpent(message)
        "target_changed" -> Relayed.TargetChanged(message)
        "use_typed_route" -> Relayed.UseTypedRoute(message)
        "confirm_on_computer" -> Relayed.ConfirmOnComputer(message)
        "needs_approval" -> Relayed.NeedsApproval
        "waiting_for_login", "switching", "closed_until_login" -> Relayed.NotNow(message)
        "terminal_disabled", "terminal_network", "terminal_secret", "secret_required" ->
            Relayed.NeedsTerminal(failure.code, message)
        "bad_command", "bad_request", "too_large" -> Relayed.BadCommand(message)
        "rejected" -> Relayed.Failed(failure.body?.optString("code")?.takeIf { it.isNotEmpty() }, message)
        "run_failed" -> Relayed.Failed(failure.code, message)
        else -> if (failure.status == 503) Relayed.NotNow(message) else Relayed.Refused(failure.code, message)
    }
}

private const val MAX_CONFIRM_TEXT = 512
private val TICKET = Regex("[A-Za-z0-9]{1,64}")

/** A `confirm_required` answer, its text shown as data: bounded, control characters replaced. */
private fun confirmRequired(body: JSONObject?): Relayed.ConfirmRequired? {
    val ticket = body?.optString("ticket")?.takeIf { TICKET.matches(it) } ?: return null
    val text = body.optString("text").map { if (it.isISOControl()) ' ' else it }.joinToString("").take(MAX_CONFIRM_TEXT)
    if (text.isBlank()) return null
    return Relayed.ConfirmRequired(ticket, text, body.optString("host"), body.optInt("expires_in", 60))
}

/** What a success of `/api/control` means: a confirmed action started or was queued, or a command's output. */
internal fun ran(output: JSONObject): Relayed =
    if (output.optBoolean("ran") && output.has("started")) Relayed.Started(output.optString("started"))
    else if (output.optBoolean("queued") && output.has("started")) Relayed.Started(output.optString("started"), queued = true)
    else Relayed.Ran(output)

/** Parses the raw JSON text returned by `/api/control`, supporting both objects and top-level arrays. */
internal fun parseControlReply(text: String, status: Int = 200): Relayed {
    val trimmed = text.trim()
    if (trimmed.isEmpty() || trimmed == "null") return Relayed.Ran(JSONObject())
    if (trimmed.startsWith("[")) {
        return runCatching { Relayed.Ran(JSONObject(), JSONArray(trimmed)) }.getOrElse {
            throw ApiError(status, "bad_response", "The computer sent a reply this app cannot read")
        }
    }
    return runCatching { ran(JSONObject(trimmed)) }.getOrElse {
        throw ApiError(status, "bad_response", "The computer sent a reply this app cannot read")
    }
}

/**
 * Runs `ofa WORDS` on the computer behind `api`, sending `secret` for terminal commands and confirms, and the
 * [ticket] once the user said yes to a [Relayed.ConfirmRequired].
 */
suspend fun runControl(api: Api, words: List<String>, secret: String?, ticket: String? = null): Relayed {
    val body = controlBody(words, ticket) ?: return Relayed.BadCommand("Send 1 to $MAX_CONTROL_WORDS words, at most 4 KiB")
    return try {
        parseControlReply(api.control(body, secret))
    } catch (failure: ApiError) {
        relayed(failure)
    }
}
