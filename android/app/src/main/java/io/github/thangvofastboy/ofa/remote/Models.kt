package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

data class Overview(
    val company: String?,
    val mode: String?,
    val waiting: Int,
    val summary: String?,
    val digest: String?,
    val device: String?,
    val approve: Boolean,
    val usage: Usage?,
    val profiles: Profiles?,
    /** Claude Code's model, effort and advisor, as the computer's status bar shows them. */
    val claude: String? = null,
    /** Whether the computer lets this phone ask it to open its Clean up drawer. */
    val cleanupRequest: Boolean = false,
)

/** Plan usage as the computer's status bar shows it. */
data class Usage(val providers: List<Provider>, val error: String?)

data class Provider(val name: String, val plan: String?, val error: String?, val windows: List<UsageWindow>)

/** One quota window: percent used and when it resets, in Unix seconds. */
data class UsageWindow(val title: String, val used: Float, val resetsAt: Long?)

/** claude-swap's profiles and the one Claude Code starts from. */
data class Profiles(val current: String?, val list: List<Profile>)

data class Profile(val name: String, val disabled: Boolean, val fiveHour: Double?, val sevenDay: Double?, val note: String?)

/** An agent's pane, which the phone can focus to see its terminal. */
data class Agent(
    val paneId: String,
    val workspaceId: String,
    val label: String,
    val title: String?,
    val status: String,
    val focused: Boolean,
    /** Its Herdr tab; empty from an OFA that predates it. */
    val tabId: String = "",
    /** Rises on every state change, so a new prompt in the same pane differs; null from an older OFA. */
    val stateSeq: Long? = null,
    val favorite: Boolean = false,
)

data class Tab(val id: String, val workspaceId: String, val number: Int, val label: String, val status: String, val focused: Boolean)

data class Agents(val workspaces: List<Workspace>, val agents: List<Agent>, val tabs: List<Tab> = emptyList())

data class Proposal(
    val id: Long,
    val label: String,
    val reason: String?,
    val issue: String?,
    val meta: String,
)

data class Workspace(val id: String?, val label: String, val branch: String?, val status: String, val focused: Boolean)

data class TermColors(val background: Int, val foreground: Int, val cursor: Int, val ansi: List<Int>)

data class Screen(val revision: String, val cols: Int, val rows: Int, val ansi: String, val colors: TermColors)

fun JSONObject.toOverview() = Overview(
    company = text("company"),
    mode = text("mode"),
    waiting = optInt("waiting"),
    summary = text("summary"),
    digest = text("digest"),
    device = text("device"),
    approve = optBoolean("approve"),
    cleanupRequest = optBoolean("cleanup_request"),
    usage = optJSONObject("usage")?.let { usage ->
        Usage(
            providers = usage.objects("providers").map { provider ->
                Provider(
                    name = provider.text("name") ?: "",
                    plan = provider.text("plan"),
                    error = provider.text("error"),
                    windows = provider.objects("windows").map {
                        UsageWindow(
                            title = it.text("title") ?: "",
                            used = it.optDouble("used", 0.0).toFloat().coerceIn(0f, 100f),
                            resetsAt = it.long("resets_at"),
                        )
                    },
                )
            },
            error = usage.text("error"),
        )
    },
    claude = text("claude"),
    profiles = optJSONObject("profiles")?.let { profiles ->
        Profiles(
            current = profiles.text("current"),
            list = profiles.objects("list").map {
                Profile(
                    name = it.text("name") ?: "",
                    disabled = it.optBoolean("disabled"),
                    fiveHour = it.double("five_hour"),
                    sevenDay = it.double("seven_day"),
                    note = it.text("note"),
                )
            },
        )
    },
)

// The queue keys rows by id, and a repeated key crashes it.
fun JSONObject.toProposals(): List<Proposal> = objects("items").map {
    Proposal(
        id = it.getLong("id"),
        label = it.text("label") ?: "",
        reason = it.text("reason"),
        issue = it.text("issue"),
        meta = listOfNotNull(it.text("repo"), it.text("member"), it.text("persona")).joinToString(" · "),
    )
}.distinctBy { it.id }

