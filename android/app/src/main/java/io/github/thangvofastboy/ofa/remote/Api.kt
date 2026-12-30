package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.launch
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.FlowCollector
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.InputStreamReader
import java.net.HttpURLConnection
import java.net.Inet6Address
import java.net.InetAddress
import java.net.SocketTimeoutException
import java.net.URI
import java.text.Normalizer

/** OFA's answer when it is not 2xx: the HTTP status and its `{error, message}`. */
/** `body` is the computer's whole error reply, for the replies that carry more than a code (a confirm's nonce, a refusal's reason). */
class ApiError(val status: Int, val code: String?, message: String, val body: JSONObject? = null) : Exception(message)

/** The address resolves outside the ranges OFA serves, so no request is sent. */
class NotPermitted(val host: String) : Exception("$host is not on Tailscale, a private network, or this device")

/** A pairing's answer: the device token, and the details that wake the computer when it gave some. */
class Paired(val token: String, val wake: Wake?)

/** One message of the live feed. */
sealed interface Live {
    data class Summary(val overview: Overview) : Live
    data class Queue(val items: List<Proposal>) : Live
    data class AgentList(val agents: Agents) : Live
    data class Terminal(val screen: Screen) : Live
    data class HealthUpdate(val health: Health) : Live
    data class Notifications(val seq: Long, val items: List<RemoteNotice>) : Live
    /** The terminal is off, or its secret is wrong; `error` says which. */
    data class TerminalRefused(val error: ApiError) : Live
    /** OFA did not answer for something it sends; the last values still hold. */
    data object Unavailable : Live
}

/** Safe, non-destructive commands OFA lets a phone run on the computer's window. */
enum class Desk(val wire: String) {
    Workspace("workspace"),
    Tab("tab"),
    SplitRight("split_right"),
    SplitDown("split_down"),
    NextTab("next_tab"),
    PreviousTab("previous_tab"),
    MoveTabNext("move_tab_next"),
    MoveTabPrevious("move_tab_previous"),
    ReopenClosedTab("reopen_closed_tab"),
    FocusLeft("focus_left"),
    FocusRight("focus_right"),
    FocusUp("focus_up"),
    FocusDown("focus_down"),
    NextPane("next_pane"),
    PreviousPane("previous_pane"),
    LastPane("last_pane"),
    Zoom("zoom"),
    ClearPane("clear_pane"),
    SwapLeft("swap_left"),
    SwapRight("swap_right"),
    SwapUp("swap_up"),
    SwapDown("swap_down"),
    ResizeLeft("resize_left"),
    ResizeRight("resize_right"),
    ResizeUp("resize_up"),
    ResizeDown("resize_down"),
    Back("back"),
    Forward("forward"),
    PreviousWorkspace("previous_workspace"),
    NextWorkspace("next_workspace"),
    PreviousAgent("previous_agent"),
    NextAgent("next_agent"),
    ToggleSidebar("toggle_sidebar"),
    ToggleStatusBar("toggle_status_bar"),
    ToggleZenMode("toggle_zen_mode"),
    ToggleIdeMode("toggle_ide_mode"),
    ToggleExplorer("toggle_explorer"),
    ToggleInterface("toggle_interface"),
    ToggleFullScreen("toggle_full_screen"),
    IncreaseFontSize("increase_font_size"),
    DecreaseFontSize("decrease_font_size"),
    ResetFontSize("reset_font_size"),
    Find("find"),
    Palette("palette"),
    Settings("settings"),
    Themes("themes"),
    Sessions("sessions"),
    DevicesOverview("devices_overview"),
    AppProcesses("app_processes"),
    Logs("logs"),
    NewBrowserTab("new_browser_tab"),
    OpenOrchestrator("open_orchestrator"),
    WorktreeNotes("worktree_notes"),
    CycleWindows("cycle_windows"),
    FindInFiles("find_in_files"),
    GoToFile("go_to_file"),
    GoToSymbol("go_to_symbol"),
    Keybinds("keybindings"),
    NewWindow("new_window"),
    NewWorktree("new_worktree"),
    OpenWorktree("open_worktree"),
    ResumePalette("resume_palette"),
    SplitEditor("split_editor"),
    WorkspacePicker("workspace_picker"),
    Reconnect("reconnect"),
    ReloadConfig("reload_config"),
}

/** Why the computer did not click where the phone tapped. */
enum class ClickRefusal { NoMouse, Changed, Popup, Outside }

/** The computer's `reason`; one this app does not know is kept silent, as `Outside` is. */
internal fun clickRefusal(reason: String?): ClickRefusal = when (reason) {
    "no_mouse" -> ClickRefusal.NoMouse
    "changed" -> ClickRefusal.Changed
    "popup" -> ClickRefusal.Popup
    else -> ClickRefusal.Outside
}

/**
 * A file name an HTTP header can carry: Android refuses any header value
 * outside printable ASCII, so `ảnh chụp.jpg` goes as `anh_chup.jpg`. The
 * computer cleans the name again before it uses it.
 */
fun headerName(name: String): String {
    val plain = Normalizer.normalize(name.replace('đ', 'd').replace('Đ', 'D'), Normalizer.Form.NFD)
        .filterNot { Character.getType(it) == Character.NON_SPACING_MARK.toInt() }
    val ascii = plain.map { if (it.isLetterOrDigit() && it.code < 128 || it in "._-") it else '_' }.joinToString("")
    return ascii.take(MAX_FILE_NAME).ifEmpty { "file" }
}

private fun inputBody(input: Input): JSONObject = when (input) {
    is Input.Text -> JSONObject().put("text", input.text)
    is Input.Key -> JSONObject().put("key", input.name)
    is Input.Ctrl -> JSONObject().put("key", "char").put("char", input.letter.toString()).put("ctrl", true)
}

/** A line's inputs as one request: `{"inputs": [input, ...]}`, typed in order, all or none. */
internal fun batchBody(batch: List<Input>): JSONObject = JSONObject().put("inputs", JSONArray(batch.map(::inputBody)))

internal const val MAX_BATCH_INPUTS = 64
internal const val MAX_BATCH_TEXT = 2048

/** `inputs` cut, in order, into batches the computer takes: [MAX_BATCH_INPUTS] each, [MAX_BATCH_TEXT] code points of text. */
internal fun inputBatches(inputs: List<Input>): List<List<Input>> {
    val out = mutableListOf<List<Input>>()
    var batch = mutableListOf<Input>()
    var text = 0
    for (input in inputs) {
        val size = if (input is Input.Text) input.text.codePointCount(0, input.text.length) else 0
        if (batch.isNotEmpty() && (batch.size == MAX_BATCH_INPUTS || text + size > MAX_BATCH_TEXT)) {
            out += batch
            batch = mutableListOf()
            text = 0
        }
        batch += input
        text += size
    }
    if (batch.isNotEmpty()) out += batch
    return out
}

/**
 * Whether the computer refused a batch as an older OFA does: it reads `{"inputs"}` as one input
 * with no key and answers 400 `bad_request`. A newer one refuses a bad batch as `bad_inputs`.
 */
