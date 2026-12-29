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
    /** The command ran; [output] is its `--json` output. */
    data class Ran(val output: JSONObject) : Relayed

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

/** The body for `words`, or null when the computer would refuse it unread. */
internal fun controlBody(words: List<String>): JSONObject? {
    if (words.isEmpty() || words.size > MAX_CONTROL_WORDS) return null
    val body = JSONObject().put("args", JSONArray(words))
    return body.takeIf { it.toString().toByteArray().size <= MAX_CONTROL_BODY }
}

/** What a refusal of `/api/control` means. */
internal fun relayed(failure: ApiError): Relayed {
    val message = failure.message ?: "HTTP ${failure.status}"
    return when (failure.code) {
        "use_typed_route" -> Relayed.UseTypedRoute(message)
        "confirm_on_computer" -> Relayed.ConfirmOnComputer(message)
        "needs_approval" -> Relayed.NeedsApproval
        "waiting_for_login", "switching", "closed_until_login" -> Relayed.NotNow(message)
        "terminal_disabled", "terminal_network", "terminal_secret", "secret_required" ->
            Relayed.NeedsTerminal(failure.code, message)
        "bad_command", "bad_request", "too_large" -> Relayed.BadCommand(message)
        "rejected" -> Relayed.Failed(failure.body?.optString("code")?.takeIf { it.isNotEmpty() }, message)
        else -> if (failure.status == 503) Relayed.NotNow(message) else Relayed.Refused(failure.code, message)
    }
}

/** Runs `ofa WORDS` on the computer behind `api`, sending `secret` for terminal commands. */
suspend fun runControl(api: Api, words: List<String>, secret: String?): Relayed {
    val body = controlBody(words) ?: return Relayed.BadCommand("Send 1 to $MAX_CONTROL_WORDS words, at most 4 KiB")
    return try {
        Relayed.Ran(api.control(body, secret))
    } catch (failure: ApiError) {
        relayed(failure)
    }
}
