package io.github.thangvofastboy.ofa.remote

// The Chat tab's pure rules: poll cadence, what it shows, and what a landed send clears.

internal const val CHAT_ACTIVE_POLL_MS = 1_500L
internal const val CHAT_IDLE_POLL_MS = 4_000L
internal const val CHAT_UNAVAILABLE_POLL_MS = 6_000L

/** Adapts chat transcript polling cadence to agent activity and transcript availability. */
internal fun chatPollIntervalMs(
    status: String?,
    unavailable: Boolean,
    mode: ChatPollMode = ChatPollMode.Normal,
): Long = when {
    unavailable -> mode.unavailableMs
    status == "working" || status == "blocked" -> mode.activeMs
    else -> mode.idleMs
}

/** The wait before the next chat poll; after `failures` failed polls in a row it backs off, never below the usual cadence. */
internal fun chatPollDelayMs(
    status: String?,
    unavailable: Boolean,
    mode: ChatPollMode,
    failures: Int,
): Long {
    val usual = chatPollIntervalMs(status, unavailable, mode)
    return if (failures <= 0) usual else maxOf(usual, sseReconnectDelayMs(failures))
}

/** A blip is retried quietly; this many failed polls in a row show the error. */
internal const val CHAT_ERROR_AFTER = 2

/** Filters chat items by tool visibility (default off), system notes, and optional case-insensitive search query. */
internal fun filterChatItems(
    items: List<ChatItem>,
    showTools: Boolean,
    query: String,
    showNotes: Boolean = true,
): List<ChatItem> {
    val visible = items.filter { item ->
        when (item) {
            is ChatItem.Tool -> showTools
            is ChatItem.Note -> showNotes
            else -> true
        }
    }
    val needle = query.trim().lowercase()
    if (needle.isEmpty()) return visible
    return visible.filter { item ->
        when (item) {
            is ChatItem.User -> item.text.lowercase().contains(needle)
            is ChatItem.Assistant -> item.text.lowercase().contains(needle)
            is ChatItem.Tool -> item.name.lowercase().contains(needle) || item.detail.lowercase().contains(needle)
            is ChatItem.Note -> item.text.lowercase().contains(needle)
        }
    }
}

/** A chat prompt on its way: the pane it was typed into and the field's text when sent; `landed` once typed. */
data class ChatInFlight(val paneId: String?, val text: String, val landed: Boolean = false)

/** Whether a landed send clears its pane's stored draft: only while the store still holds the sent text, not a newer one. */
internal fun clearsStoredDraft(stored: String, sent: ChatInFlight): Boolean = stored == sent.text

/** Whether a landed send clears the field: only on its own pane, and only while the field still shows exactly what was sent. */
internal fun clearsField(pane: String?, field: String, sent: ChatInFlight): Boolean =
    sent.landed && pane == sent.paneId && field == sent.text
