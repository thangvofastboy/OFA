package io.github.thangvofastboy.ofa.remote

import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import java.util.concurrent.ConcurrentHashMap

/** What one computer's poll brought: its agents and queue (or why not), and its event notices. */
internal class PollBundle(val poll: Poll, val events: List<RemoteNotice>)

/** One computer's outcome in a round, with whether its overview was asked and the `approve` it gave. */
internal class Polled(
    val server: Server,
    val poll: Poll,
    val events: List<RemoteNotice>,
    val askedOverview: Boolean,
    val approve: Boolean?,
)

/**
 * One owner's rounds of polling and notices: it asks a computer for its agents, queue, events and
 * questions, and posts what changed. Its state, the notices on screen and what they were drawn
 * with, is read back with [state] and can start a new owner from where an older one stopped.
 * Only the owner's loop touches it, apart from the question cache that concurrent polls share.
 *
 * `saved` is null for a start from nothing. With a saved state, each computer's first good poll
 * seeds the question cache: a question missing from the saved cache is filled in without
 * redrawing its notice, so a new process does not take every question for a new one, unless its
 * blocked notice is on screen (it then gains its choice buttons). A saved question is compared by
 * hash, and is kept, for the next owner too, until its pane is read or is no longer blocked.
 */
internal class FleetRound(saved: NoticeState? = null) {
    private var kept = saved?.kept.orEmpty()
    private var shownAbilities = saved?.shownAbilities.orEmpty()
    private var shownLocked: Boolean? = saved?.shownLocked
    private var shownMore = saved?.shownMore.orEmpty()
    private val questionCache = ConcurrentHashMap<Pair<String, String>, Pair<Long?, AgentQuestion>>()
    // Panes whose cached question changed since the last round of notices, to redraw theirs.
    private val questionMoved: MutableSet<Pair<String, String>> = ConcurrentHashMap.newKeySet()
    private val restored = saved != null
    // Saved questions not read again since the load.
    private val savedQuestions = ConcurrentHashMap(saved?.questions.orEmpty())
    // Computers that answered a poll since the load: their questions are no longer seeded.
    private val seeded: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /**
     * What the next owner needs. At most [MAX_SAVED_QUESTIONS] questions, those of the blocked
     * notices on screen first, then by key, so the same cache always saves the same ones.
     */
    fun state(): NoticeState {
        val onScreen = kept.filter { it.kind == NoticeKind.BLOCKED }.mapTo(HashSet()) { it.origin to it.item }
        val read = questionCache.mapValues { (_, value) -> SavedQuestion(value.first, questionHash(value.second)) }
        val questions = (savedQuestions + read).entries
            .sortedWith(compareBy({ it.key !in onScreen }, { it.key.first }, { it.key.second }))
            .take(MAX_SAVED_QUESTIONS)
            .associate { it.key to it.value }
        return NoticeState(kept, shownMore, shownAbilities, shownLocked, questions)
    }

    fun retainOrigins(origins: Set<String>) {
        questionCache.keys.retainAll { it.first in origins }
        savedQuestions.keys.retainAll { it.first in origins }
        seeded.retainAll(origins)
    }

    /**
     * After `origin` answered a poll whose blocked panes are `blocked`: questions of panes no longer
     * blocked go, and its questions are no longer seeded.
     */
    internal fun polled(origin: String, blocked: Set<String>) {
        savedQuestions.keys.retainAll { it.first != origin || it.second in blocked }
        seeded += origin
    }

    suspend fun poll(api: Api, origin: String): PollBundle = try {
        // No coroutine timeout: Api blocks inside withContext(IO), so one could only discard a
        // late reply. Api's own connect and read timeouts are the real limit.
        val agents = api.agents()
        val queue = api.queue()
        val events = runCatching { api.notifications().second }.getOrDefault(emptyList())
        // Enrich blocked focused/known panes with actual question text if available, pruning resolved panes.
        val blockedFocused = agents.agents.filter { it.status == "blocked" && it.focused }
        val activeBlockedPanes = agents.agents.filter { it.status == "blocked" }.mapTo(mutableSetOf()) { it.paneId }
        questionCache.keys.retainAll { it.first != origin || it.second in activeBlockedPanes }
        blockedFocused.forEach { blocked ->
            // Read every poll, not only when stateSeq moves: an agent asking several questions stays
            // blocked on one stateSeq while each answer brings the next question.
            val question = try {
                api.question(blocked.paneId, null)
            } catch (failure: CancellationException) {
                throw failure
            } catch (_: Exception) {
                // Unread this poll: the cached question stays as it was.
                return@forEach
            }
            noteQuestion(origin to blocked.paneId, blocked.stateSeq, question)
        }
        polled(origin, activeBlockedPanes)
        PollBundle(Poll.Done(agents, queue), events)
    } catch (failure: CancellationException) {
        throw failure
    } catch (failure: ApiError) {
        PollBundle(Poll.Rejected(failure.status), emptyList())
    } catch (_: Exception) {
        // Unreachable for now (Tailscale off, computer asleep): try again later.
        PollBundle(Poll.Unreachable, emptyList())
    }

