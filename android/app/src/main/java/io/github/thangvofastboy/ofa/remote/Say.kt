package io.github.thangvofastboy.ofa.remote

// Messages said in one turn that share a snackbar; the rest are counted, not shown.
internal const val SAY_MAX_MESSAGES = 3

/** The messages said in one turn as one snackbar text: the first [max], then a count of the rest from `more`. */
internal fun joinSaid(messages: List<String>, max: Int = SAY_MAX_MESSAGES, more: (Int) -> String): String {
    val rest = messages.size - max
    val shown = messages.take(max)
    return (if (rest > 0) shown + more(rest) else shown).joinToString("\n")
}
