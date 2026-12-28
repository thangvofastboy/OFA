package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject

/** The interval bounds the computer accepts for the junk schedule, in minutes; 0 is off. */
internal val JUNK_MINUTES = 15L..10_080L

/** The junk interval choices the phone offers, in minutes; another the computer set shows as itself. */
internal val JUNK_PRESETS = listOf(0L, 15L, 60L, 360L, 1_440L)

/** The junk run in progress. `phase` is the computer's own word, such as `sampling` or `stopping`. */
data class JunkRunning(val run: Long, val phase: String)

/** One recorded junk process clean up. */
data class JunkRecord(
    val id: Long,
    val at: String,
    val cancelled: Boolean,
    val stopped: Int,
    val left: Int,
    val memory: Long,
)

/**
 * `GET /api/cleanup`'s `junk` field. Any paired phone gets the flags; [whole] is true when the
 * computer also sent consent, the next run, the run in progress and the history, which it does
 * only under `confirm_on_phone` and behind the secret.
 */
data class CleanupJunk(
    val everyMinutes: Long,
    val docker: Boolean,
    val whole: Boolean,
    val consentSchedule: AutoScopeState = AutoScopeState.Unknown,
    val consentDocker: AutoScopeState = AutoScopeState.Unknown,
    val next: AutoNext? = null,
    val lastSkip: AutoSkip? = null,
    val lastFinished: String? = null,
    val running: JunkRunning? = null,
    val history: List<JunkRecord> = emptyList(),
    val termSecs: Long = 0,
    /** False when the computer's platform cannot run it; an older computer sends nothing and reads as supported. */
    val supported: Boolean = true,
    val stateFile: String? = null,
)

private fun JSONObject.toJunkRecord(): JunkRecord? {
    if (text("kind") != "processes") return null
    val at = text("at") ?: return null
    val result = optJSONObject("result") ?: JSONObject()
    return JunkRecord(
        id = optLong("id"),
        at = at,
        cancelled = text("outcome") == "cancelled",
        stopped = result.optInt("stopped"),
        left = result.optInt("left"),
        memory = result.optLong("memory"),
    )
}

internal fun JSONObject.toCleanupJunk(): CleanupJunk {
    val consent = optJSONObject("consent")
    val running = optJSONObject("running")?.takeIf { it.has("run") && !it.isNull("run") }
    return CleanupJunk(
        everyMinutes = optLong("every_minutes"),
        docker = optBoolean("docker"),
        whole = consent != null,
        consentSchedule = autoScopeState(consent?.text("schedule")),
        consentDocker = autoScopeState(consent?.text("docker")),
        next = optJSONObject("next_due")?.toAutoNext(),
        lastSkip = optJSONObject("last_skip")?.let { skip ->
            val at = skip.text("at") ?: return@let null
            AutoSkip(at, skip.text("reason") ?: "")
        },
        lastFinished = text("last_finished"),
        running = running?.let { JunkRunning(it.optLong("run"), it.text("phase") ?: "") },
        history = objects("history").mapNotNull { it.toJunkRecord() }.take(AUTO_HISTORY_ROWS),
        termSecs = optLong("term_secs"),
        supported = text("platform") != "unsupported",
        stateFile = text("state_file"),
    )
}

/** A change for `POST /api/cleanup/junk`. Docker stopping is only ever turned off from a phone. */
sealed interface JunkChange {
    data class EveryMinutes(val minutes: Long) : JunkChange
    data object DockerOff : JunkChange
}

/** The body of `POST /api/cleanup/junk`, with the nonce of a confirm when there is one. */
internal fun junkChangeBody(change: JunkChange, confirm: String? = null): JSONObject {
    val body = when (change) {
        is JunkChange.EveryMinutes -> {
            require(change.minutes == 0L || change.minutes in JUNK_MINUTES) { "minutes 0 or $JUNK_MINUTES, got ${change.minutes}" }
            JSONObject().put("every_minutes", change.minutes)
        }
        JunkChange.DockerOff -> JSONObject().put("docker", false)
    }
    return if (confirm != null) body.put("confirm", confirm) else body
}

/** `202` of a junk run now: how long until its second look. */
data class JunkStarted(val secondLookSecs: Int)

internal fun JSONObject.toJunkStarted() = JunkStarted(optInt("second_look_secs", 60))

/** Whether the screen offers a junk run now: the schedule is on and confirmed, and no run is going. */
fun junkCanRunNow(junk: CleanupJunk): Boolean =
    junk.whole && junk.supported && junk.everyMinutes > 0 && junk.consentSchedule == AutoScopeState.On && junk.running == null