    /** Caches a pane's question as read this poll; true when its notice is to be redrawn. */
    internal fun noteQuestion(cacheKey: Pair<String, String>, stateSeq: Long?, question: AgentQuestion?): Boolean {
        val before = if (question == null) {
            questionCache.remove(cacheKey)?.second
        } else {
            if (questionCache.size >= 64 && !questionCache.containsKey(cacheKey)) {
                questionCache.keys.firstOrNull()?.let { questionCache.remove(it) }
            }
            questionCache.put(cacheKey, stateSeq to question)?.second
        }
        val saved = savedQuestions.remove(cacheKey)
        // Its notice is redrawn, also when the question went away or first came.
        val moved = when {
            before != null -> questionChanged(before, question)
            saved != null -> question == null || saved.hash != questionHash(question)
            // A computer's first poll after a load only fills in a pane missing from the saved
            // cache, unless its blocked notice is on screen and needs the choice buttons.
            restored && cacheKey.first !in seeded && NoticeKey(NoticeKind.BLOCKED, cacheKey.first, cacheKey.second) !in kept -> false
            else -> questionChanged(null, question)
        }
        if (moved) questionMoved += cacheKey
        return moved
    }

    /**
     * Polls `due` together. A computer that answered is asked its overview too when `askOverview`
     * says so, so an unreachable one keeps "first sight".
     */
    suspend fun pollAll(due: List<Server>, askOverview: (Server) -> Boolean): List<Polled> = coroutineScope {
        due.map { server ->
            val api = ApiPool.get(server)
            val ask = askOverview(server)
            async {
                val outcome = poll(api, server.origin)
                val overview = ask && outcome.poll is Poll.Done
                val approval = if (overview) approval(api) else null
                // An overview 401 refuses the computer just as an agents 401 does: never asked again.
                val refused = (approval?.exceptionOrNull() as? ApiError)?.status == 401
                Polled(server, if (refused) Poll.Rejected(401) else outcome.poll, outcome.events, overview, approval?.getOrNull())
            }
        }.awaitAll()
    }

    // A failed overview keeps the last known setting; only a 401 changes the poll it rode on.
    suspend fun approval(api: Api): Result<Boolean> = try {
        Result.success(api.overview().approve)
    } catch (failure: CancellationException) {
        throw failure
    } catch (failure: Exception) {
        Result.failure(failure)
    }

