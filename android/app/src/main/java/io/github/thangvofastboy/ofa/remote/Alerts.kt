package io.github.thangvofastboy.ofa.remote

import java.security.MessageDigest
import org.json.JSONArray
import org.json.JSONObject

/**
 * Names shared by the notifications the watcher posts and the receiver that handles their
 * buttons. Extras carry only the origin and plain ids: the receiver looks the token up in
 * [Store], so no token ever travels in an intent.
 */
object NotificationContract {
    const val PREFIX = "io.github.thangvofastboy.ofa.remote.notice."
    /** The alerts channel, shared by BubbleService's notices and this receiver's result lines. */
    const val CHANNEL = "alerts"
    const val CHANNEL_BLOCKED = "alerts_blocked"
    const val CHANNEL_PROPOSALS = "alerts_proposals"
    const val CHANNEL_EVENTS = "alerts_events"
    const val EXTRA_ORIGIN = PREFIX + "ORIGIN"
    const val EXTRA_PROPOSAL_ID = PREFIX + "PROPOSAL_ID"
    const val EXTRA_PANE_ID = PREFIX + "PANE_ID"
    const val EXTRA_NOTIFICATION_ID = PREFIX + "NOTIFICATION_ID"
    /** [fingerprint] of the blocked agent, to check it is still the same one before typing. */
    const val EXTRA_FINGERPRINT = PREFIX + "FINGERPRINT"
    const val EXTRA_NOTICE_KIND = PREFIX + "NOTICE_KIND"
    const val EXTRA_CHOICE_NUMBER = PREFIX + "CHOICE_NUMBER"
    const val EXTRA_CHOICE_LABEL = PREFIX + "CHOICE_LABEL"
    const val EXTRA_QUESTION_JSON = PREFIX + "QUESTION_JSON"
    const val REMOTE_INPUT_REPLY = PREFIX + "REPLY_TEXT"
}

enum class NoticeAction(val intent: String) {
    APPROVE(NotificationContract.PREFIX + "APPROVE"),
    REJECT(NotificationContract.PREFIX + "REJECT"),
    REPLY(NotificationContract.PREFIX + "REPLY"),
    CHOOSE(NotificationContract.PREFIX + "CHOOSE"),
    OPEN(NotificationContract.PREFIX + "OPEN"),
}

/**
 * TASK is an agent task awaiting approval; its id rides in [Notice.proposalId]. TASK_ENDED is a
 * root task that ended. For both, [Notice.title] is `#id` and [Notice.detail] the computer's wire
 * reason or state, which [Notifier] turns into this phone's language.
 */
enum class NoticeKind { PROPOSAL, BLOCKED, EVENT, TASK, TASK_ENDED }

/** One item that can have a notification: a proposal id or a pane id on one computer. */
data class NoticeKey(val kind: NoticeKind, val origin: String, val item: String)

/**
 * What a computer lets the phone do from a notification. `approve` is its overview's setting,
 * null while unknown; Reject is always allowed. `secretRefused` is set once its terminal refused
 * input for want of the secret, which lives only in the app's memory. A computer missing from
 * the map is `Abilities(null, false)`.
 */
data class Abilities(val approve: Boolean?, val secretRefused: Boolean)

/**
 * A notification to post. `title`, `detail` and `computer` are null with the app lock on: the
 * lock screen shows content on many phones, so the caller shows only its generic line then.
 * `authRequired` asks Android 12+ to unlock before running any action, app lock or not: a
 * locked phone (or a watch tied to it) must never approve or type. Older Android has no such
 * flag, so the receiver refuses while the device is locked there.
 */
data class Notice(
    val id: Int,
    val kind: NoticeKind,
    val origin: String,
    val group: String,
    val computer: String?,
    val title: String?,
    val detail: String?,
    val proposalId: Long?,
    val paneId: String?,
    val fingerprint: String?,
    val actions: List<NoticeAction>,
    val authRequired: Boolean,
    val quickChoices: List<QuestionChoice> = emptyList(),
    val question: AgentQuestion? = null,
)

