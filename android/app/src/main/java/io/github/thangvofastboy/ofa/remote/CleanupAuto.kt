package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

/** The interval bounds the computer accepts for a schedule; 0 is off. */
internal val AUTO_HOURS = 6L..2160L

/** The most history rows shown; the computer sends at most 5. */
internal const val AUTO_HISTORY_ROWS = 5

/** A scope's consent, as the computer says it; a word this app does not know is [Unknown]. */
enum class AutoScopeState { On, NotConfirmed, Off, Unknown }

internal fun autoScopeState(word: String?): AutoScopeState = when (word) {
    "on" -> AutoScopeState.On
    "not_confirmed" -> AutoScopeState.NotConfirmed
    "off" -> AutoScopeState.Off
    else -> AutoScopeState.Unknown
}

/** When the schedule runs next. */
sealed interface AutoNext {
    data object Off : AutoNext
    data object Now : AutoNext
    /** `at` is the computer's UTC time, RFC 3339; `grace` while its OFA has only just started. */
    data class At(val at: String, val grace: Boolean) : AutoNext
}

/** The automatic run in progress. `phase` and `trigger` are the computer's own words. */
data class AutoRunning(val run: Long, val phase: String, val host: String?, val trigger: String?, val countdownLeft: Long?)

/** One recorded automatic run of the files job. */
data class AutoRecord(
    val id: Long,
    val at: String,
    val cancelled: Boolean,
    val trigger: String?,
    val removed: Int,
    val left: Int,
    val freed: Long,
)

/** The last time a due run did not start, and the computer's reason word. */
data class AutoSkip(val at: String, val reason: String)

/**
 * `GET /api/cleanup`'s `auto` field. Any paired phone gets the flags; [whole] is true when the
 * computer also sent consent, the next run, the run in progress and the history, which it does
 * only under `confirm_on_phone` and behind the secret.
 */
data class CleanupAuto(
    val afterScan: Boolean,
    val everyHours: Long,
    val ssh: Boolean,
    val whole: Boolean,
    val consentAfterScan: AutoScopeState = AutoScopeState.Unknown,
    val consentSchedule: AutoScopeState = AutoScopeState.Unknown,
    val consentSsh: AutoScopeState = AutoScopeState.Unknown,
    val next: AutoNext? = null,
    val lastSkip: AutoSkip? = null,
    val running: AutoRunning? = null,
    val history: List<AutoRecord> = emptyList(),
    /** The schedule's countdown before it deletes; a phone's run now waits the phone countdown instead. */
    val delaySecs: Long = 0,
    /** The most one run deletes, in GiB. */
    val maxGib: Long = 0,
    /** What the computer found reading its state file, in its own word, such as `other_version`. */
    val stateFile: String? = null,
) {
    /** Another OFA version wrote the state file, so this one keeps automatic clean up off. */
    val stateOtherVersion: Boolean get() = stateFile == "other_version"
}

internal fun JSONObject.toAutoNext(): AutoNext? = when (text("state")) {
    "off" -> AutoNext.Off
    "now" -> AutoNext.Now
    "at" -> text("at")?.let { AutoNext.At(it, optBoolean("grace")) }
    else -> null
}

private fun JSONObject.toAutoRunning(): AutoRunning? {
    if (!has("run") || isNull("run")) return null
    return AutoRunning(
        run = optLong("run"),
        phase = text("phase") ?: "",
        host = text("host"),
        trigger = optJSONObject("trigger")?.text("by"),
        countdownLeft = if (has("countdown_left") && !isNull("countdown_left")) optLong("countdown_left") else null,
    )
}

private fun JSONObject.toAutoRecord(): AutoRecord? {
    // Only the files job is shown here.
    if (text("kind") != "files") return null
    val at = text("at") ?: return null
    val result = optJSONObject("result") ?: JSONObject()
    return AutoRecord(
        id = optLong("id"),
        at = at,
        cancelled = text("outcome") == "cancelled",
        trigger = optJSONObject("trigger")?.text("by"),
        removed = result.optInt("removed"),
        left = result.optInt("left"),
        freed = result.optLong("freed"),
    )
}

internal fun JSONObject.toCleanupAuto(): CleanupAuto {
    val consent = optJSONObject("consent")
    return CleanupAuto(
        afterScan = optBoolean("after_scan"),
        everyHours = optLong("every_hours"),
        ssh = optBoolean("ssh"),
        whole = consent != null,
        consentAfterScan = autoScopeState(consent?.text("after_scan")),
        consentSchedule = autoScopeState(consent?.text("schedule")),
        consentSsh = autoScopeState(consent?.text("ssh")),
        next = optJSONObject("next_due")?.toAutoNext(),
        lastSkip = optJSONObject("last_skip")?.let { skip ->
            val at = skip.text("at") ?: return@let null
            AutoSkip(at, skip.text("reason") ?: "")
        },
        running = optJSONObject("running")?.toAutoRunning(),
        history = objects("history").mapNotNull { it.toAutoRecord() }.take(AUTO_HISTORY_ROWS),
        delaySecs = optLong("delay_secs"),
        maxGib = optLong("max_gib"),
        stateFile = text("state_file"),
    )
}

/** The interval choices; [Custom] keeps the hours the person typed. */
sealed interface AutoInterval {
    val hours: Long

    data object Off : AutoInterval { override val hours = 0L }
    data object Daily : AutoInterval { override val hours = 24L }
    data object ThreeDays : AutoInterval { override val hours = 72L }
    data object Weekly : AutoInterval { override val hours = 168L }
    data class Custom(override val hours: Long) : AutoInterval