fun JSONObject.toAgents() = Agents(
    workspaces = objects("workspaces").map {
        Workspace(it.text("id"), it.text("label") ?: "", it.text("branch"), it.text("status") ?: "unknown", it.optBoolean("focused"))
    }.distinctBy { it.id ?: it.label }, // the lists key rows by this, and a repeated key crashes them
    // An OFA that predates agent panes sends none; the list then shows workspaces only.
    agents = objects("agents").map {
        Agent(
            paneId = it.text("pane_id") ?: "",
            workspaceId = it.text("workspace_id") ?: "",
            label = it.text("label") ?: "Agent",
            title = it.text("title"),
            status = it.text("status") ?: "unknown",
            focused = it.optBoolean("focused"),
            tabId = it.text("tab_id") ?: "",
            stateSeq = it.long("state_seq"),
            favorite = it.optBoolean("favorite", false),
        )
    }.filter { it.paneId.isNotEmpty() }.distinctBy { it.paneId },
    tabs = objects("tabs").map {
        Tab(
            id = it.text("id") ?: "",
            workspaceId = it.text("workspace_id") ?: "",
            number = it.optInt("number"),
            label = it.text("label") ?: "",
            status = it.text("status") ?: "unknown",
            focused = it.optBoolean("focused"),
        )
    }.filter { it.id.isNotEmpty() },
)

/** More columns than any terminal has; the computer's own limit is lower. */
private const val MAX_COLS = 1000

fun JSONObject.toScreen(): Screen {
    val theme = getJSONObject("theme")
    val palette: JSONArray = theme.getJSONArray("palette")
    return Screen(
        revision = getString("revision"),
        // Bounded: the screen is drawn and padded per column and row.
        cols = getInt("cols").coerceIn(1, MAX_COLS),
        rows = getInt("rows").coerceIn(1, MAX_ROWS),
        ansi = getString("screen"),
        colors = TermColors(
            background = rgb(theme.optString("background"), 0x000000),
            foreground = rgb(theme.optString("foreground"), 0xffffff),
            cursor = rgb(theme.optString("cursor"), 0xffffff),
            ansi = List(16) { rgb(palette.optString(it), 0x808080) },
        ),
    )
}

/** org.json reads a JSON null as the text "null"; this reads it, and "", as absent. */
internal fun JSONObject.text(key: String): String? =
    if (isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }

internal fun JSONObject.long(key: String): Long? = if (isNull(key)) null else optLong(key)

internal fun JSONObject.double(key: String): Double? = if (isNull(key)) null else optDouble(key).takeUnless(Double::isNaN)

internal fun JSONObject.objects(key: String): List<JSONObject> {
    val array = optJSONArray(key) ?: return emptyList()
    return List(array.length()) { array.optJSONObject(it) }.filterNotNull()
}

/** `#rrggbb` as an opaque ARGB color; OFA's own colors are checked again here. */
fun rgb(hex: String, fallback: Int): Int {
    val ok = hex.length == 7 && hex[0] == '#' && hex.drop(1).all { it.isDigit() || it.lowercaseChar() in 'a'..'f' }
    return (0xff shl 24) or (if (ok) hex.drop(1).toInt(16) else fallback)
}

/** A server on the computer, and the port the phone opens it on when shared. */
data class LocalPort(val port: Int, val process: String, val workspace: String?)

data class Ports(val ports: List<LocalPort>, val shared: Map<Int, Int>)

fun JSONObject.toPorts() = Ports(
    // A server on IPv4 and IPv6 is listed twice; the list keys rows by port.
    ports = objects("ports").map { LocalPort(it.optInt("port"), it.text("process") ?: "", it.text("workspace")) }
        .filter { it.port > 0 }
        .distinctBy { it.port },
    shared = objects("shared").associate { it.optInt("port") to it.optInt("public") },
)

/** One line of a diff: `@` hunk header, `+`, `-`, ` ` context, or `\` Git's remark. */
data class DiffRow(val kind: Char, val text: String)

/** A changed file; `lines` is null when binary, too large, or past what the computer sends. */
data class ChangedFile(
    val path: String,
    val oldPath: String?,
    val status: String,
    val added: Int?,
    val removed: Int?,
    val lines: List<DiffRow>?,
)

/** The focused workspace's uncommitted changes; `more` files were left out. */
data class Changes(val branch: String, val files: List<ChangedFile>, val more: Int)

private fun JSONObject.count(key: String): Int? = if (isNull(key) || !has(key)) null else optInt(key)

fun JSONObject.toChanges() = Changes(
    branch = text("branch") ?: "",
    files = objects("files").map { file ->
        ChangedFile(
            path = file.text("path") ?: "",
            oldPath = file.text("old_path"),
            status = file.text("status") ?: "M",
            added = file.count("added"),
            removed = file.count("removed"),
            lines = if (file.isNull("lines")) null else file.objects("lines").map {
                DiffRow(it.optString("kind").firstOrNull() ?: ' ', it.optString("text"))
            },
        )
    },
    more = optInt("more"),
)