/**
 * A round's notifications: `show` to post, `cancel` ids whose item is gone, `hidden` per origin
 * the live items waiting for a free slot (for one "N more" line per computer), and `kept`, the
 * items on screen, to pass back as `before` next round.
 */
data class NoticeRound(val show: List<Notice>, val cancel: Set<Int>, val hidden: Map<String, Int>, val kept: Set<NoticeKey>)

/** At most this many on screen at once, and per computer; the rest wait for a slot. */
internal const val MAX_NOTICES_ON_SCREEN = 8
internal const val MAX_NOTICES_PER_COMPUTER = 4
internal const val MAX_NOTICE_TEXT = 200
internal const val MAX_NOTICE_CHOICE_BUTTONS = 2
internal const val MAX_CHOICE_BUTTON_LABEL = 24
internal const val MAX_REMOTE_INPUT_CHOICE_LABEL = 32
internal const val MAX_REMOTE_INPUT_CHOICES = 5

// Above every fixed id BubbleService uses, so an alert never replaces the status notification.
internal const val FIRST_NOTICE_ID = 0x40000000

private fun sha256(text: String): ByteArray = MessageDigest.getInstance("SHA-256").digest(text.toByteArray())

/** Stable across restarts and renames: from the kind, origin and item, never the label. */
internal fun noticeId(key: NoticeKey): Int {
    val bits = sha256("${key.kind}\u0000${key.origin}\u0000${key.item}").take(4).fold(0) { acc, byte -> (acc shl 8) or (byte.toInt() and 0xff) }
    return FIRST_NOTICE_ID + (bits and 0x3fffffff)
}

/** A short hash of what makes a blocked agent the same one: its pane, label, workspace and state. */
internal fun fingerprint(agent: Agent): String =
    sha256("${agent.paneId}\u0000${agent.label}\u0000${agent.workspaceId}\u0000${agent.stateSeq}").take(8).joinToString("") { "%02x".format(it) }

internal fun groupOf(origin: String) = NotificationContract.PREFIX + "computer:" + origin

private class Item(
    val key: NoticeKey,
    val server: Server,
    val title: String,
    val detail: String?,
    val agent: Agent?,
    val question: AgentQuestion? = null,
)

/**
 * The notifications after this round. An item is live while its computer's last good poll shows
 * it; a failed or skipped poll keeps that, so it neither repeats nor cancels. A computer not
 * polled yet keeps what it has on screen; a removed or refused one has nothing live. On screen
 * stay at most [MAX_NOTICES_PER_COMPUTER] per computer and [MAX_NOTICES_ON_SCREEN] in all; live
 * items not on screen fill free slots round-robin across computers in Store order, blocked
 * agents before proposals. With the app lock on below Android 12 nothing can demand an unlock,
 * so there are no buttons at all. Keys in `refresh` that stay on screen and are still live are
 * drawn again in `show` with this round's lock and abilities, keeping their id; the caller
 * passes only those still showing, so a swiped-away one is not brought back.
 */