internal fun refusesBatch(failure: ApiError): Boolean = failure.status == 400 && failure.code == "bad_request"

/** A failure after part of the input reached the pane: never [NotSent] nor a 4xx, so it is never resent. */
class PartlyTyped(cause: Exception) : Exception(cause.message, cause)

/** Whether `failure`, or the failure under [PartlyTyped], is OFA refusing this phone's pairing. */
fun signsOut(failure: Throwable): Boolean {
    val cause = if (failure is PartlyTyped) failure.cause else failure
    return cause is ApiError && cause.status == 401
}

/** `failure` as the caller sees it once `sent` requests to type succeeded. */
internal fun afterTyping(failure: Exception, sent: Int): Exception = if (sent == 0) failure else PartlyTyped(failure)

/** Typed into the focused pane: `{"text"}`, `{"key"}`, or `{"key":"char","char","ctrl":true}`. */
sealed interface Input {
    data class Text(val text: String) : Input
    data class Key(val name: String) : Input
    data class Ctrl(val letter: Char) : Input
}

// Larger than a full 512 KiB screen once its escapes are JSON-encoded.
private const val MAX_RESPONSE = 4 * 1024 * 1024

/** An IPv6 link-local address, which needs a zone a URL cannot carry well. */
private fun needsName(address: InetAddress) = address is Inet6Address && address.isLinkLocalAddress

/**
 * Lines of at most `max` characters, without their line break. It reads in
 * chunks, as `readLine` does, but unlike it never holds a line of any length.
 */
internal class LineReader(private val source: java.io.Reader, private val max: Int) {
    private val buffer = CharArray(8192)
    private var start = 0
    private var end = 0

    /** The next line, or null at the end. */
    fun line(): String? {
        val line = StringBuilder()
        while (true) {
            if (start == end) {
                val read = source.read(buffer)
                start = 0
                if (read == -1) {
                    end = 0
                    return if (line.isEmpty()) null else line.toString()
                }
                end = read
            }
            var stop = start
            while (stop < end && buffer[stop] != '\n') stop++
            line.appendRange(buffer, start, stop)
            if (line.length > max) throw IOException("live line too long")
            if (stop < end) {
                start = stop + 1
                return line.removeSuffix("\r").toString()
            }
            start = end
        }
    }
}
private const val CONNECT_MS = 8_000
private const val READ_MS = 15_000
// A picture of a few megabytes over a slow link.
private const val UPLOAD_MS = 60_000
// The computer reads GitHub for a check's log or a merge: up to two 20 s requests.
private const val GITHUB_MS = 50_000
/** The largest file the computer takes from the phone. */
const val MAX_UPLOAD = 8 * 1024 * 1024
private const val MAX_FILE_NAME = 120
// The feed pings once per pass of its loop, every 10 s, and a stalled computer UI stretches a
// pass to about 22 s; a longer silence than that means the link is gone.
private const val STREAM_READ_MS = 30_000
/** A profile switch stops one agent and starts another, about 30 s on the computer. */
private const val SWITCH_READ_MS = 60_000

/** A command send: up to the window's wait, `SUBMIT_DELAY` and Enter's own wait on the computer. */
private const val SEND_COMMAND_READ_MS = 30_000
private const val PERMIT_TTL_NS = 60_000_000_000L
/** Set by the app's Tailscale proxy (`android/tailnet/proxy.go`) when it could not reach the computer. */
private const val TAILNET_NOT_SENT = "X-Ofa-Not-Sent"

/** Only the app's own proxy's 502 proves nothing was sent; the header on any other reply is not trusted. */
internal fun tailnetNotSent(viaProxy: Boolean, status: Int, header: String?): Boolean =
    viaProxy && status == 502 && header != null

/** An address [Api] checked and, when the app's Tailscale node carries it, the node's proxy. */
private class Target(val address: InetAddress, val proxy: TailnetProxy?)

/**
 * One paired OFA, spoken to over its remote-control HTTP API
 * (`crates/ofa/src/remote/api.rs`). Connections are kept alive between calls:
 * a finished call leaves its connection to the pool, and only a failed one is
 * closed. The live feed (`/api/stream`) is one long reply in server-sent events.
 */
class Api(val origin: String, private val token: String?) {
    private val host = URI(origin).host.removePrefix("[").removeSuffix("]")

    /** Round-trip time of the last successful HTTP request in milliseconds, measured monotonically. */
    @Volatile
    var lastRttMs: Long? = null
        private set

    // Android caches a lookup for about two seconds and the feed asks often, so
    // a passed check is reused instead of resolving on every request. The
    // address it passed is the one connected to, so the name cannot resolve
    // somewhere else between the check and the connection.
    private val pin = AddressPin(host, PERMIT_TTL_NS) { proxied ->
        // Through the node a name is a tailnet peer, never the system's DNS.
        // An IPv6 link-local address can only be reached by name (see `open`),
        // so every other address is tried before it.
        if (proxied) listOfNotNull(Tailnet.resolve(host)) else InetAddress.getAllByName(host).sortedBy(::needsName)
    }

    /** Cleared once this computer answered a batch as an older OFA does: it then gets one input per request. */
    @Volatile
    private var batches = true

    suspend fun pair(code: String, name: String): Paired {
        val answer = post("/api/pair", JSONObject().put("code", code).put("name", name))
        return Paired(answer.getString("token"), answer.optJSONObject("device")?.optJSONObject("wake")?.toWake())
    }

    /** The details that wake this computer, which it keeps for its paired phones; a 404 means an OFA without the route. */
    suspend fun wakeInfo(): JSONObject = get("/api/wake-info")

    /** Asks the computer to open its Clean up drawer for a person there to confirm; a 403 means the computer has it off. */
    suspend fun askCleanup() {
        post("/api/cleanup/ask", JSONObject())
    }

    /** The computer's clean up view, parsed off the main thread. Never opens or scans; a 404 means an OFA without it. */
    suspend fun cleanup(secret: String? = null): CleanupView =
        get("/api/cleanup", secretHeader(secret)).let { withContext(Dispatchers.Default) { it.toCleanupView() } }

    /** Opens the computer's drawer, which scans; a 429 means it was just asked, so the caller goes on to [cleanup]. */
    suspend fun cleanupOpen(secret: String? = null) {
        post("/api/cleanup/open", JSONObject(), secretHeader(secret))
    }

    /** Asks the computer to remove the lines `ids` of `scan` after its countdown; a 409 `changed` means list again. */
    suspend fun cleanupRemove(scan: CleanupScan, ids: Collection<Long>, secret: String? = null): CleanupStarted =
        post("/api/cleanup/remove", cleanupRemoveBody(scan, ids), secretHeader(secret)).toCleanupStarted()

    /** Cancels a removal still counting down; a 409 `nothing_pending` means it already went ahead. */
    suspend fun cleanupCancel(scan: CleanupScan, secret: String? = null) {
        post("/api/cleanup/cancel", cleanupScanBody(scan), secretHeader(secret))
    }

