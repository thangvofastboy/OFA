package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

/** The most lines a reply is read for, and ids a removal sends; the computer caps both the same. */
internal const val CLEANUP_MAX_LINES = 300

/** The computer's `phone_cleanup` setting; `null` where a reply has none (an OFA before it, or a word this app does not know). */
enum class CleanupSetting(val wire: String) {
    Off("off"),
    Ask("ask"),
    ConfirmOnPhone("confirm_on_phone"),
}

internal fun cleanupSetting(word: String?): CleanupSetting? = CleanupSetting.values().firstOrNull { it.wire == word }

/** Whether the phone offers its own Clean up screen: the computer lets it pick, and is reachable now. */
fun cleanupOnPhone(overview: Overview?, online: Boolean): Boolean =
    online && overview?.phoneCleanup == CleanupSetting.ConfirmOnPhone

/** `exact` is false for a lower bound. */
data class CleanupSize(val bytes: Long, val exact: Boolean)

/** A scan the lines belong to; both halves go back with a removal, and the computer refuses a stale pair. */
data class CleanupScan(val id: Long, val window: String)

/** One removable thing. `id` is its index on the computer's list; `phone` is false where only the computer may confirm. Group and kind are opaque words. */
data class CleanupLine(
    val id: Long,
    val group: String,
    val kind: String,
    val name: String,
    val size: CleanupSize?,
    val ticked: Boolean,
    val phone: Boolean,
)

data class CleanupFreed(val group: String, val size: CleanupSize?)

data class CleanupSkipped(val name: String, val reason: String)

data class CleanupSpace(val mount: String, val before: Long, val after: Long)

data class CleanupReport(
    val freed: List<CleanupFreed>,
    val skipped: List<CleanupSkipped>,
    /** Skipped items past the ones listed. */
    val moreSkipped: Int,
    val space: List<CleanupSpace>,
    /** Items an SSH device may already have removed: neither removed nor left. */
    val unconfirmed: List<CleanupSkipped> = emptyList(),
    val moreUnconfirmed: Int = 0,
)

/** The drawer's phase, as `cleanup status` says it. A phase this app does not know is [Other], never a guess. */
sealed interface CleanupPhase {
    data object Closed : CleanupPhase
    data object Scanning : CleanupPhase
    data object Report : CleanupPhase
    data class Starting(val startsIn: Int, val device: String?) : CleanupPhase
    data class Removing(val command: String?, val done: Int, val total: Int) : CleanupPhase
    data class Failed(val message: String?) : CleanupPhase
    data class Other(val state: String) : CleanupPhase
}

/** The computer's latest refusal of a phone's request; `code` is its own word, `at` is local `HH:MM`. */
data class CleanupRefused(val at: String, val code: String, val device: String, val message: String)

/** `GET /api/cleanup`. Lines, state and report are empty or absent unless the setting is `confirm_on_phone`. */
data class CleanupView(
    val setting: CleanupSetting?,
    val phase: CleanupPhase?,
    val scan: CleanupScan?,
    val lines: List<CleanupLine>,
    /** Lines a group left out, by group. */
    val more: Map<String, Int>,
    val report: CleanupReport?,
    val refused: CleanupRefused?,
    /** Automatic clean up, when the computer's OFA sends it. */
    val auto: CleanupAuto? = null,
    val junk: CleanupJunk? = null,
    /** The SSH device the computer scanned; null for the computer itself. */
    val host: String? = null,
)

/** Only a scan of the computer itself is removed from the phone: an SSH device's is confirmed at the computer. */
internal fun cleanupMayRemove(view: CleanupView?): Boolean = view != null && view.host == null

/** `202` of a removal: the computer waits `startsIn` seconds, which the person there may cancel in. */
data class CleanupStarted(val startsIn: Int)