/** One running process from `GET /api/processes`. */
data class ProcessInfo(
    val pid: Int,
    val name: String,
    val cpu: Double,
    val memory: Long,
)

data class ProcessList(
    val total: Int,
    val memoryTotal: Long,
    val processes: List<ProcessInfo>,
)

fun JSONObject.toProcessList() = ProcessList(
    total = optInt("total").coerceAtLeast(0),
    memoryTotal = optLong("memory_total").coerceAtLeast(0L),
    processes = objects("processes").mapNotNull { proc ->
        val pid = proc.optInt("pid")
        if (pid <= 0) return@mapNotNull null
        ProcessInfo(
            pid = pid,
            name = proc.text("name") ?: "unknown",
            cpu = proc.optDouble("cpu", 0.0).takeUnless(Double::isNaN)?.coerceAtLeast(0.0) ?: 0.0,
            memory = proc.optLong("memory").coerceAtLeast(0L),
        )
    }.distinctBy { it.pid },
)

/** Formats memory bytes into concise human units (`1.4 GB`, `256 MB`, `4.2 MB`, `512 KB`). */
fun formatMemory(bytes: Long): String {
    if (bytes <= 0L) return "0 KB"
    val kib = bytes / 1024.0
    val mib = kib / 1024.0
    val gib = mib / 1024.0
    return when {
        gib >= 1.0 -> String.format(java.util.Locale.US, "%.1f GB", gib)
        mib >= 10.0 -> "${mib.toInt()} MB"
        mib >= 1.0 -> String.format(java.util.Locale.US, "%.1f MB", mib)
        else -> "${kib.toInt().coerceAtLeast(1)} KB"
    }
}

sealed interface ChatItem {
    data class User(val text: String) : ChatItem
    data class Assistant(val text: String) : ChatItem
    data class Tool(val name: String, val detail: String, val outcome: String) : ChatItem
    data class Note(val text: String) : ChatItem
}

data class ChatFeed(val revision: String, val messages: List<ChatItem>)

sealed interface ChatResult {
    data class Updated(val feed: ChatFeed) : ChatResult
    data object Unchanged : ChatResult
    data object Unavailable : ChatResult
}

fun JSONObject.toChatFeed(): ChatFeed {
    val items = objects("messages").mapNotNull { m ->
        when (m.text("kind")) {
            "user" -> m.text("text")?.let { ChatItem.User(it) }
            "assistant" -> m.text("text")?.let { ChatItem.Assistant(it) }
            "tool" -> ChatItem.Tool(
                name = m.text("name") ?: "tool",
                detail = m.text("detail") ?: "",
                outcome = m.text("outcome") ?: "running",
            )
            "note" -> m.text("text")?.let { ChatItem.Note(it) }
            else -> null
        }
    }
    return ChatFeed(revision = text("revision") ?: "", messages = items)
}

data class PromptChoice(
    val number: Int,
    val label: String,
    val detail: String?,
    val text: Boolean,
)

data class AgentPrompt(
    val question: List<String>,
    val choices: List<PromptChoice>,
    val selected: Int,
)

sealed interface PromptResult {
    data class Found(val prompt: AgentPrompt?) : PromptResult
    data object Unsupported : PromptResult
}

fun JSONObject.toAgentPromptOrNull(): AgentPrompt? {
    val obj = optJSONObject("prompt") ?: return null
    val qArr = obj.optJSONArray("question") ?: return null
    val question = buildList {
        for (i in 0 until qArr.length()) {
            val line = qArr.optString(i, "")
            if (line.isNotEmpty()) add(line)
        }
    }
    val cArr = obj.optJSONArray("choices") ?: return null
    val choices = buildList {
        for (i in 0 until cArr.length()) {
            val item = cArr.optJSONObject(i) ?: continue
            val number = item.optInt("number", -1)
            val label = item.text("label") ?: continue
            if (number <= 0) continue
            add(
                PromptChoice(
                    number = number,
                    label = label,
                    detail = item.text("detail"),
                    text = item.optBoolean("text", false),
                ),
            )
        }
    }
    if (choices.isEmpty()) return null
    val selected = obj.optInt("selected", 0).coerceIn(0, choices.lastIndex)
    return AgentPrompt(question = question, choices = choices, selected = selected)
}