    /** Changes automatic clean up; a first turn-on fails `409 confirm_needed` until it is sent again with the nonce. */
    suspend fun cleanupAuto(change: AutoChange, confirm: String? = null, secret: String? = null): CleanupAuto? =
        post("/api/cleanup/auto", autoChangeBody(change, confirm), secretHeader(secret)).optJSONObject("auto")?.toCleanupAuto()

    /** Runs the schedule's clean up now on the computer itself, never on its SSH devices. */
    suspend fun cleanupAutoRun(secret: String? = null): AutoStarted =
        post("/api/cleanup/auto/run", JSONObject(), secretHeader(secret)).toAutoStarted()

    /** Changes junk process clean up; a first turn-on fails `409 confirm_needed` until it is sent again with the nonce. */
    suspend fun cleanupJunk(change: JunkChange, confirm: String? = null, secret: String? = null): CleanupJunk? =
        post("/api/cleanup/junk", junkChangeBody(change, confirm), secretHeader(secret)).optJSONObject("junk")?.toCleanupJunk()

    /** Looks for junk processes now on the computer itself; stops processes only, never containers. */
    suspend fun cleanupJunkRun(secret: String? = null): JunkStarted =
        post("/api/cleanup/junk/run", JSONObject(), secretHeader(secret)).toJunkStarted()

    /** Cancels the automatic run `run`, in whatever step it is. */
    suspend fun cleanupAutoCancel(run: Long, secret: String? = null) {
        post("/api/cleanup/auto/cancel", autoCancelBody(run), secretHeader(secret))
    }

    /** Asks AI (or safe desktop rules) to pick phone-eligible cleanup items; 404 means older desktop OFA. */
    suspend fun cleanupAiPick(secret: String? = null): CleanupAiPick =
        post("/api/cleanup/ai-pick", JSONObject(), secretHeader(secret)).toCleanupAiPick()

    /** The computer's agent tasks and limits; a 403 means its terminal access is off, a 404 an OFA without tasks. */
    suspend fun agentTasks(secret: String? = null): AgentTaskList =
        get("/api/tasks", secretHeader(secret)).let { withContext(Dispatchers.Default) { it.toAgentTaskList() } }

    /** One task with its prompt and report; the task may sit under a `task` key. */
    suspend fun agentTask(id: Long, secret: String? = null): AgentTask? =
        get("/api/tasks/$id", secretHeader(secret)).let { (it.optJSONObject("task") ?: it).toAgentTask() }

    /**
     * Starts a new root task in a workspace; sending the limits the phone showed is the user's approval of them.
     * `profile` is the supervisor's claude-swap profile (a name or `auto`); null sends none.
     */
    suspend fun agentTaskStart(goal: String, kind: String, workspaceId: String, hostId: String?, limits: AgentTaskLimits?, secret: String? = null, profile: String? = null) {
        val body = JSONObject().put("goal", goal).put("kind", kind).put("workspace_id", workspaceId)
        hostId?.let { body.put("host", it) }
        profile?.let { body.put("profile", it) }
        limits?.let { body.put("limits", it.toJson()) }
        post("/api/tasks", body, secretHeader(secret))
    }

    /**
     * Approves a waiting task; the state it is in after. It can still be `awaiting_approval` (the
     * tree's total limit is used up), so the caller must not read success as "started".
     * `profile` (a name or `auto`) picks the claude-swap profile; null keeps the one it asked for.
     */
    suspend fun approveTask(id: Long, secret: String? = null, profile: String? = null): AgentTaskState =
        AgentTaskState.parse(post("/api/tasks/$id/approve", profileBody(profile), secretHeader(secret)).optString("state"))

    suspend fun denyTask(id: Long, secret: String? = null) {
        post("/api/tasks/$id/deny", JSONObject(), secretHeader(secret))
    }

    suspend fun cancelTask(id: Long, secret: String? = null) {
        post("/api/tasks/$id/cancel", JSONObject(), secretHeader(secret))
    }

    /** A local task's work, in the shape of [changes]; 409 `on_host` over SSH, 404 `no_worktree`. */
    suspend fun taskChanges(id: Long, secret: String? = null): Changes = withContext(Dispatchers.IO) {
        get("/api/tasks/$id/changes", secretHeader(secret)).toChanges()
    }

    /** Types `text` (1 to 4096 characters) into a running task's own agent; 409 `not_own_agent`, `not_open`. */
    suspend fun messageTask(id: Long, text: String, secret: String? = null) {
        post("/api/tasks/$id/message", JSONObject().put("text", text), secretHeader(secret))
    }

    /** Re-runs a failed or cancelled sub-task under the same parent; the confirm sheet is the user's approval. */
    suspend fun retryTask(id: Long, secret: String? = null, profile: String? = null) {
        post("/api/tasks/$id/retry", profileBody(profile), secretHeader(secret))
    }

    /**
     * Restarts a running Claude task's agent under `profile` (a name or `auto`) in the same worktree;
     * the confirm sheet is the user's confirmation. The computer stops the agent and waits for the
     * new one, about 30 s, so the read waits longer than usual.
     */
    suspend fun switchTaskProfile(id: Long, profile: String, secret: String? = null): ProfileSwitch =
        post("/api/tasks/$id/profile", JSONObject().put("profile", profile), secretHeader(secret), readMs = SWITCH_READ_MS).let {
            ProfileSwitch(profile = it.text("profile") ?: profile, resumed = it.optBoolean("resumed", false))
        }

    suspend fun pauseTask(id: Long, secret: String? = null) {
        post("/api/tasks/$id/pause", JSONObject(), secretHeader(secret))
    }

    suspend fun resumeTask(id: Long, secret: String? = null) {
        post("/api/tasks/$id/resume", JSONObject(), secretHeader(secret))
    }

    /**
     * Replaces a root's limits `was`, exactly as the phone was shown them, with `limits`.
     * 409 `limits_changed` when they moved meanwhile, `not_running` for a raise on a root
     * that is not running; 403 `kinds_on_computer` when a kind would be added.
     */
    suspend fun editTaskLimits(id: Long, was: AgentTaskLimits, limits: AgentTaskLimits, secret: String? = null) {
        post("/api/tasks/$id/limits", JSONObject().put("was", was.toJson()).put("limits", limits.toJson()), secretHeader(secret))
    }

    /** Opens the root's worktree clean up dialog on the computer, where the user confirms; 409 `no_window`, `window_busy`. */
    suspend fun askTaskTidy(id: Long, secret: String? = null) {
        post("/api/tasks/$id/tidy", JSONObject(), secretHeader(secret))
    }

    suspend fun caffeine(): CaffeineMode = get("/api/caffeine").toCaffeineMode()

    suspend fun setCaffeine(mode: CaffeineMode, secret: String? = null): CaffeineMode =
        post("/api/caffeine", JSONObject().put("mode", mode.wire), secretHeader(secret)).toCaffeineMode()

    suspend fun claudeActivity(secret: String? = null): ClaudeActivity {
        val raw = get("/api/claude/activity", secretHeader(secret))
        return withContext(Dispatchers.Default) { raw.toClaudeActivity() }
    }