/** Why a cleanup call did not go through, in the words the screen needs. */
enum class CleanupRefusal { Outdated, Disabled, NeedsSecret, NoSecretSet, NotLocal, SshDevice, BadRequest, NotAllowed, Changed, Busy, NothingPending, TooSoon, Failed }

internal fun JSONObject.toCleanupSize(): CleanupSize? =
    if (has("bytes")) CleanupSize(optLong("bytes"), optBoolean("exact", true)) else null

private fun JSONObject.toCleanupLine(): CleanupLine? {
    if (!has("id") || isNull("id")) return null
    val name = text("name") ?: return null
    return CleanupLine(
        id = optLong("id"),
        group = text("group") ?: "",
        kind = text("kind") ?: "",
        name = name,
        size = optJSONObject("size")?.toCleanupSize(),
        ticked = optBoolean("ticked"),
        // A line that does not say is left to the computer.
        phone = optBoolean("phone", false),
    )
}

internal fun JSONObject.toCleanupPhase(): CleanupPhase? = when (val state = text("state")) {
    null -> null
    "closed" -> CleanupPhase.Closed
    "scanning" -> CleanupPhase.Scanning
    "report" -> CleanupPhase.Report
    "starting" -> CleanupPhase.Starting(optInt("starts_in"), text("device"))
    "removing" -> CleanupPhase.Removing(text("command"), optInt("done"), optInt("total"))
    "failed" -> CleanupPhase.Failed(text("message"))
    else -> CleanupPhase.Other(state)
}

internal fun JSONObject.toCleanupReport() = CleanupReport(
    freed = objects("freed").map { CleanupFreed(it.text("group") ?: "", it.optJSONObject("size")?.toCleanupSize()) },
    skipped = objects("skipped").map { CleanupSkipped(it.text("name") ?: "", it.text("reason") ?: "") },
    moreSkipped = optInt("more_skipped"),
    space = objects("space").map { CleanupSpace(it.text("mount") ?: "", it.optLong("before"), it.optLong("after")) },
    unconfirmed = objects("unconfirmed").map { CleanupSkipped(it.text("name") ?: "", it.text("reason") ?: "") },
    moreUnconfirmed = optInt("more_unconfirmed"),
)

internal fun JSONObject.toCleanupView(): CleanupView {
    val more = optJSONObject("more")?.let { counts ->
        counts.keys().asSequence().mapNotNull { key -> counts.optInt(key).takeIf { it > 0 }?.let { key to it } }.toMap()
    } ?: emptyMap()
    val all = objects("lines").mapNotNull { it.toCleanupLine() }
    val kept = all.take(CLEANUP_MAX_LINES)
    // Lines past the cap are not shown, but still counted so the screen says "N more on the computer".
    val dropped = all.drop(CLEANUP_MAX_LINES).groupingBy { it.group }.eachCount()
    val moreAll = (more.keys + dropped.keys).associateWith { (more[it] ?: 0) + (dropped[it] ?: 0) }
    return CleanupView(
        setting = cleanupSetting(text("setting")),
        phase = optJSONObject("state")?.toCleanupPhase(),
        scan = optJSONObject("scan")?.let { scan ->
            val window = scan.text("window")
            if (!scan.has("id") || window == null) null else CleanupScan(scan.optLong("id"), window)
        },
        lines = kept,
        more = moreAll,
        report = optJSONObject("report")?.toCleanupReport(),
        refused = optJSONObject("refused")?.let {
            val code = it.text("code") ?: return@let null
            CleanupRefused(it.text("at") ?: "", code, it.text("device") ?: "", it.text("message") ?: "")
        },
        auto = optJSONObject("auto")?.toCleanupAuto(),
        junk = optJSONObject("junk")?.toCleanupJunk(),
        host = text("host"),
    )
}

