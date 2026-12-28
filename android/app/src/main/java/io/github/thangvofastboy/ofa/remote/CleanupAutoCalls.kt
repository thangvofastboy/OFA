package io.github.thangvofastboy.ofa.remote

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import java.time.Instant

/** How often the screen reads the drawer while it scans, counts down or removes. */
internal const val CLEANUP_POLL_MS = 1_000L

/** How often the screen reads the computer while only an automatic run is going. */
internal const val AUTO_POLL_MS = 4_000L

/** The wait before the next read, or null when nothing is moving and the screen stops reading. */
internal fun cleanupPollMs(drawerPolls: Boolean, autoRuns: Boolean): Long? = when {
    drawerPolls -> CLEANUP_POLL_MS
    autoRuns -> AUTO_POLL_MS
    else -> null
}

/** A run now this phone started, followed until it ends. [since] is just before it was asked, on this phone's clock. */
data class AutoFollow(val started: AutoStarted, val since: Instant, val seenRunning: Boolean = false)

/**
 * [follow] after a new read, or null once its run ended: it was seen running and no longer is, or
 * a record with its id is newer than [AutoFollow.since]. Run ids start over when the computer's
 * OFA restarts, so a matching id alone is not enough.
 */
internal fun autoFollow(follow: AutoFollow, auto: CleanupAuto?): AutoFollow? {
    val id = follow.started.run
    if (auto?.running?.run == id) return follow.copy(seenRunning = true)
    if (follow.seenRunning) return null
    val ended = auto?.history.orEmpty().any { record ->
        record.id == id && runCatching { Instant.parse(record.at).isAfter(follow.since) }.getOrDefault(false)
    }
    return if (ended) null else follow
}

/** The string a refusal is said with, or null when the error's own description says it better. */
internal fun autoRefusalRes(why: AutoRefusal): Int? = when (why) {
    AutoRefusal.Disabled -> R.string.auto_err_disabled
    AutoRefusal.SshAtComputer -> R.string.auto_err_ssh
    AutoRefusal.DockerAtComputer -> R.string.junk_err_docker
    AutoRefusal.OtherVersion -> R.string.auto_err_other_version
    AutoRefusal.ScheduleOff -> R.string.auto_err_schedule_off
    AutoRefusal.NotConfirmed -> R.string.auto_err_not_confirmed
    AutoRefusal.Busy -> R.string.auto_err_busy
    AutoRefusal.Countdown -> R.string.auto_err_countdown
    AutoRefusal.DrawerOpen -> R.string.auto_err_drawer_open
    AutoRefusal.NotLocal -> R.string.auto_err_not_local
    AutoRefusal.OtherProcess -> R.string.auto_err_other_process
    AutoRefusal.RunsAsRoot -> R.string.junk_err_root
    AutoRefusal.Unsupported -> R.string.junk_err_unsupported
    AutoRefusal.NothingRunning -> R.string.auto_err_nothing_running
    AutoRefusal.TooSoon -> R.string.auto_err_too_soon
    AutoRefusal.NotAnswered -> R.string.auto_err_not_answered
    AutoRefusal.NoSecretSet -> R.string.cleanup_no_secret_set
    AutoRefusal.Outdated -> R.string.needs_update
    AutoRefusal.NeedsSecret, AutoRefusal.Failed -> null
}

/** What the screen does after an automatic clean up call failed. None of these sends the call again. */
sealed interface AutoAfterError {
    /** The secret was wrong: forget it, so the screen asks for it again. */
    data object AskSecret : AutoAfterError

    /** A first turn-on: show the computer's words; only the person's confirm sends the nonce back. */
    data class Confirm(val ask: AutoConfirm) : AutoAfterError

    /** Say why, then read the computer again. A 504 lands here: the call may have reached the computer. */
    data class Reload(val why: AutoRefusal, val error: Throwable) : AutoAfterError
}

internal fun autoAfterError(error: Throwable): AutoAfterError {
    autoConfirmOf(error)?.let { return AutoAfterError.Confirm(it) }
    val why = autoRefusal(error)
    return if (why == AutoRefusal.NeedsSecret) AutoAfterError.AskSecret else AutoAfterError.Reload(why, error)
}

/** How a call through [AutoCallGate] ended. */
sealed interface AutoOutcome<out T> {
    data class Done<T>(val value: T) : AutoOutcome<T>
    data class Failed(val after: AutoAfterError) : AutoOutcome<Nothing>
}

/** One automatic clean up call at a time: a second tap while one is out does nothing. */
internal class AutoCallGate {
    var busy by mutableStateOf(false)
        private set

    /** Runs [call] once unless another is out, which returns null. A failure is never retried here. */
    suspend fun <T> run(call: suspend () -> T): AutoOutcome<T>? {
        if (busy) return null
        busy = true
        return try {
            AutoOutcome.Done(call())
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            AutoOutcome.Failed(autoAfterError(error))
        } finally {
            busy = false
        }
    }
}