    /** The sub-agents of each of these Claude Code panes, at most 16 of them. */
    suspend fun claudeSubAgents(panes: List<String>, secret: String? = null): Map<String, List<ActivityJob>> {
        val raw = post("/api/claude/sub_agents", JSONObject().put("panes", JSONArray(panes)), secretHeader(secret))
        return withContext(Dispatchers.Default) { raw.toSubAgents() }
    }

    /** The bottom rows of these listed agents' screens, at most 12, one per ask in its order; 404 from an older OFA. */
    suspend fun peekAgents(asks: List<PeekAsk>, secret: String? = null): List<PeekPane> {
        val raw = post("/api/agents/peek", peekBody(asks), secretHeader(secret))
        return withContext(Dispatchers.Default) { raw.toPeekPanes(asks) }
    }

    suspend fun cost(refresh: Boolean = false): CostSummary {
        val raw = if (refresh) {
            post("/api/cost/refresh", JSONObject())
        } else {
            get("/api/cost")
        }
        return raw.toCostSummary()
    }

    suspend fun checkpoints(secret: String? = null): CheckpointList =
        get("/api/checkpoints", secretHeader(secret)).let { withContext(Dispatchers.Default) { it.toCheckpointList() } }

    suspend fun createCheckpoint(label: String, secret: String? = null): String? =
        post("/api/checkpoints", JSONObject().put("label", label), secretHeader(secret)).text("id")

    suspend fun checkpointDiff(from: String, secret: String? = null): CheckpointDiff =
        post("/api/checkpoints/diff", JSONObject().put("from", from), secretHeader(secret))
            .let { withContext(Dispatchers.Default) { it.toCheckpointDiff() } }

    suspend fun prStack(): List<PrStackItem> =
        get("/api/pr/stack").let { withContext(Dispatchers.Default) { it.toPrStack() } }

    suspend fun notebook(secret: String? = null): List<NotebookItem> =
        get("/api/notebook", secretHeader(secret)).let { withContext(Dispatchers.Default) { it.toNotebookList() } }

    suspend fun createNotebookNote(kind: String, title: String, body: String, secret: String? = null): NotebookItem? =
        post("/api/notebook", JSONObject().put("kind", kind).put("title", title).put("body", body), secretHeader(secret)).toNotebookNote()

    suspend fun toggleNotebookNote(id: String, field: String, secret: String? = null): NotebookItem? =
        post("/api/notebook/toggle", JSONObject().put("id", id).put("field", field), secretHeader(secret)).toNotebookNote()

    suspend fun deleteNotebookNote(id: String, secret: String? = null) {
        post("/api/notebook/delete", JSONObject().put("id", id), secretHeader(secret))
    }

    suspend fun lessons(secret: String? = null): LessonsList =
        get("/api/lessons", secretHeader(secret)).let { withContext(Dispatchers.Default) { it.toLessonsList() } }

    suspend fun addLesson(text: String, kind: String, secret: String? = null): LessonsList =
        post("/api/lessons", JSONObject().put("text", text).put("kind", kind), secretHeader(secret)).toLessonsList()

    suspend fun pinLesson(number: Int, pinned: Boolean, secret: String? = null): LessonsList =
        post("/api/lessons", JSONObject().put("number", number).put("pinned", pinned), secretHeader(secret)).toLessonsList()

    suspend fun editLesson(number: Int, text: String, secret: String? = null): LessonsList =
        post("/api/lessons", JSONObject().put("number", number).put("text", text), secretHeader(secret)).toLessonsList()

    suspend fun forgetLesson(number: Int, secret: String? = null): LessonsList =
        post("/api/lessons", JSONObject().put("number", number).put("forget", true), secretHeader(secret)).toLessonsList()

    suspend fun securityAlerts(): SecurityOverview =
        get("/api/security").let { withContext(Dispatchers.Default) { it.toSecurityOverview() } }

    suspend fun qualityGates(): List<GateRunItem> =
        get("/api/gates").let { withContext(Dispatchers.Default) { it.toGatesOverview() } }

    suspend fun sendReviewFeedback(notes: List<DiffLineComment>, secret: String? = null) {
        post("/api/review/feedback", reviewFeedbackBody(notes), secretHeader(secret))
    }

    suspend fun readClipboard(secret: String? = null): ClipboardPayload =
        get("/api/clipboard", secretHeader(secret)).toClipboardPayload()

    suspend fun writeClipboard(text: String, secret: String? = null) {
        post("/api/clipboard", JSONObject().put("text", text), secretHeader(secret))
    }

    suspend fun pcAppState(): PcAppState =
        get("/api/app/state").toPcAppState()

    suspend fun setPcTheme(theme: String, secret: String? = null) {
        post("/api/app/theme", JSONObject().put("theme", theme), secretHeader(secret))
    }

    suspend fun ringPcBell(secret: String? = null) {
        post("/api/app/bell", JSONObject(), secretHeader(secret))
    }

    /** The one-shot calls, for an OFA that predates the live feed. */
    // Parsed off the main thread: the bubble and the old polling ask often.
    suspend fun overview(): Overview = get("/api/overview").let { withContext(Dispatchers.Default) { it.toOverview() } }

    suspend fun queue(): List<Proposal> = get("/api/queue").let { withContext(Dispatchers.Default) { it.toProposals() } }

    suspend fun agents(): Agents = get("/api/agents").let { withContext(Dispatchers.Default) { it.toAgents() } }

    /** The computer's CPU, memory and disk; a 404 means an OFA without the route. */
    suspend fun health(): Health = get("/api/health").toHealth()

    /** Top processes on this computer; a 404 means an OFA without the route. */
    suspend fun processes(): ProcessList = get("/api/processes").let { withContext(Dispatchers.Default) { it.toProcessList() } }

    /** The focused workspace's pull request; null when it has none. */
    suspend fun pullRequest(): PullRequestView? = get("/api/pr").toPullRequest()

    /**
     * The end of check `index`'s log, as listed by [pullRequest]; a 404 means it has none or the OFA lacks the route.
     * Gated as the terminal is: a CI log can hold as much as a diff.
     */
    suspend fun pullRequestLog(index: Int, secret: String?): CheckLog =
        get("/api/pr/log/$index", secretHeader(secret), readMs = GITHUB_MS).toCheckLog()

    /**
     * Merges the focused pull request at `head`, the commit the phone showed, by `method`.
     * Sent once and never retried: a timeout leaves the outcome to be read from the next [pullRequest].
     */
    suspend fun mergePullRequest(head: String, method: String): MergeResult =
        post("/api/pr/merge", JSONObject().put("head", head).put("method", method), readMs = GITHUB_MS).toMergeResult()

    /** The focused terminal, or `null` while it is still at `known`. */
    suspend fun screen(known: String?, paneOnly: Boolean, secret: String?): Screen? {
        val headers = buildMap {
            known?.let { put("X-OFA-Screen", it) }
            if (paneOnly) put("X-OFA-Pane", "focused")
            secret?.let { put("X-OFA-Terminal-Secret", it) }
        }
        val body = get("/api/terminal", headers)
        return if (body.optBoolean("unchanged")) null else withContext(Dispatchers.Default) { body.toScreen() }
    }