/** The body of `POST /api/cleanup/remove`; more than [CLEANUP_MAX_LINES] ids is a bug here, not a request to send. */
internal fun cleanupRemoveBody(scan: CleanupScan, ids: Collection<Long>): JSONObject {
    require(ids.isNotEmpty() && ids.size <= CLEANUP_MAX_LINES) { "1..$CLEANUP_MAX_LINES ids, got ${ids.size}" }
    return cleanupScanBody(scan).put("ids", JSONArray(ids.toList()))
}

/** The body of `POST /api/cleanup/cancel`. */
internal fun cleanupScanBody(scan: CleanupScan): JSONObject = JSONObject().put("scan", scan.id).put("window", scan.window)

internal fun JSONObject.toCleanupStarted() = CleanupStarted(optInt("starts_in"))

/** A 404 on `GET /api/cleanup` means an OFA without the route: "Update OFA on the computer". */
internal fun cleanupRefusal(error: Throwable): CleanupRefusal = when {
    error !is ApiError -> CleanupRefusal.Failed
    error.status == 404 -> CleanupRefusal.Outdated
    error.status == 429 -> CleanupRefusal.TooSoon
    error.status == 403 && error.code == "cleanup_disabled" -> CleanupRefusal.Disabled
    error.status == 403 && error.code == "terminal_secret" -> CleanupRefusal.NeedsSecret
    // A computer reached over a local network with no secret set: typing one here cannot help.
    error.status == 403 && error.code == "terminal_network" -> CleanupRefusal.NoSecretSet
    error.status == 403 && error.code == "not_allowed" -> CleanupRefusal.NotAllowed
    error.status == 403 && error.code == "ssh_device" -> CleanupRefusal.SshDevice
    error.status == 400 && error.code == "bad_request" -> CleanupRefusal.BadRequest
    error.status == 409 && error.code == "not_local" -> CleanupRefusal.NotLocal
    error.status == 409 && error.code == "changed" -> CleanupRefusal.Changed
    error.status == 409 && error.code == "busy" -> CleanupRefusal.Busy
    error.status == 409 && error.code == "nothing_pending" -> CleanupRefusal.NothingPending
    else -> CleanupRefusal.Failed
}

/** The ticks the person has: the computer's defaults for what the phone may remove, then what they toggle. */
data class CleanupTicks(val ticked: Set<Long>) {
    fun toggle(line: CleanupLine): CleanupTicks =
        if (!line.phone) this else CleanupTicks(if (line.id in ticked) ticked - line.id else ticked + line.id)

    fun withIds(ids: Collection<Long>, lines: List<CleanupLine>): CleanupTicks {
        val allowed = lines.asSequence().filter { it.phone }.map { it.id }.toHashSet()
        return CleanupTicks(ids.filterTo(HashSet()) { it in allowed })
    }

    fun toggleGroup(group: String, lines: List<CleanupLine>): CleanupTicks {
        val eligible = lines.filter { it.phone && it.group == group }.map { it.id }
        if (eligible.isEmpty()) return this
        val allTicked = eligible.all { it in ticked }
        val next = ticked.toMutableSet()
        if (allTicked) next.removeAll(eligible.toSet()) else next.addAll(eligible)
        return CleanupTicks(next)
    }

    fun clear(): CleanupTicks = CleanupTicks(emptySet())

    /** Ticked lines, in the list's order; a line the phone may not remove is never among them. */
    fun selected(lines: List<CleanupLine>): List<CleanupLine> = lines.filter { it.phone && it.id in ticked }

    companion object {
        fun defaults(lines: List<CleanupLine>) = CleanupTicks(lines.filter { it.phone && it.ticked }.map { it.id }.toSet())
    }
}

/** Result of AI or smart-rule selection on phone-eligible cleanup items. */
data class CleanupAiPick(val ids: List<Long>, val source: String, val summary: String)

internal fun JSONObject.toCleanupAiPick(): CleanupAiPick {
    val arr = optJSONArray("ids") ?: JSONArray()
    val ids = buildList {
        for (i in 0 until arr.length()) {
            val id = arr.optLong(i, -1L)
            if (id >= 0L) add(id)
        }
    }
    return CleanupAiPick(
        ids = ids,
        source = text("source") ?: "rules",
        summary = text("summary") ?: "",
    )
}