fun Fleet.notices(
    before: Set<NoticeKey>,
    abilities: Map<String, Abilities>,
    locked: Boolean,
    sdkBelow31: Boolean,
    refresh: Set<NoticeKey> = emptySet(),
    mutedWorkspaces: Set<String> = emptySet(),
    mutedAgents: Set<String> = emptySet(),
    quietNow: Boolean = false,
    questions: Map<Pair<String, String>, String> = emptyMap(),
    prompts: Map<Pair<String, String>, AgentQuestion> = emptyMap(),
    filter: NotifyFilter = NotifyFilter(),
): NoticeRound {
    val many = servers.size > 1
    val unpolled = servers.filter { !it.refused && it.agents == null }.mapTo(mutableSetOf()) { it.server.origin }
    val live = servers.filter { !it.refused && it.agents != null }.flatMap { state ->
        val origin = state.server.origin
        val blocked = state.agents?.agents.orEmpty()
            .filter { it.status == "blocked" && filter.allowsBlocked(it) && !isAgentMuted(it, mutedWorkspaces, mutedAgents) }
            .map {
                val prompt = prompts[origin to it.paneId]
                val questionDetail = questions[origin to it.paneId]?.takeIf(String::isNotBlank)
                    ?: prompt?.let(::formatQuestionPreview)
                    ?: it.title
                Item(NoticeKey(NoticeKind.BLOCKED, origin, it.paneId), state.server, it.label, questionDetail, it, prompt)
            }
        val proposals = if (filter.proposals) {
            state.queue.map {
                Item(NoticeKey(NoticeKind.PROPOSAL, origin, it.id.toString()), state.server, it.label, it.reason, null)
            }
        } else {
            emptyList()
        }
        blocked + proposals
    }.distinctBy { it.key }
    val liveKeys = live.mapTo(mutableSetOf()) { it.key }
    val stay = before.filterTo(LinkedHashSet()) { it in liveKeys || it.origin in unpolled }
    val perComputer = stay.groupingBy { it.origin }.eachCount().toMutableMap()
    val waiting = live.filter { it.key !in stay }.groupBy { it.key.origin }.mapValues { ArrayDeque(it.value) }
    val picked = mutableListOf<Item>()
    var free = MAX_NOTICES_ON_SCREEN - stay.size
    while (free > 0 && !quietNow) {
        val takers = waiting.filter { (origin, queue) -> queue.isNotEmpty() && perComputer.getOrDefault(origin, 0) < MAX_NOTICES_PER_COMPUTER }
        if (takers.isEmpty()) break
        for ((origin, queue) in takers) {
            if (free == 0) break
            picked += queue.removeFirst()
            perComputer[origin] = perComputer.getOrDefault(origin, 0) + 1
            free--
        }
    }
    val redrawn = if (quietNow) emptyList() else live.filter { it.key in stay && it.key in refresh }
    val show = if (quietNow) {
        emptyList()
    } else {
        (redrawn + picked).map {
            it.notice(abilities[it.key.origin] ?: Abilities(null, false), many, locked, sdkBelow31, filter.quickActions)
        }
    }
    // Two items can share an id; one leaving must not take down the other's notification.
    val keptIds = (liveKeys + stay).mapTo(mutableSetOf()) { noticeId(it) }
    val cancel = before.filter { it !in stay }.mapTo(mutableSetOf()) { noticeId(it) } - keptIds
    val hidden = if (quietNow) emptyMap() else waiting.mapValues { it.value.size }.filterValues { it > 0 }
    return NoticeRound(show, cancel, hidden, stay + picked.map { it.key })
}

private fun Item.notice(
    can: Abilities,
    many: Boolean,
    locked: Boolean,
    sdkBelow31: Boolean,
    quickActions: Boolean = true,
): Notice {
    if (key.kind == NoticeKind.BLOCKED && agent != null) {
        return blockedNotice(
            origin = key.origin,
            computerLabel = server.label,
            many = many,
            agent = agent,
            detail = detail,
            question = question,
            can = can,
            locked = locked,
            sdkBelow31 = sdkBelow31,
            quickActions = quickActions,
        )
    }
    val actions = when {
        !quickActions -> emptyList()
        locked && sdkBelow31 -> emptyList()
        key.kind == NoticeKind.PROPOSAL -> listOfNotNull(NoticeAction.APPROVE.takeIf { can.approve == true }, NoticeAction.REJECT)
        else -> listOf(NoticeAction.OPEN)
    }
    return Notice(
        id = noticeId(key),
        kind = key.kind,
        origin = key.origin,
        group = groupOf(key.origin),
        computer = server.label.takeIf { many && !locked }?.clip(MAX_NOTICE_TEXT),
        title = title.takeUnless { locked }?.clip(MAX_NOTICE_TEXT),
        detail = detail?.takeUnless { locked }?.clip(MAX_NOTICE_TEXT),
        proposalId = key.item.toLongOrNull()?.takeIf { key.kind == NoticeKind.PROPOSAL },
        paneId = null,
        fingerprint = null,
        actions = actions,
        authRequired = actions.isNotEmpty(),
    )
}