    companion object {
        val presets: List<AutoInterval> = listOf(Off, Daily, ThreeDays, Weekly)

        /** The choice `hours` reads as: a preset when it is one, else custom. */
        fun of(hours: Long): AutoInterval = presets.firstOrNull { it.hours == hours } ?: Custom(hours)
    }
}

/** Typed custom hours, or null when the computer would refuse them. */
internal fun autoCustomHours(typed: String): Long? = typed.trim().toLongOrNull()?.takeIf { it in AUTO_HOURS }

/** A change for `POST /api/cleanup/auto`. SSH devices are left to the computer: no change here names them. */
sealed interface AutoChange {
    data class AfterScan(val on: Boolean) : AutoChange
    data class EveryHours(val hours: Long) : AutoChange
}

/** The body of `POST /api/cleanup/auto`, with the nonce of a confirm when there is one. */
internal fun autoChangeBody(change: AutoChange, confirm: String? = null): JSONObject {
    val body = when (change) {
        is AutoChange.AfterScan -> JSONObject().put("after_scan", change.on)
        is AutoChange.EveryHours -> {
            require(change.hours == 0L || change.hours in AUTO_HOURS) { "hours 0 or $AUTO_HOURS, got ${change.hours}" }
            JSONObject().put("every_hours", change.hours)
        }
    }
    return if (confirm != null) body.put("confirm", confirm) else body
}

/** The body of `POST /api/cleanup/auto/cancel`. */
internal fun autoCancelBody(run: Long): JSONObject = JSONObject().put("run", run)

/** What the computer asks a phone to show before a first turn-on, and the nonce that confirms it. */
data class AutoConfirm(
    val nonce: String,
    val scopes: List<String>,
    val title: String,
    val deletes: List<String>,
    val never: List<String>,
    val expiresIn: Int,
)

private fun JSONArray?.strings(): List<String> =
    if (this == null) emptyList() else (0 until length()).mapNotNull { optString(it).takeIf(String::isNotBlank) }

/** The confirm a `409 confirm_needed` carries; null when it is not one, or has no nonce. */
internal fun autoConfirmOf(error: Throwable): AutoConfirm? {
    if (error !is ApiError || error.status != 409 || error.code != "confirm_needed") return null
    val body = error.body ?: return null
    val nonce = body.text("nonce") ?: return null
    val text = body.optJSONObject("text") ?: JSONObject()
    return AutoConfirm(
        nonce = nonce,
        scopes = body.optJSONArray("scopes").strings(),
        title = text.text("title") ?: "",
        // Junk process clean up says what it stops in `stops`.
        deletes = (text.optJSONArray("deletes") ?: text.optJSONArray("stops")).strings(),
        never = text.optJSONArray("never").strings(),
        expiresIn = body.optInt("expires_in"),
    )
}

/** `202` of a run now: the run's id, its countdown, and whether that countdown waits for the scan and the pick. */
data class AutoStarted(val run: Long, val startsIn: Int, val afterScanAndPick: Boolean)

internal fun JSONObject.toAutoStarted() =
    AutoStarted(optLong("run"), optInt("starts_in"), optBoolean("after_scan_and_pick", true))

/** Why an automatic clean up call did not go through, in the words the screen needs. */
enum class AutoRefusal {
    Disabled,
    SshAtComputer,
    DockerAtComputer,
    OtherVersion,
    ScheduleOff,
    NotConfirmed,
    Busy,
    Countdown,
    DrawerOpen,
    NotLocal,
    OtherProcess,
    RunsAsRoot,
    Unsupported,
    NothingRunning,
    TooSoon,
    NotAnswered,
    NeedsSecret,
    NoSecretSet,
    Outdated,
    Failed,
}

/**
 * The refusal an error is. A 409 run-now refusal says its word in `reason` as well as `error`.
 * A `504` means the computer did not answer in time: the call may still have reached it, so the
 * screen reloads rather than sends it again.
 */
internal fun autoRefusal(error: Throwable): AutoRefusal {
    if (error !is ApiError) return AutoRefusal.Failed
    val word = error.body?.text("reason") ?: error.code
    return when {
        error.status == 404 -> AutoRefusal.Outdated
        error.status == 429 -> AutoRefusal.TooSoon
        error.status == 504 -> AutoRefusal.NotAnswered
        error.status == 403 && word == "cleanup_disabled" -> AutoRefusal.Disabled
        error.status == 403 && word == "ssh_at_computer" -> AutoRefusal.SshAtComputer
        error.status == 403 && word == "docker_at_computer" -> AutoRefusal.DockerAtComputer
        error.status == 403 && word == "terminal_secret" -> AutoRefusal.NeedsSecret
        error.status == 403 && word == "terminal_network" -> AutoRefusal.NoSecretSet
        error.status != 409 -> AutoRefusal.Failed
        word == "other_version" -> AutoRefusal.OtherVersion
        word == "schedule_off" -> AutoRefusal.ScheduleOff
        word == "not_confirmed" -> AutoRefusal.NotConfirmed
        word == "busy" -> AutoRefusal.Busy
        word == "countdown" -> AutoRefusal.Countdown
        word == "drawer_open" -> AutoRefusal.DrawerOpen
        word == "not_local" -> AutoRefusal.NotLocal
        word == "other_process" -> AutoRefusal.OtherProcess
        word == "runs_as_root" -> AutoRefusal.RunsAsRoot
        word == "unsupported" -> AutoRefusal.Unsupported
        word == "nothing_running" -> AutoRefusal.NothingRunning
        else -> AutoRefusal.Failed
    }
}

/** Whether the screen offers run now: the schedule is on and confirmed, and no run is going. */
fun autoCanRunNow(auto: CleanupAuto): Boolean =
    auto.whole && auto.everyHours > 0 && auto.consentSchedule == AutoScopeState.On && auto.running == null
