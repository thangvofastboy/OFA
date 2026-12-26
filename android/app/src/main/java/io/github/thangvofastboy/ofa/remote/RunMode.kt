package io.github.thangvofastboy.ofa.remote

import androidx.annotation.StringRes

/**
 * What OFA keeps running while it is hidden. Performance and Balanced keep the monitor service,
 * its dot and the Tailscale node, polling every [bgPollMs]. Saver stops them after a grace delay
 * and leaves the checks to a periodic job. With the app open every mode runs as usual.
 */
enum class RunMode(val key: String, @StringRes val labelRes: Int, @StringRes val hintRes: Int) {
    Saver("saver", R.string.run_mode_saver, R.string.run_mode_saver_hint),
    Balanced("balanced", R.string.run_mode_balanced, R.string.run_mode_balanced_hint),
    Performance("performance", R.string.run_mode_performance, R.string.run_mode_performance_hint),
    ;

    companion object {
        fun fromKey(key: String?): RunMode? = entries.firstOrNull { it.key == key }
    }
}

/** Balanced's interval, and Saver's while its monitor still runs (the grace delay, a pending login). */
private const val BALANCED_POLL_MS = 120_000L

/** The longest interval Performance offers; a longer saved one is Balanced's business. */
private const val PERFORMANCE_MAX_SEC = 60

/** The intervals Settings offers under Performance, in seconds. */
internal val PERFORMANCE_POLL_OPTIONS = listOf(15, 30, PERFORMANCE_MAX_SEC)

/** Performance's interval for the saved `userSec`: an older, longer choice (120 s) runs, and shows, as the longest. */
internal fun performancePollSec(userSec: Int): Int = normalizeBackgroundPollSec(userSec).coerceAtMost(PERFORMANCE_MAX_SEC)

/** How often the monitor polls while the app is hidden; only Performance follows the user's `userSec`. */
internal fun bgPollMs(mode: RunMode, userSec: Int): Long = when (mode) {
    RunMode.Performance -> performancePollSec(userSec) * 1_000L
    RunMode.Balanced, RunMode.Saver -> BALANCED_POLL_MS
}

/**
 * The mode to use: the saved one, else the first choice for this install. An install with
 * pairings already ran the monitor, so it keeps its pace: 120 s or slower becomes Balanced, a
 * faster interval Performance. A new install starts Balanced. `hasPairings` is asked only when
 * nothing valid is saved.
 */
internal fun resolveRunMode(savedKey: String?, backgroundPollSec: Int, hasPairings: () -> Boolean): RunMode {
    RunMode.fromKey(savedKey)?.let { return it }
    return when {
        !hasPairings() -> RunMode.Balanced
        backgroundPollSec >= BALANCED_POLL_MS / 1_000 -> RunMode.Balanced
        else -> RunMode.Performance
    }
}