internal fun blockedNotice(
    origin: String,
    computerLabel: String?,
    many: Boolean,
    agent: Agent,
    detail: String?,
    question: AgentQuestion?,
    can: Abilities,
    locked: Boolean,
    sdkBelow31: Boolean,
    quickActions: Boolean = true,
): Notice {
    val key = NoticeKey(NoticeKind.BLOCKED, origin, agent.paneId)
    val canInteract = quickActions && !(locked && sdkBelow31)
    // Without a state sequence a reply could land in the agent's next prompt.
    val canReply = canInteract && !can.secretRefused && agent.stateSeq != null
    val visibleQuestion = question?.takeIf { canReply && !locked }
    val quickChoices = visibleQuestion?.choices?.filter { !it.text }?.take(MAX_NOTICE_CHOICE_BUTTONS).orEmpty()
    val actions = when {
        !canInteract -> emptyList()
        quickChoices.size >= 2 -> listOf(NoticeAction.REPLY)
        else -> listOfNotNull(NoticeAction.REPLY.takeIf { canReply }, NoticeAction.OPEN)
    }
    val effectiveDetail = (detail ?: question?.let(::formatQuestionPreview) ?: agent.title)
        ?.takeUnless { locked }
        ?.clip(MAX_NOTICE_TEXT)
    return Notice(
        id = noticeId(key),
        kind = NoticeKind.BLOCKED,
        origin = origin,
        group = groupOf(origin),
        computer = computerLabel?.takeIf { many && !locked }?.clip(MAX_NOTICE_TEXT),
        title = agent.label.takeUnless { locked }?.clip(MAX_NOTICE_TEXT),
        detail = effectiveDetail,
        proposalId = null,
        paneId = agent.paneId,
        fingerprint = fingerprint(agent),
        actions = actions,
        authRequired = actions.isNotEmpty() || quickChoices.isNotEmpty(),
        quickChoices = quickChoices,
        question = visibleQuestion,
    )
}

/** The intent extras for this notice's actions: origin and plain ids, never a token. */
fun Notice.extras(): Map<String, Any> = buildMap {
    put(NotificationContract.EXTRA_ORIGIN, origin)
    put(NotificationContract.EXTRA_NOTIFICATION_ID, id)
    put(NotificationContract.EXTRA_NOTICE_KIND, kind.name)
    proposalId?.let { put(NotificationContract.EXTRA_PROPOSAL_ID, it) }
    paneId?.let { put(NotificationContract.EXTRA_PANE_ID, it) }
    fingerprint?.let { put(NotificationContract.EXTRA_FINGERPRINT, it) }
    question?.let { put(NotificationContract.EXTRA_QUESTION_JSON, encodeQuestion(it)) }
}

/**
 * Turns newly arrived [RemoteNotice] entries from `origin` into system [Notice] items.
 * On the very first sight (`lastSeenId == null`), establishes the high-water mark without emitting
 * historical notifications so connecting or waking never replays old alerts. Also suppresses
 * duplicate `needs_attention` alerts for panes already active as `BLOCKED`, and collapses identical
 * entries within the same batch using a pane-stable notification id.
 */