    suspend fun decide(id: Long, approve: Boolean) {
        post("/api/decide", JSONObject().put("ids", JSONArray().put(id)).put("approve", approve))
    }

    suspend fun stop(): String? = post("/api/stop", JSONObject()).text("message")

    suspend fun unpair() {
        post("/api/unpair", JSONObject())
    }

    /** Stars or unstars `paneId`'s agent on the computer; a 404 means the pane is gone or the OFA lacks the route. */
    suspend fun favorite(paneId: String, favorite: Boolean, hostId: String? = null) {
        val body = JSONObject().put("pane_id", paneId).put("favorite", favorite)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/agents/favorite", body)
    }

    /** Shows `paneId`'s agent in the terminal; the computer's focus moves with it. */
    suspend fun focus(paneId: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("pane_id", paneId)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/terminal/focus", body, secretHeader(secret))
    }

    suspend fun focusWorkspace(id: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("workspace_id", id)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/terminal/focus", body, secretHeader(secret))
    }

    suspend fun focusTab(id: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("tab_id", id)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/terminal/focus", body, secretHeader(secret))
    }

    /** Renames tab `tabId` on the computer; `name` is already [tabName]-checked. A 404 means an OFA without the route. */
    suspend fun renameTab(tabId: String, name: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("tab_id", tabId).put("name", name)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/tabs/rename", body, secretHeader(secret))
    }

    /** Renames pane `paneId` on the computer; `name` is already [tabName]-checked. */
    suspend fun renamePane(paneId: String, name: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("pane_id", paneId).put("name", name)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/panes/rename", body, secretHeader(secret))
    }

    /** Renames workspace `workspaceId` on the computer; `name` is already [tabName]-checked. A 404 means an OFA without the route. */
    suspend fun renameWorkspace(workspaceId: String, name: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("workspace_id", workspaceId).put("name", name)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/workspaces/rename", body, secretHeader(secret))
    }

    /** Starts a worktree from workspace `workspaceId`'s repository on `branch` ([branchName]-checked, empty for Herdr's). */
    suspend fun newWorktree(workspaceId: String, branch: String, secret: String?) {
        val body = JSONObject().put("workspace_id", workspaceId)
        if (branch.isNotEmpty()) body.put("branch", branch)
        post("/api/worktrees/new", body, secretHeader(secret))
    }

    /** Opens a workspace, tab or split on the computer: one of `Desk`'s commands. */
    /** Runs an `ofa` command on the computer; see [runControl]. */
    suspend fun control(body: JSONObject, secret: String?): String =
        requestText("/api/control", body, secretHeader(secret))

    suspend fun command(desk: Desk, secret: String?) {
        post("/api/command", JSONObject().put("command", desk.wire), secretHeader(secret))
    }

    /** Opens a new tab in the focused workspace and focuses it, optionally named `name`. */
    suspend fun createTab(name: String?, secret: String?) {
        post("/api/command", createTabBody(name), secretHeader(secret))
    }

    /** Closes `tabId` on the computer (or specified remote `hostId`). */
    suspend fun closeTab(tabId: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("tab_id", tabId)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/tabs/close", body, secretHeader(secret))
    }

    /** Opens a new tab in the same workspace and directory as `tabId`. */
    suspend fun duplicateTab(tabId: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("tab_id", tabId)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/tabs/duplicate", body, secretHeader(secret))
    }

    /** Closes `paneId` on the computer (or specified remote `hostId`). */
    suspend fun closeAgent(paneId: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("pane_id", paneId)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/agents/close", body, secretHeader(secret))
    }

    /** Opens a new tab in the same workspace and directory as `paneId`. */
    suspend fun duplicateAgent(paneId: String, secret: String?, hostId: String? = null) {
        val body = JSONObject().put("pane_id", paneId)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/agents/duplicate", body, secretHeader(secret))
    }

    /** Opens `url` (or a blank browser tab when null) on the PC app; returns true if embedded tab. */
    suspend fun openPcBrowserTab(url: String?, secret: String?): Boolean {
        val body = JSONObject()
        if (!url.isNullOrBlank()) body.put("url", url.trim())
        return post("/api/app/browser/open", body, secretHeader(secret)).optBoolean("embedded", false)
    }

    /** Brings the active OFA desktop window to the foreground. */
    suspend fun focusPcWindow(secret: String?) {
        post("/api/app/focus", JSONObject(), secretHeader(secret))
    }

    /** Types into `paneId` without moving the computer's focus. */
    suspend fun typeInto(paneId: String, input: Input, secret: String?, hostId: String? = null) {
        val body = inputBody(input).put("pane_id", paneId)
        if (hostId != null) body.put("host_id", hostId)
        post("/api/terminal/input", body, secretHeader(secret))
    }

    /** Scrolls the focused pane: up into its history when `lines` is positive. */
    suspend fun scroll(lines: Int, secret: String?) {
        post("/api/terminal/scroll", JSONObject().put("lines", lines), secretHeader(secret))
    }

    /** Reads buffered scrollback lines above the desktop viewport for smooth mobile scrolling. */
    suspend fun terminalScrollback(lines: Int = 250, beforeRow: Int? = null, secret: String? = null): ScrollbackChunk {
        val body = JSONObject().put("lines", lines.coerceIn(1, 400))
        if (beforeRow != null) body.put("before_row", beforeRow)
        return post("/api/terminal/scrollback", body, secretHeader(secret)).let {
            withContext(Dispatchers.Default) { it.toScrollbackChunk() }
        }
    }

    /**
     * Clicks the character at UTF-16 `offset` of `row` in the screen last
     * shown, whose text was `text`; null when the click was queued.
     */
    suspend fun click(row: Int, offset: Int, text: String, revision: String, paneOnly: Boolean, secret: String?): ClickRefusal? {
        val headers = buildMap {
            if (paneOnly) put("X-OFA-Pane", "focused")
            secret?.let { put("X-OFA-Terminal-Secret", it) }
        }
        val answer = post("/api/terminal/click", JSONObject().put("row", row).put("offset", offset).put("text", text).put("revision", revision), headers)
        return if (answer.optBoolean("queued")) null else clickRefusal(answer.text("reason"))
    }

    /** Pastes a picture into `paneId`, or the focused pane, as the computer's image paste does. */
    suspend fun sendImage(bytes: ByteArray, mime: String, paneId: String?, secret: String?) =
        upload("/api/terminal/image", bytes, mime, paneId, secret, emptyMap())

    /**
     * Puts a file on the computer and pastes its path into `paneId`, or the
     * focused pane, as dropping a file on the computer's terminal does.
     */
    suspend fun sendFile(bytes: ByteArray, name: String, paneId: String?, secret: String?) =
        upload("/api/terminal/file", bytes, "application/octet-stream", paneId, secret, mapOf("X-OFA-File-Name" to headerName(name)))

    private suspend fun upload(
        path: String,
        bytes: ByteArray,
        mime: String,
        paneId: String?,
        secret: String?,
        extra: Map<String, String>,
    ) = withContext(Dispatchers.IO) { Tailnet.use { uploadOnce(path, bytes, mime, paneId, secret, extra) } }