/** Local safe fallback if an older PC OFA build does not yet serve `POST /api/cleanup/ai-pick`. */
fun smartRulePick(lines: List<CleanupLine>): CleanupAiPick {
    val safeGroups = setOf("caches", "dev_caches", "app_caches", "ide_caches", "docker", "worktrees")
    val picked = lines.filter { line ->
        line.phone && (line.ticked || (line.group in safeGroups && line.kind != "container" && line.kind != "running_container" && line.kind != "volume"))
    }
    val ids = picked.map { it.id }
    val protectedCount = lines.count { !it.phone }
    val summary = when {
        ids.isEmpty() -> "No safe reclaimable items found on this phone list."
        protectedCount > 0 -> "Picked ${ids.size} safe items; $protectedCount computer-only items kept untouched."
        else -> "Picked ${ids.size} safe reclaimable items."
    }
    return CleanupAiPick(ids = ids, source = "rules", summary = summary)
}

/** What the ticked lines add up to; `exact` is false when any counted size is a lower bound or unknown. */
fun cleanupTotal(lines: List<CleanupLine>): CleanupSize =
    CleanupSize(lines.sumOf { it.size?.bytes ?: 0L }, lines.all { it.size?.exact == true })

/** A removal this phone sent: the scan it named, and the report before it, so a different report means it ran. */
data class CleanupSent(val scan: CleanupScan, val reportBefore: CleanupReport?)

/** What the clean up screen shows, from the computer's view and what this phone sent. */
sealed interface CleanupStage {
    /** The computer's setting is `off`. */
    data object Off : CleanupStage
    /** The computer's setting is `ask`: phone can open the drawer on PC, where the user reviews and confirms. */
    data object AskOnly : CleanupStage
    /** A setting word this app does not know: the phone, not the computer, is behind. */
    data object Outdated : CleanupStage
    /** No drawer is open on the computer. */
    data object Closed : CleanupStage
    data object Scanning : CleanupStage
    data object Review : CleanupStage
    data class Starting(val startsIn: Int, val device: String?) : CleanupStage
    data class Running(val command: String?, val done: Int, val total: Int) : CleanupStage
    data class Report(val report: CleanupReport) : CleanupStage
    /** What this phone sent did not run: cancelled, or refused when its countdown ended. */
    data class Stopped(val refused: CleanupRefused?) : CleanupStage
    data class Failed(val message: String?) : CleanupStage

    /** Only these change without the person: the screen polls while one shows. */
    val polls: Boolean get() = this is Scanning || this is Starting || this is Running
}

fun cleanupStage(view: CleanupView, sent: CleanupSent?): CleanupStage {
    when (view.setting) {
        null -> return CleanupStage.Outdated
        CleanupSetting.Off -> return CleanupStage.Off
        CleanupSetting.Ask -> return CleanupStage.AskOnly
        CleanupSetting.ConfirmOnPhone -> Unit
    }
    val phase = view.phase
    val report = view.report
    return when {
        phase is CleanupPhase.Starting -> CleanupStage.Starting(phase.startsIn, phase.device)
        phase is CleanupPhase.Removing -> CleanupStage.Running(phase.command, phase.done, phase.total)
        // shortcut: two runs with equal reports read as "did not run"; a run id from the computer would settle it.
        sent != null && report != null && report != sent.reportBefore -> CleanupStage.Report(report)
        phase == CleanupPhase.Scanning -> CleanupStage.Scanning
        sent != null -> CleanupStage.Stopped(view.refused)
        phase is CleanupPhase.Failed -> CleanupStage.Failed(phase.message)
        phase == CleanupPhase.Report && view.scan != null -> CleanupStage.Review
        else -> CleanupStage.Closed
    }
}