fun remoteEventNotices(
    origin: String,
    computerLabel: String?,
    many: Boolean,
    items: List<RemoteNotice>,
    lastSeenId: Long?,
    locked: Boolean,
    mutedWorkspaces: Set<String> = emptySet(),
    mutedAgents: Set<String> = emptySet(),
    quietNow: Boolean = false,
    activeBlockedPanes: Set<String> = emptySet(),
    nowEpochSec: Long = System.currentTimeMillis() / 1000L,
    secretRefused: Boolean = false,
    sdkBelow31: Boolean = false,
    filter: NotifyFilter = NotifyFilter(),
    favoritePanes: Set<String> = emptySet(),
): Pair<Long, List<Notice>> {
    val (nextSeen, freshItems) = advanceEventWatermark(lastSeenId, items, nowEpochSec)
    if (quietNow || freshItems.isEmpty()) return nextSeen to emptyList()
    val notices = freshItems
        .filterNot { item ->
            !filter.allowsEvent(item, favoritePanes) ||
                (item.paneId != null && item.paneId in mutedAgents) ||
                (!item.workspaceId.isNullOrEmpty() && item.workspaceId in mutedWorkspaces) ||
                (item.kind == "needs_attention" && item.paneId != null && item.paneId in activeBlockedPanes)
        }
        .distinctBy { item ->
            Triple(
                item.paneId,
                item.kind,
                "${normalizeNoticeText(item.title)}|${normalizeNoticeText(item.body)}",
            )
        }
        .takeLast(MAX_NOTICES_PER_COMPUTER)
        .map { item ->
            // The computer's own task approval: Approve and Deny answer the task, whose id rides in proposalId.
            // The computer's English title is not shown: the phone words it from the id and the wire reason.
            // A quick action carries no terminal secret, so where the computer wants one it is not offered.
            if (item.kind == "task_approval" && item.taskId != null) {
                val key = NoticeKey(NoticeKind.TASK, origin, item.taskId.toString())
                val actions = if (filter.quickActions && !secretRefused && !(locked && sdkBelow31)) listOf(NoticeAction.APPROVE, NoticeAction.REJECT) else emptyList()
                return@map Notice(
                    id = noticeId(key),
                    kind = NoticeKind.TASK,
                    origin = origin,
                    group = groupOf(origin),
                    computer = computerLabel?.takeIf { many && !locked }?.clip(MAX_NOTICE_TEXT),
                    title = "#${item.taskId}".takeUnless { locked },
                    detail = item.body?.takeUnless { locked }?.clip(MAX_NOTICE_TEXT),
                    proposalId = item.taskId,
                    paneId = null,
                    fingerprint = null,
                    actions = actions,
                    authRequired = actions.isNotEmpty(),
                )
            }
            if (item.kind == "task_ended" && item.taskId != null) {
                val key = NoticeKey(NoticeKind.TASK_ENDED, origin, item.taskId.toString())
                val actions = if (filter.quickActions && !locked) listOf(NoticeAction.OPEN) else emptyList()
                return@map Notice(
                    id = noticeId(key),
                    kind = NoticeKind.TASK_ENDED,
                    origin = origin,
                    group = groupOf(origin),
                    computer = computerLabel?.takeIf { many && !locked }?.clip(MAX_NOTICE_TEXT),
                    title = "#${item.taskId}".takeUnless { locked },
                    detail = item.body?.takeUnless { locked }?.clip(MAX_NOTICE_TEXT),
                    proposalId = null,
                    paneId = null,
                    fingerprint = null,
                    actions = actions,
                    authRequired = false,
                )
            }
            val stableItem = if (!item.paneId.isNullOrEmpty()) "pane:${item.paneId}:${item.kind}" else "evt:${item.id}"
            val key = NoticeKey(NoticeKind.EVENT, origin, stableItem)
            val canReply = filter.quickActions && !item.paneId.isNullOrEmpty() && !secretRefused && !(locked && sdkBelow31)
            val actions = if (!filter.quickActions) {
                emptyList()
            } else {
                buildList {
                    if (canReply) add(NoticeAction.REPLY)
                    if (!locked) add(NoticeAction.OPEN)
                }
            }
            Notice(
                id = noticeId(key),
                kind = NoticeKind.EVENT,
                origin = origin,
                group = groupOf(origin),
                computer = computerLabel?.takeIf { many && !locked }?.clip(MAX_NOTICE_TEXT),
                title = item.title.takeUnless { locked }?.clip(MAX_NOTICE_TEXT),
                detail = item.body?.takeUnless { locked }?.clip(MAX_NOTICE_TEXT),
                proposalId = null,
                paneId = item.paneId,
                fingerprint = null,
                actions = actions,
                authRequired = canReply,
            )
        }
    return nextSeen to notices
}

