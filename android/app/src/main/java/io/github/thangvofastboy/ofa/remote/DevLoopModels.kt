package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

enum class CaffeineMode(val wire: String) {
    Off("off"),
    Pending("pending"),
    Indefinite("indefinite"),
    UntilAgentsFinish("until_agents_finish"),
}

internal fun JSONObject.toCaffeineMode(): CaffeineMode = when (text("state")) {
    "pending" -> CaffeineMode.Pending
    "indefinite" -> CaffeineMode.Indefinite
    "until_agents_finish" -> CaffeineMode.UntilAgentsFinish
    else -> CaffeineMode.Off
}

data class PlanStep(val status: String, val text: String)
data class ActivityJob(val label: String, val state: String, val started: Long?, val ended: Long?)

data class ClaudeActivity(
    val paneId: String,
    val plan: List<PlanStep>,
    val subAgents: List<ActivityJob>,
    val shells: List<ActivityJob>,
    val files: List<String>,
)

private fun JSONObject.jobs(key: String) = objects(key).mapNotNull { obj ->
    val label = obj.text("label") ?: return@mapNotNull null
    ActivityJob(
        label = label,
        state = obj.text("state") ?: "running",
        started = if (obj.has("started") && !obj.isNull("started")) obj.optLong("started") else null,
        ended = if (obj.has("ended") && !obj.isNull("ended")) obj.optLong("ended") else null,
    )
}

/** The `/api/claude/sub_agents` answer, by pane id. */
internal fun JSONObject.toSubAgents(): Map<String, List<ActivityJob>> =
    objects("agents").mapNotNull { agent -> agent.text("pane_id")?.let { it to agent.jobs("sub_agents") } }.toMap()

internal fun JSONObject.toClaudeActivity(): ClaudeActivity {
    val filesArr = optJSONArray("files") ?: JSONArray()
    val files = buildList {
        for (i in 0 until filesArr.length()) {
            filesArr.optString(i)?.takeIf { it.isNotBlank() }?.let(::add)
        }
    }
    return ClaudeActivity(
        paneId = text("pane_id") ?: "",
        plan = objects("plan").mapNotNull { obj ->
            val t = obj.text("text") ?: return@mapNotNull null
            PlanStep(obj.text("status") ?: "pending", t)
        },
        subAgents = jobs("sub_agents"),
        shells = jobs("shells"),
        files = files,
    )
}

data class CostSummary(
    val available: Boolean,
    val todayUsd: String,
    val monthUsd: String,
    val todayTokens: String,
    val monthTokens: String,
    val todayMicro: Long,
    val monthMicro: Long,
)

internal fun JSONObject.toCostSummary() = CostSummary(
    available = optBoolean("available", false),
    todayUsd = text("today_usd") ?: "$0.00",
    monthUsd = text("month_usd") ?: "$0.00",
    todayTokens = text("today_tokens") ?: "0",
    monthTokens = text("month_tokens") ?: "0",
    todayMicro = optLong("today_micro"),
    monthMicro = optLong("month_micro"),
)

data class CheckpointEntry(
    val id: String,
    val created: Long,
    val label: String,
    val branch: String?,
    val files: Long,
    val additions: Long,
    val deletions: Long,
)

data class CheckpointList(val branch: String, val checkpoints: List<CheckpointEntry>)
data class CheckpointDiff(val from: String, val diff: String, val truncated: Boolean)

internal fun JSONObject.toCheckpointList() = CheckpointList(
    branch = text("branch") ?: "",
    checkpoints = objects("checkpoints").mapNotNull { obj ->
        val id = obj.text("id") ?: return@mapNotNull null
        CheckpointEntry(
            id = id,
            created = obj.optLong("created"),
            label = obj.text("label") ?: "",
            branch = obj.text("branch"),
            files = obj.optLong("files"),
            additions = obj.optLong("additions"),
            deletions = obj.optLong("deletions"),
        )
    },
)

internal fun JSONObject.toCheckpointDiff() = CheckpointDiff(
    from = text("from") ?: "",
    diff = optString("diff", ""),
    truncated = optBoolean("truncated", false),
)

data class PrStackItem(
    val workspaceId: String,
    val workspaceName: String,
    val number: Long,
    val title: String,
    val state: String,
    val branch: String,
    val baseBranch: String,
    val parentNumber: Long?,
    val reviewDecision: String,
    val mergeState: String,
    val checksPassed: Long,
    val checksFailed: Long,
    val checksPending: Long,
    val url: String,
)

