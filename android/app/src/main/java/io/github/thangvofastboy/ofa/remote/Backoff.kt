package io.github.thangvofastboy.ofa.remote

/** The wait after `misses` quiet asks in a row: each step of `steps` in turn, then the last one. */
internal fun pollWait(steps: LongArray, misses: Int): Long = steps[misses.coerceIn(0, steps.lastIndex)]

/**
 * When each key is next due, for a poll that slows down while nothing happens. A quiet ask (no
 * answer, or the same answer as before) waits the next step of `steps`; anything new starts over
 * at the first. [reset] makes every key due at once, for when the user acts. Not thread-safe: one
 * poll loop owns it.
 */
internal class Backoff<K>(private val steps: LongArray) {
    private val misses = HashMap<K, Int>()
    private val nextAt = HashMap<K, Long>()

    fun due(key: K, now: Long): Boolean = nextAt[key]?.let { it <= now } ?: true

    fun record(key: K, now: Long, quiet: Boolean) {
        val streak = if (quiet) misses[key] ?: 0 else 0
        nextAt[key] = now + pollWait(steps, streak)
        misses[key] = if (quiet) streak + 1 else 0
    }

    /** How long until the first of `keys` is due, or null when none has been asked yet. */
    fun nextIn(keys: Iterable<K>, now: Long): Long? = keys.mapNotNull { nextAt[it] }.minOrNull()?.let { (it - now).coerceAtLeast(0) }

    fun reset() {
        misses.clear()
        nextAt.clear()
    }
}