    private fun uploadOnce(
        path: String,
        bytes: ByteArray,
        mime: String,
        paneId: String?,
        secret: String?,
        extra: Map<String, String>,
    ): String {
        refuseUnusableToken()
        val target = checkPermitted()
        val connection = open(path, target, buildMap {
            secret?.let { put("X-OFA-Terminal-Secret", it) }
            paneId?.let { put("X-OFA-Pane-Id", it) }
            putAll(extra)
        })
        return try {
            connection.setRequestProperty("Connection", "close")
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.readTimeout = UPLOAD_MS
            connection.setFixedLengthStreamingMode(bytes.size)
            connection.setRequestProperty("Content-Type", mime)
            connection.setRequestProperty("X-OFA-Remote", "1")
            connection.outputStream.use { it.write(bytes) }
            val status = statusOf(connection, target.proxy != null)
            if (status !in 200..299) throw failure(connection, status)
            connection.inputStream.use(::readBounded)
        } catch (failure: IOException) {
            pin.unreachable(target.address)
            throw failure
        } finally {
            connection.disconnect()
        }
    }

    /** What the agent in `paneId` last said, or null when it has no reply to read (not Claude Code, no transcript yet). */
    suspend fun lastReply(paneId: String, secret: String?): LastReply? {
        val path = replyPath(paneId) ?: return null
        return try {
            get(path, secretHeader(secret)).toLastReply()
        } catch (error: ApiError) {
            if (error.status == 404 && error.code == "no_reply") null else throw error
        }
    }

    /** Structured chat transcript of `paneId`, or [ChatResult.Unavailable] when none exists. */
    suspend fun agentChat(paneId: String, knownRev: String?, secret: String?): ChatResult {
        val path = replyPath(paneId)?.replace("/last-reply", "/chat") ?: return ChatResult.Unavailable
        val headers = buildMap {
            knownRev?.let { put("X-OFA-Chat-Rev", it) }
            putAll(secretHeader(secret))
        }
        return try {
            val body = get(path, headers)
            if (body.optBoolean("unchanged")) ChatResult.Unchanged
            else ChatResult.Updated(withContext(Dispatchers.Default) { body.toChatFeed() })
        } catch (error: ApiError) {
            if (error.status == 404) ChatResult.Unavailable else throw error
        }
    }

    /**
     * The menu the agent in `paneId` waits on, read from the computer's screen; null when it
     * shows none. Only the focused pane is read: another answers 409. A 404 `not_found` means
     * an OFA without the route, which keeps the number chips.
     */
    suspend fun question(paneId: String, secret: String?): AgentQuestion? {
        val path = questionPath(paneId) ?: return null
        return get(path, secretHeader(secret)).toQuestion()
    }

    /** Takes `choice` of `question`; 409 when the computer's screen no longer shows that question. */
    suspend fun answer(paneId: String, question: AgentQuestion, choice: QuestionChoice, text: String?, secret: String?) {
        val path = questionPath(paneId) ?: return
        post(path, answerBody(question, choice, text), secretHeader(secret))
    }

    /** This machine's listening ports, and which the phone has opened. */
    suspend fun ports(secret: String?): Ports = get("/api/ports", secretHeader(secret)).toPorts()

    /** Recent PC & agent notifications; empty when running against an older OFA build. */
    suspend fun notifications(): Pair<Long, List<RemoteNotice>> = try {
        get("/api/notifications").toNotifications()
    } catch (error: ApiError) {
        if (error.status == 404) 0L to emptyList() else throw error
    }

    /** The focused workspace's uncommitted changes, with their diff, parsed off the main thread. */
    suspend fun changes(secret: String?, against: String? = null, commit: String? = null): Changes = withContext(Dispatchers.IO) {
        val againstClean = against?.trim()?.takeIf { it.isNotEmpty() }
        val commitClean = commit?.trim()?.takeIf { it.isNotEmpty() }
        if (againstClean == null && commitClean == null) {
            get("/api/changes", secretHeader(secret)).toChanges()
        } else {
            val body = JSONObject().apply {
                againstClean?.let { put("against", it) }
                commitClean?.let { put("commit", it) }
            }
            post("/api/changes/scope", body, secretHeader(secret)).toChanges()
        }
    }

    /** Opens `port` of the computer to this phone; the page's address on the computer's host. */
    suspend fun share(port: Int, secret: String?): String {
        val public = post("/api/share", JSONObject().put("port", port), secretHeader(secret)).getInt("public")
        val shown = if (':' in host) "[$host]" else host
        return "http://$shown:$public/"
    }

    suspend fun unshare(port: Int, secret: String?) {
        post("/api/unshare", JSONObject().put("port", port), secretHeader(secret))
    }

    suspend fun refreshUsage() {
        post("/api/usage/refresh", JSONObject())
    }

    suspend fun switchProfile(name: String) {
        post("/api/profile", JSONObject().put("name", name))
    }

    /** The claude-swap, /mods and /tutien commands; labels in Vietnamese when `vietnamese`. */
    suspend fun claudeCommands(vietnamese: Boolean, secret: String?): CommandCatalog {
        val headers = secretHeader(secret) + if (vietnamese) mapOf("X-OFA-Lang" to "vi") else emptyMap()
        return get("/api/claude/commands", headers).let { withContext(Dispatchers.Default) { it.toCommandCatalog() } }
    }

    /** Renders `rowId` for one pane; nothing is typed until [sendClaudeCommand] sends the token. */
    suspend fun previewClaudeCommand(rowId: String, slots: List<String>, paneId: String, hostId: String?, secret: String?): CommandPreview =
        post("/api/claude/commands/preview", previewBody(rowId, slots, paneId, hostId), secretHeader(secret)).toCommandPreview()

    /**
     * Types the previewed command. Never retried: a token is used once, whatever followed. The computer
     * waits for the window and for Claude's prompt before Enter, so it reads longer than other posts.
     */
    suspend fun sendClaudeCommand(token: String, confirmed: Boolean, secret: String?) {
        post("/api/claude/commands/send", sendBody(token, confirmed), secretHeader(secret), readMs = SEND_COMMAND_READ_MS)
    }

    private fun secretHeader(secret: String?) = secret?.let { mapOf("X-OFA-Terminal-Secret" to it) } ?: emptyMap()

    suspend fun type(input: Input, secret: String?) {
        post("/api/terminal/input", inputBody(input), secretHeader(secret))
    }

    /** Types `inputs` into the focused pane: a line in one request (see [typeAll]). */
    suspend fun type(inputs: List<Input>, secret: String?) = typeAll(inputs, secret) { it }

    /** Types `inputs` into `paneId` without moving the computer's focus (see [typeAll]). */
    suspend fun typeInto(paneId: String, inputs: List<Input>, secret: String?, hostId: String? = null) =
        typeAll(inputs, secret) { body -> body.put("pane_id", paneId).apply { if (hostId != null) put("host_id", hostId) } }