internal fun choiceButtonLabel(choice: QuestionChoice): String =
    "${choice.number}. ${choice.label}".clip(MAX_CHOICE_BUTTON_LABEL)

internal fun remoteInputChoiceLabel(choice: QuestionChoice): String =
    "${choice.number}. ${choice.label}".clip(MAX_REMOTE_INPUT_CHOICE_LABEL)

internal fun remoteInputChoices(question: AgentQuestion, shownButtons: List<QuestionChoice>): List<String> =
    question.choices
        .filter { choice -> !choice.text && shownButtons.none { it.number == choice.number && it.label == choice.label } }
        .take(MAX_REMOTE_INPUT_CHOICES)
        .map(::remoteInputChoiceLabel)

/** Whether a pane's question changed between two reads, highlight aside; a question coming or going counts. */
internal fun questionChanged(before: AgentQuestion?, now: AgentQuestion?): Boolean =
    (before != null || now != null) && !sameQuestion(before, now)

/**
 * The shown blocked notices whose question changed under the same stateSeq (`moved`, as origin and
 * pane), so they are redrawn in place: an agent asking several questions stays blocked throughout.
 */
internal fun movedQuestions(kept: Collection<NoticeKey>, moved: Set<Pair<String, String>>): Set<NoticeKey> =
    kept.filterTo(mutableSetOf()) { it.kind == NoticeKind.BLOCKED && (it.origin to it.item) in moved }

internal fun encodeQuestion(question: AgentQuestion): String {
    val lines = JSONArray().apply { question.question.forEach(::put) }
    val choices = JSONArray().apply {
        question.choices.forEach { choice ->
            put(
                JSONObject()
                    .put("n", choice.number)
                    .put("l", choice.label)
                    .put("t", choice.text),
            )
        }
    }
    return JSONObject()
        .put("q", lines)
        .put("c", choices)
        .put("s", question.selected)
        .apply {
            question.step?.let { step ->
                put(
                    "p",
                    JSONObject()
                        .put("total", step.total)
                        .put("index", step.index ?: 0)
                        .apply { step.header?.let { put("header", it) } }
                        .put("review", step.review),
                )
            }
        }
        .toString()
}

internal fun decodeQuestion(raw: String?): AgentQuestion? {
    if (raw.isNullOrBlank()) return null
    val root = runCatching { JSONObject(raw) }.getOrNull() ?: return null
    val linesArray = root.optJSONArray("q") ?: return null
    val choicesArray = root.optJSONArray("c") ?: return null
    val choices = (0 until choicesArray.length()).mapNotNull { index ->
        val obj = choicesArray.optJSONObject(index) ?: return@mapNotNull null
        val label = obj.optString("l").takeIf(String::isNotEmpty) ?: return@mapNotNull null
        QuestionChoice(obj.optInt("n"), label, null, obj.optBoolean("t"))
    }
    val selected = root.optInt("s", -1)
    if (choices.isEmpty() || selected !in choices.indices) return null
    val lines = (0 until linesArray.length()).map { linesArray.optString(it) }
    return AgentQuestion(lines, choices, selected, root.optJSONObject("p")?.toStep())
}

/** Formats an [AgentQuestion] into a concise single-string notification preview. */
internal fun formatQuestionPreview(question: AgentQuestion): String {
    val q = question.question.joinToString(" ").trim()
    val opts = question.choices.take(4).joinToString(" · ") { "${it.number}. ${it.label}" }
    return listOfNotNull(q.takeIf { it.isNotEmpty() }, opts.takeIf { it.isNotEmpty() })
        .joinToString("\n")
        .clip(MAX_NOTICE_TEXT)
}