internal fun JSONObject.toPrStack(): List<PrStackItem> = objects("items").mapNotNull { obj ->
    val number = obj.optLong("number", -1L)
    if (number < 0L) return@mapNotNull null
    PrStackItem(
        workspaceId = obj.text("workspace_id") ?: "",
        workspaceName = obj.text("workspace_name") ?: "",
        number = number,
        title = obj.text("title") ?: "",
        state = obj.text("state") ?: "open",
        branch = obj.text("branch") ?: "",
        baseBranch = obj.text("base_branch") ?: "",
        parentNumber = if (obj.has("parent_number") && !obj.isNull("parent_number")) obj.optLong("parent_number") else null,
        reviewDecision = obj.text("review_decision") ?: "",
        mergeState = obj.text("merge_state") ?: "",
        checksPassed = obj.optLong("checks_passed"),
        checksFailed = obj.optLong("checks_failed"),
        checksPending = obj.optLong("checks_pending"),
        url = obj.text("url") ?: "",
    )
}

data class NotebookItem(
    val id: String,
    val kind: String,
    val title: String,
    val body: String,
    val pinned: Boolean,
    val done: Boolean,
    val updated: String,
)

internal fun JSONObject.toNotebookNote(): NotebookItem? {
    val id = text("id") ?: return null
    return NotebookItem(
        id = id,
        kind = text("kind") ?: "note",
        title = text("title") ?: "",
        body = optString("body", ""),
        pinned = optBoolean("pinned"),
        done = optBoolean("done"),
        updated = text("updated") ?: "",
    )
}

internal fun JSONObject.toNotebookList(): List<NotebookItem> =
    objects("notes").mapNotNull { it.toNotebookNote() }

data class LessonItem(
    val number: Int,
    val kind: String,
    val confidence: Int,
    val pinned: Boolean,
    val seen: Int,
    val text: String,
)

data class LessonsList(val repoId: String?, val lessons: List<LessonItem>)

internal fun JSONObject.toLessonsList() = LessonsList(
    repoId = text("repo_id"),
    lessons = objects("lessons").mapNotNull { obj ->
        val txt = obj.text("text") ?: return@mapNotNull null
        LessonItem(
            number = obj.optInt("number"),
            kind = obj.text("kind") ?: "fact",
            confidence = obj.optInt("confidence", 50),
            pinned = obj.optBoolean("pinned"),
            seen = obj.optInt("seen", 1),
            text = txt,
        )
    },
)

data class SecurityAlertItem(
    val number: Long,
    val severity: String,
    val packageName: String,
    val summary: String,
    val url: String,
)

data class SecurityRepo(
    val name: String,
    val url: String,
    val state: String,
    val total: Long,
    val error: String?,
    val alerts: List<SecurityAlertItem>,
)

data class SecurityOverview(val readAt: String?, val repositories: List<SecurityRepo>)

internal fun JSONObject.toSecurityOverview() = SecurityOverview(
    readAt = text("read_at"),
    repositories = objects("repositories").mapNotNull { repo ->
        val name = repo.text("name") ?: return@mapNotNull null
        SecurityRepo(
            name = name,
            url = repo.text("url") ?: "",
            state = repo.text("state") ?: "open",
            total = repo.optLong("total"),
            error = repo.text("error"),
            alerts = repo.objects("alerts").mapNotNull { alert ->
                val pkg = alert.text("package") ?: return@mapNotNull null
                SecurityAlertItem(
                    number = alert.optLong("number"),
                    severity = alert.text("severity") ?: "low",
                    packageName = pkg,
                    summary = alert.text("summary") ?: "",
                    url = alert.text("url") ?: "",
                )
            },
        )
    },
)

data class GateRunItem(
    val runId: String,
    val branch: String?,
    val persona: String?,
    val e2e: String,
    val e2eLabel: String,
    val codeReview: String,
    val codeReviewLabel: String,
)

internal fun JSONObject.toGatesOverview(): List<GateRunItem> = objects("runs").mapNotNull { obj ->
    val id = obj.text("run_id") ?: return@mapNotNull null
    GateRunItem(
        runId = id,
        branch = obj.text("branch"),
        persona = obj.text("persona"),
        e2e = obj.text("e2e") ?: "pending",
        e2eLabel = obj.text("e2e_label") ?: "pending",
        codeReview = obj.text("code_review") ?: "pending",
        codeReviewLabel = obj.text("code_review_label") ?: "pending",
    )
}

data class DiffLineComment(
    val path: String,
    val line: Int?,
    val side: String,
    val code: String,
    val comment: String,
)

data class ClipboardPayload(val text: String, val truncated: Boolean)

internal fun JSONObject.toClipboardPayload() = ClipboardPayload(
    text = optString("text", ""),
    truncated = optBoolean("truncated", false),
)

internal fun reviewFeedbackBody(notes: List<DiffLineComment>): JSONObject = JSONObject().put(
    "notes",
    JSONArray().apply {
        notes.forEach { n ->
            put(
                JSONObject()
                    .put("path", n.path)
                    .apply { if (n.line != null) put("line", n.line) }
                    .put("side", n.side)
                    .put("code", n.code)
                    .put("comment", n.comment),
            )
        }
    },
)