    /**
     * Types `inputs` in order, a batch per request where this computer takes one, else one input
     * per request. Once any request succeeded a failure is [PartlyTyped], never [NotSent] or a 4xx,
     * so no caller queues or resends what may be in the pane already.
     */
    private suspend fun typeAll(inputs: List<Input>, secret: String?, aim: (JSONObject) -> JSONObject) {
        var sent = 0
        suspend fun send(body: JSONObject) {
            post("/api/terminal/input", aim(body), secretHeader(secret))
            sent++
        }
        try {
            for (batch in inputBatches(inputs)) {
                if (batch.size == 1 || !batches) {
                    batch.forEach { send(inputBody(it)) }
                    continue
                }
                try {
                    send(batchBody(batch))
                } catch (refused: ApiError) {
                    if (!refusesBatch(refused)) throw refused
                    batch.forEachIndexed { index, input ->
                        send(inputBody(input))
                        // Remembered only once the old shape worked, so a passing refusal costs nothing.
                        if (index == 0) batches = false
                    }
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            throw afterTyping(failure, sent)
        }
    }

    /**
     * The live feed: state as it changes, and the terminal when [terminal] is on.
     * OFA ends the feed after a few minutes, so the flow then completes and the
     * caller reconnects. A refused token throws [ApiError] with status 401.
     */
    fun live(terminal: Boolean, paneOnly: Boolean, secret: String?, health: Boolean = false): Flow<Live> = flow {
        val headers = buildMap {
            if (terminal) put("X-OFA-Terminal", "1")
            if (paneOnly) put("X-OFA-Pane", "focused")
            if (health) put("X-OFA-Health", "1")
            secret?.let { put("X-OFA-Terminal-Secret", it) }
        }
        refuseUnusableToken()
        // The feed counts as one request for as long as it stays open.
        Tailnet.use { stream(headers) }
    }.flowOn(Dispatchers.IO)

    private suspend fun FlowCollector<Live>.stream(headers: Map<String, String>) {
        val target = checkPermitted()
        val connection = open("/api/stream", target, headers)
        // Set before the request starts, which is when the socket takes it.
        connection.readTimeout = STREAM_READ_MS
        try {
            coroutineScope {
                // Leaving the collector closes the socket at once, not after the
                // next heartbeat: the read below blocks and never sees the
                // cancellation, so a child that does closes the socket under it.
                val closer = launch {
                    try {
                        awaitCancellation()
                    } finally {
                        connection.disconnect()
                    }
                }
                try {
                    read(connection, target.proxy != null) { emit(it) }
                } finally {
                    closer.cancel()
                }
            }
        } catch (failure: IOException) {
            // Closed on purpose when the collector left; anything else is real.
            if (currentCoroutineContext().isActive) {
                pin.unreachable(target.address)
                throw failure
            }
        } finally {
            connection.disconnect()
        }
    }

    /** Reads the event stream on `connection`, handing each part to `emit`. */
    private suspend fun read(connection: HttpURLConnection, viaTailnet: Boolean, emit: suspend (Live) -> Unit) {
        val status = statusOf(connection, viaTailnet)
        if (status !in 200..299) throw failure(connection, status)
        run {
            InputStreamReader(connection.inputStream, Charsets.UTF_8).use { reader ->
                val lines = LineReader(reader, MAX_RESPONSE)
                var name = ""
                val data = StringBuilder()
                while (true) {
                    val line = lines.line() ?: break
                    when {
                        line.isEmpty() -> {
                            if (name.isNotEmpty()) decode(name, data.toString())?.let { emit(it) }
                            name = ""
                            data.setLength(0)
                        }
                        line.startsWith(":") -> Unit
                        line.startsWith("event:") -> name = line.removePrefix("event:").trim()
                        line.startsWith("data:") -> {
                            if (data.isNotEmpty()) data.append('\n')
                            data.append(line.removePrefix("data:").trimStart())
                            // One event is held whole until its blank line; past the
                            // cap a one-shot reply has, the feed is not the computer's.
                            if (data.length > MAX_RESPONSE) throw IOException("live event too large")
                        }
                    }
                }
            }
        }
    }

    private suspend fun get(path: String, headers: Map<String, String> = emptyMap(), readMs: Int = READ_MS) =
        request(path, null, headers, readMs)

    private suspend fun post(path: String, body: JSONObject, headers: Map<String, String> = emptyMap(), readMs: Int = READ_MS) =
        request(path, body, headers, readMs)

    /**
     * A token [Store] could not open is refused here, without a request: a real refusal counts
     * toward locking the API for every phone. A lost one is refused as the computer would (401),
     * so the computer is paired again; an unavailable one is a passing failure, never a 401.
     */
    private fun refuseUnusableToken() {
        when (token) {
            LOST_TOKEN -> throw ApiError(401, TOKEN_LOST, "This phone must be paired again")
            UNAVAILABLE_TOKEN -> throw ApiError(503, VAULT_UNAVAILABLE, "This phone cannot read its saved pairing right now")
        }
    }

    /**
     * Every call routes here, so a saved server whose name now resolves elsewhere
     * is refused too, not only the address typed at pairing. Every address the
     * name resolves to must pass; the first is the one connected to.
     */
    private fun checkPermitted(): Target {
        // Outside the lock: the app's Tailscale node may take seconds to come up,
        // and calls on the other route must not wait for it.
        val proxy = Tailnet.proxyFor(host)
        // Read after: a request that waited through a stop and start must not reuse the old tailnet's address.
        val node = Tailnet.epoch
        return Target(pin.check(proxy != null, node), proxy)
    }

    /** A connection to the address [checkPermitted] gave, for `path` on this computer. */
    private fun open(path: String, target: Target, headers: Map<String, String>): HttpURLConnection {
        val named = URI(origin + path)
        val proxy = target.proxy
        // Sent to the checked address, under the name OFA's host check expects.
        // An IPv6 link-local address needs its zone, which a URL cannot carry
        // well, so it is reached by name: reached only once every other
        // address failed, and then the name is resolved again by the
        // connection, which is the one gap the pinning leaves. The node's
        // proxy takes the name too: it sends the URL's host as Host, and
        // resolves the name from the same peer list the check read.
        val url = if (proxy != null || needsName(target.address)) {
            named
        } else {
            URI(named.scheme, null, target.address.hostAddress, named.port, named.path, named.query, null)
        }
        val connection = (if (proxy != null) url.toURL().openConnection(proxy.proxy) else url.toURL().openConnection()) as HttpURLConnection
        if (url.authority != named.authority) connection.setRequestProperty("Host", named.authority)
        proxy?.let { connection.setRequestProperty("Proxy-Authorization", it.authorization) }
        connection.connectTimeout = CONNECT_MS
        connection.readTimeout = READ_MS
        connection.useCaches = false
        connection.instanceFollowRedirects = false
        token?.let { connection.setRequestProperty("Authorization", "Bearer $it") }
        headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
        return connection
    }

    /**
     * OFA closes a kept-alive connection after idle seconds; Android's pool
     * may still hand that socket out, and the call then fails before OFA ever
     * reads it. A read is retried once on a fresh connection. A write (`POST`)
     * is retried once only when [NotSent] proves zero bytes left the phone.
     */
    private suspend fun request(path: String, body: JSONObject?, headers: Map<String, String>, readMs: Int = READ_MS): JSONObject {
        val (status, text) = requestWithStatus(path, body, headers, readMs)
        // An empty reply, or a JSON null, is an empty object; anything else must parse, or
        // a caller would fail later on a missing field with no hint why.
        if (text.isBlank() || text.trim() == "null") return JSONObject()
        // A reply can be megabytes, and the callers are on the main thread.
        return withContext(Dispatchers.Default) {
            runCatching { JSONObject(text) }.getOrElse {
                throw ApiError(status, "bad_response", "The computer sent a reply this app cannot read")
            }
        }
    }

    private suspend fun requestText(path: String, body: JSONObject?, headers: Map<String, String>, readMs: Int = READ_MS): String =
        requestWithStatus(path, body, headers, readMs).second

    private suspend fun requestWithStatus(
        path: String,
        body: JSONObject?,
        headers: Map<String, String>,
        readMs: Int = READ_MS,
    ): Pair<Int, String> =
        withContext(Dispatchers.IO) {
            // One use of the node for both tries, so the idle stop never comes between them.
            Tailnet.use {
                try {
                    onceText(path, body, headers, blames = body != null, readMs)
                } catch (stale: IOException) {
                    // The node already had its wait; another would pass a notification's time budget.
                    if (stale.cause is TailnetNotReady) throw stale
                    val retryableWrite = body != null && stale is NotSent
                    val retryableRead = body == null && retriesRead(stale, readMs)
                    if (!retryableWrite && !retryableRead) throw stale
                    onceText(path, body, headers, blames = true, readMs)
                }
            }
        }

    /** One request; an I/O failure marks the address unreachable when `blames`. */
    private fun onceText(path: String, body: JSONObject?, headers: Map<String, String>, blames: Boolean, readMs: Int): Pair<Int, String> {
            // A lookup that fails sends nothing: a write may then be queued (Outbox).
            refuseUnusableToken()
            val target = beforeSend { checkPermitted() }
            val startedNs = System.nanoTime()
            val connection = open(path, target, headers)
            connection.readTimeout = readMs
            try {
                if (body != null) {
                    connection.setRequestProperty("Connection", "close")
                    connection.requestMethod = "POST"
                    connection.doOutput = true
                    connection.setRequestProperty("Content-Type", "application/json")
                    connection.setRequestProperty("X-OFA-Remote", "1")
                    // Only a failure to connect is "not sent"; the body, once written, may have been typed.
                    beforeSend { connection.connect() }
                    connection.outputStream.use { it.write(body.toString().toByteArray()) }
                }
                val status = statusOf(connection, target.proxy != null)
                if (status !in 200..299) throw failure(connection, status)
                // Read to the end and close: the connection then returns to the pool.
                val text = connection.inputStream.use(::readBounded)
                lastRttMs = ((System.nanoTime() - startedNs) / 1_000_000L).coerceAtLeast(1L)
                return status to text
            } catch (error: Throwable) {
                connection.disconnect()
                if (blames && error is IOException) pin.unreachable(target.address)
                throw error
            }
    }

    /**
     * The reply's status. Only the app's Tailscale proxy sets [TAILNET_NOT_SENT], when it could not
     * reach the computer: nothing reached OFA, so it fails as a direct connection that was refused.
     */
    private fun statusOf(connection: HttpURLConnection, viaTailnet: Boolean): Int {
        val status = connection.responseCode
        if (tailnetNotSent(viaTailnet, status, connection.getHeaderField(TAILNET_NOT_SENT))) {
            throw NotSent(IOException("The computer did not answer over Tailscale"))
        }
        return status
    }

    private fun failure(connection: HttpURLConnection, status: Int): ApiError {
        val json = connection.errorStream?.use(::readBounded)?.let { runCatching { JSONObject(it) }.getOrNull() }
            ?: JSONObject()
        return ApiError(status, json.text("error"), json.text("message") ?: "HTTP $status", json)
    }
}

/**
 * Whether a read that failed with `failure` is sent once more. A pooled socket OFA closed while idle fails
 * at once, and a silent one after the phone's network moved times out within [READ_MS]; a long read that
 * timed out (a check's log) would only wait, and keep the computer reading GitHub, as long again.
 */
internal fun retriesRead(failure: IOException, readMs: Int): Boolean =
    failure !is SocketTimeoutException || readMs <= READ_MS

internal fun decode(name: String, data: String): Live? = runCatching {
    when (name) {
        "overview" -> Live.Summary(JSONObject(data).toOverview())
        "queue" -> Live.Queue(JSONObject(data).toProposals())
        "agents" -> Live.AgentList(JSONObject(data).toAgents())
        "screen" -> Live.Terminal(JSONObject(data).toScreen())
        "health" -> Live.HealthUpdate(JSONObject(data).toHealth())
        "notifications" -> JSONObject(data).toNotifications().let { (seq, items) -> Live.Notifications(seq, items) }
        "terminal-error" -> JSONObject(data).let {
            Live.TerminalRefused(ApiError(403, it.text("error"), it.text("message") ?: "terminal"))
        }
        "unavailable" -> Live.Unavailable
        else -> null
    }
}.getOrNull()

private fun readBounded(stream: InputStream): String {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(16 * 1024)
    while (true) {
        val n = stream.read(buffer)
        if (n < 0) break
        if (out.size() + n > MAX_RESPONSE) throw ApiError(0, "too_large", "OFA sent too much")
        out.write(buffer, 0, n)
    }
    return out.toString(Charsets.UTF_8.name())
}

internal const val MAX_TEXT = 256

/**
 * What a typed line becomes: NFC text in pieces of at most 256 code points (the
 * server's limit), an Enter between pasted lines, and one at the end when
 * `enter`. Vietnamese keyboards may hand over decomposed marks (`e` + U+0302 +
 * U+0301); NFC sends `ế` as the one character a shell and an editor expect.
 * Control characters are dropped, which the server would refuse anyway.
 */
fun typing(text: String, enter: Boolean): List<Input> {
    val out = mutableListOf<Input>()
    Normalizer.normalize(text, Normalizer.Form.NFC).split('\n').forEachIndexed { index, line ->
        if (index > 0) out += Input.Key("enter")
        // A tab is a key of its own, so pasted indentation reaches the pane.
        line.split('\t').forEachIndexed { piece, part ->
            if (piece > 0) out += Input.Key("tab")
            val points = part.filterNot(Char::isISOControl).codePoints().toArray()
            for (start in points.indices step MAX_TEXT) {
                out += Input.Text(String(points, start, minOf(MAX_TEXT, points.size - start)))
            }
        }
    }
    if (enter) out += Input.Key("enter")
    return out
}

/** Body for `POST /api/command` creating a tab, with an optional name. */
internal fun createTabBody(name: String?): JSONObject =
    JSONObject().put("command", Desk.Tab.wire).apply {
        if (name != null) put("name", name)
    }