    /**
     * Posts this round's notices. When the app lock or a computer's abilities change, the live
     * notices concerned come back in `show` and are posted over their own ids: the content (names,
     * buttons) is replaced in place, and setOnlyAlertOnce keeps that silent. `reloadPrefs` reloads
     * [Prefs] if they changed, before the filters are read.
     */
    fun notices(
        context: Context,
        fleet: Fleet,
        abilities: Map<String, Abilities>,
        eventBatch: Map<String, List<RemoteNotice>>,
        reloadPrefs: () -> Unit,
    ) {
        // A wake between Exit and onDestroy must not put notices back after the cancel.
        if (AppExit.exited(context)) return
        val locked = Prefs.lock(context)
        val lockChanged = shownLocked != null && shownLocked != locked
        val stale = if (lockChanged) kept.mapTo(mutableSetOf()) { it.origin } else changedAbilities(shownAbilities, abilities)
        val manager = context.getSystemService(NotificationManager::class.java)
        val moved = questionMoved.toSet().also { questionMoved.removeAll(it) }
        // Only a question that is there now is posted again; one that went away leaves its notice as it is.
        val movedKeys = movedQuestions(kept, moved).filterTo(mutableSetOf()) { questionCache.containsKey(it.origin to it.item) }
        val showing = if (stale.isEmpty() && !lockChanged) emptyMap() else
            runCatching { manager.activeNotifications }.getOrDefault(emptyArray()).associate { it.id to it.notification.group }
        // A stale notice is redrawn only while still showing in its computer's group: a swiped-away
        // notice stays away, and the receiver's result line (same id, no group) keeps its place.
        // A notice whose question changed is posted again even when answered from the notification
        // (its result line has no group) or swiped away: the agent now asks something new. Posted over
        // its own id, so the stateSeq-keyed ledger does not hold the next question back.
        val refresh = kept.filterTo(mutableSetOf()) {
            it.origin in stale && showing[noticeId(it)] == groupOf(it.origin)
        } + movedKeys
        val moreShowing = shownMore.keys.filterTo(mutableSetOf()) { showing[moreId(it)] == groupOf(it) }
        reloadPrefs()
        val quietNow = Prefs.quietEnabled && isQuietHour(currentHourOfDay(), Prefs.quietStart, Prefs.quietEnd)
        val filter = Prefs.notifyFilter()
        val promptsMap = questionCache.mapValues { it.value.second }
        val activeBlockedByOrigin = mutableMapOf<String, Set<String>>()
        val favoritePanesByOrigin = mutableMapOf<String, Set<String>>()
        val blockedSeqs = mutableMapOf<Pair<String, String>, Long?>()
        fleet.servers.forEach { state ->
            val agentList = state.agents?.takeUnless { state.refused }?.agents ?: return@forEach
            val activePairs = agentList
                .filter { it.status == "blocked" }
                .mapTo(HashSet()) { it.paneId to it.stateSeq }
            NoticeLedger.reconcileBlocked(context, state.server.origin, activePairs)
            activeBlockedByOrigin[state.server.origin] = activePairs.mapTo(HashSet()) { it.first }
            favoritePanesByOrigin[state.server.origin] = agentList
                .filter { it.favorite }
                .mapTo(HashSet()) { it.paneId }
            activePairs.forEach { (paneId, seq) -> blockedSeqs[state.server.origin to paneId] = seq }
        }
        val round = fleet.notices(
            before = kept,
            abilities = abilities,
            locked = locked,
            sdkBelow31 = Build.VERSION.SDK_INT < Build.VERSION_CODES.S,
            refresh = refresh,
            mutedWorkspaces = Prefs.mutedWorkspaces,
            mutedAgents = Prefs.mutedAgents,
            quietNow = quietNow,
            prompts = promptsMap,
            filter = filter,
        )
        if (lockChanged && locked) {
            // Names off the screen at once: cancelling is not rate limited, posting may be.
            refresh.forEach { runCatching { manager.cancel(noticeId(it)) } }
            moreShowing.forEach { runCatching { manager.cancel(moreId(it)) } }
        }
        round.cancel.forEach { id -> runCatching { manager.cancel(id) } }
        val refreshIds = refresh.mapTo(HashSet(), ::noticeId)
        round.show.forEach { notice ->
            if (notice.id in refreshIds) {
                runCatching { manager.notify(notice.id, Notifier.build(context, notice, locked)) }
            } else if (notice.kind == NoticeKind.BLOCKED && notice.paneId != null) {
                val seq = blockedSeqs[notice.origin to notice.paneId]
                if (NoticeLedger.tryClaimBlocked(context, notice.origin, notice.paneId, seq)) {
                    Notifier.postIfFresh(context, notice, locked)
                }
            } else {
                Notifier.postIfFresh(context, notice, locked)
            }
        }
        val many = fleet.servers.size > 1
        fleet.servers.forEach { state ->
            val events = eventBatch[state.server.origin] ?: return@forEach
            val (nextSeen, eventNotices) = remoteEventNotices(
                origin = state.server.origin,
                computerLabel = state.server.label,
                many = many,
                items = events,
                lastSeenId = NoticeLedger.lastEventId(context, state.server.origin),
                locked = locked,
                mutedWorkspaces = Prefs.mutedWorkspaces,
                mutedAgents = Prefs.mutedAgents,
                quietNow = quietNow,
                activeBlockedPanes = activeBlockedByOrigin[state.server.origin].orEmpty(),
                secretRefused = ReplyRefusals.contains(state.server.origin),
                sdkBelow31 = Build.VERSION.SDK_INT < Build.VERSION_CODES.S,
                filter = filter,
                favoritePanes = favoritePanesByOrigin[state.server.origin].orEmpty(),
            )
            NoticeLedger.setLastEventId(context, state.server.origin, nextSeen)
            eventNotices.forEach { Notifier.postIfFresh(context, it, locked) }
        }
        val labels = fleet.servers.associate { it.server.origin to it.server.label }
        (shownMore.keys - round.hidden.keys).forEach { origin -> runCatching { manager.cancel(moreId(origin)) } }
        // Posted when its count changes, redrawn on a lock change only while still showing.
        round.hidden.forEach { (origin, count) ->
            if (shownMore[origin] != count || (lockChanged && origin in moreShowing)) {
                runCatching { manager.notify(moreId(origin), more(context, origin, count, labels[origin].takeUnless { locked })) }
            }
        }
        kept = round.kept
        shownAbilities = abilities
        shownLocked = locked
        shownMore = round.hidden
    }

    // `computer` is null with the app lock on: the line then names nothing.
    private fun more(context: Context, origin: String, count: Int, computer: String?): Notification =
        Notifier.alertBuilder(context, context.resources.getQuantityString(R.plurals.notice_more, count, count), groupOf(origin))
            .setSubText(computer)
            .build()

    /**
     * Notices left by an older process that this round does not track: its `kept` could never
     * cancel them. Those of the loaded state (a background job's, or the last run's) stay, so they
     * are still cancelled when their item goes, and the ledger need not post them again.
     */
    fun clearStale(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        val spared = sparedNoticeIds(kept, shownMore.keys)
        runCatching { manager.activeNotifications }.getOrDefault(emptyArray()).filter {
            it.id !in spared &&
                (it.id >= FIRST_NOTICE_ID || it.id in LEGACY_IDS || it.notification.group?.startsWith(NotificationContract.PREFIX) == true)
        }.forEach { runCatching { manager.cancel(it.tag, it.id) } }
    }

    private companion object {
        // The blocked and waiting alerts of versions before per-item notices.
        val LEGACY_IDS = setOf(4, 5)
    }
}
