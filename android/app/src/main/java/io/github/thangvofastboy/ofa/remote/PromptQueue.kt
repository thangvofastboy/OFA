package io.github.thangvofastboy.ofa.remote

internal const val MAX_QUEUED_PROMPTS = 10

data class QueuedPrompt(val id: Long, val text: String)

/**
 * Pure per-pane FIFO follow-up queue used when the focused agent is `working`:
 * tapping Queue while working appends a follow-up prompt that auto-sends once the
 * agent transitions back to `done` or `idle`.
 */
data class PromptQueueState(
    val nextId: Long = 1L,
    val byPane: Map<String, List<QueuedPrompt>> = emptyMap(),
) {
    fun items(paneId: String?): List<QueuedPrompt> =
        if (paneId == null) emptyList() else byPane[paneId].orEmpty()

    fun enqueue(paneId: String, rawText: String): PromptQueueState {
        val text = rawText.trim()
        if (paneId.isBlank() || text.isEmpty()) return this
        val current = byPane[paneId].orEmpty()
        if (current.size >= MAX_QUEUED_PROMPTS) return this
        val updated = current + QueuedPrompt(nextId, text)
        return copy(nextId = nextId + 1L, byPane = byPane + (paneId to updated))
    }

    fun removeAt(paneId: String, index: Int): PromptQueueState {
        val current = byPane[paneId] ?: return this
        if (index !in current.indices) return this
        val updated = current.toMutableList().apply { removeAt(index) }
        return if (updated.isEmpty()) {
            copy(byPane = byPane - paneId)
        } else {
            copy(byPane = byPane + (paneId to updated))
        }
    }

    fun popNext(paneId: String): Pair<QueuedPrompt?, PromptQueueState> {
        val current = byPane[paneId] ?: return null to this
        val first = current.firstOrNull() ?: return null to this
        return first to removeAt(paneId, 0)
    }

    companion object {
        fun shouldAutoDispatch(prevStatus: String?, nextStatus: String?): Boolean =
            prevStatus == "working" && (nextStatus == "done" || nextStatus == "idle")
    }
}
