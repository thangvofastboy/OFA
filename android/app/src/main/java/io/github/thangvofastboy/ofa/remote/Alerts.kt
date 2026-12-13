package io.github.thangvofastboy.ofa.remote

import java.security.MessageDigest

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
    const val EXTRA_ORIGIN = PREFIX + "ORIGIN"
    const val EXTRA_PROPOSAL_ID = PREFIX + "PROPOSAL_ID"
    const val EXTRA_PANE_ID = PREFIX + "PANE_ID"
    const val EXTRA_NOTIFICATION_ID = PREFIX + "NOTIFICATION_ID"
    /** [fingerprint] of the blocked agent, to check it is still the same one before typing. */
    const val EXTRA_FINGERPRINT = PREFIX + "FINGERPRINT"
    const val REMOTE_INPUT_REPLY = PREFIX + "REPLY_TEXT"
}

enum class NoticeAction(val intent: String) {
    APPROVE(NotificationContract.PREFIX + "APPROVE"),
    REJECT(NotificationContract.PREFIX + "REJECT"),
    REPLY(NotificationContract.PREFIX + "REPLY"),
    OPEN(NotificationContract.PREFIX + "OPEN"),
}

enum class NoticeKind { PROPOSAL, BLOCKED }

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

private class Item(val key: NoticeKey, val server: Server, val title: String, val detail: String?, val agent: Agent?)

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
): NoticeRound {
    val many = servers.size > 1
    val unpolled = servers.filter { !it.refused && it.agents == null }.mapTo(mutableSetOf()) { it.server.origin }
    val live = servers.filter { !it.refused && it.agents != null }.flatMap { state ->
        val origin = state.server.origin
        state.agents?.agents.orEmpty()
            .filter { it.status == "blocked" && !isAgentMuted(it, mutedWorkspaces, mutedAgents) }
            .map {
                Item(NoticeKey(NoticeKind.BLOCKED, origin, it.paneId), state.server, it.label, it.title, it)
            } + state.queue.map {
            Item(NoticeKey(NoticeKind.PROPOSAL, origin, it.id.toString()), state.server, it.label, it.reason, null)
        }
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
        (redrawn + picked).map { it.notice(abilities[it.key.origin] ?: Abilities(null, false), many, locked, sdkBelow31) }
    }
    // Two items can share an id; one leaving must not take down the other's notification.
    val keptIds = (liveKeys + stay).mapTo(mutableSetOf()) { noticeId(it) }
    val cancel = before.filter { it !in stay }.mapTo(mutableSetOf()) { noticeId(it) } - keptIds
    val hidden = if (quietNow) emptyMap() else waiting.mapValues { it.value.size }.filterValues { it > 0 }
    return NoticeRound(show, cancel, hidden, stay + picked.map { it.key })
}

private fun Item.notice(can: Abilities, many: Boolean, locked: Boolean, sdkBelow31: Boolean): Notice {
    val actions = when {
        locked && sdkBelow31 -> emptyList()
        key.kind == NoticeKind.PROPOSAL -> listOfNotNull(NoticeAction.APPROVE.takeIf { can.approve == true }, NoticeAction.REJECT)
        // Without a state sequence a reply could land in the agent's next prompt.
        else -> listOfNotNull(NoticeAction.REPLY.takeUnless { can.secretRefused || agent?.stateSeq == null }, NoticeAction.OPEN)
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
        paneId = key.item.takeIf { key.kind == NoticeKind.BLOCKED },
        fingerprint = agent?.let(::fingerprint),
        actions = actions,
        authRequired = actions.isNotEmpty(),
    )
}

/** The intent extras for this notice's actions: origin and plain ids, never a token. */
fun Notice.extras(): Map<String, Any> = buildMap {
    put(NotificationContract.EXTRA_ORIGIN, origin)
    put(NotificationContract.EXTRA_NOTIFICATION_ID, id)
    proposalId?.let { put(NotificationContract.EXTRA_PROPOSAL_ID, it) }
    paneId?.let { put(NotificationContract.EXTRA_PANE_ID, it) }
    fingerprint?.let { put(NotificationContract.EXTRA_FINGERPRINT, it) }
}
