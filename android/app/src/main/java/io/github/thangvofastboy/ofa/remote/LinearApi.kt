package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URI
import kotlin.math.roundToInt

private const val LINEAR_ENDPOINT = "https://api.linear.app/graphql"
private const val LINEAR_CONNECT_MS = 8_000
private const val LINEAR_READ_MS = 15_000
private const val LINEAR_MAX_BYTES = 2 * 1024 * 1024

class LinearException(val status: Int, message: String) : Exception(message)

data class LinearViewer(
    val id: String,
    val name: String,
    val email: String?,
)

data class LinearWorkflowState(
    val id: String,
    val name: String,
    val type: String,
    val color: String?,
    val position: Double,
)

data class LinearCycle(
    val id: String,
    val name: String?,
    val number: Int,
    val progress: Double,
    val startsAt: String?,
    val endsAt: String?,
)

data class LinearTeam(
    val id: String,
    val key: String,
    val name: String,
    val states: List<LinearWorkflowState>,
    val activeCycle: LinearCycle?,
)

data class LinearProject(
    val id: String,
    val name: String,
    val state: String,
    val progress: Double,
    val targetDate: String?,
    val leadName: String?,
    val teamIds: List<String>,
)

data class LinearIssue(
    val id: String,
    val identifier: String,
    val title: String,
    val description: String?,
    val priority: Int,
    val state: LinearWorkflowState,
    val assigneeName: String?,
    val creatorName: String?,
    val labels: List<String>,
    val url: String?,
    val updatedAt: String?,
    val teamId: String,
    val teamKey: String,
    val projectId: String? = null,
    val projectName: String? = null,
)

data class LinearWorkspace(
    val viewer: LinearViewer?,
    val teams: List<LinearTeam>,
    val projects: List<LinearProject> = emptyList(),
)

data class LinearProjectSummary(
    val project: LinearProject,
    val total: Int,
    val active: Int,
    val done: Int,
    val percent: Int,
)

data class LinearProgress(
    val total: Int,
    val backlog: Int,
    val todo: Int,
    val inProgress: Int,
    val done: Int,
    val canceled: Int,
    val completionPercent: Int,
)

fun priorityLabel(priority: Int): String = when (priority) {
    1 -> "P0"
    2 -> "P1"
    3 -> "P2"
    4 -> "P3"
    else -> "—"
}

fun summarizeLinearIssues(issues: List<LinearIssue>): LinearProgress {
    var backlog = 0
    var todo = 0
    var inProgress = 0
    var done = 0
    var canceled = 0
    for (issue in issues) {
        when (issue.state.type) {
            "backlog", "triage" -> backlog += 1
            "unstarted" -> todo += 1
            "started" -> inProgress += 1
            "completed" -> done += 1
            "canceled" -> canceled += 1
            else -> todo += 1
        }
    }
    val activeTotal = issues.size - canceled
    val pct = if (activeTotal <= 0) 0 else ((done * 100.0) / activeTotal).roundToInt().coerceIn(0, 100)
    return LinearProgress(
        total = issues.size,
        backlog = backlog,
        todo = todo,
        inProgress = inProgress,
        done = done,
        canceled = canceled,
        completionPercent = pct,
    )
}

fun filterLinearIssues(
    issues: List<LinearIssue>,
    query: String,
    stateType: String?,
    mineOnly: Boolean,
    viewerName: String?,
    teamIds: Set<String> = emptySet(),
    assigneeFilter: String? = null,
    projectId: String? = null,
    priority: Int? = null,
): List<LinearIssue> {
    val needle = query.trim().lowercase()
    return issues.filter { issue ->
        if (teamIds.isNotEmpty() && issue.teamId !in teamIds) return@filter false
        if (stateType != null) {
            val matchesType = when (stateType) {
                "backlog" -> issue.state.type == "backlog" || issue.state.type == "triage"
                else -> issue.state.type == stateType
            }
            if (!matchesType) return@filter false
        }
        val effectiveAssignee = when {
            assigneeFilter != null -> assigneeFilter
            mineOnly -> "__mine__"
            else -> null
        }
        when (effectiveAssignee) {
            null -> {}
            "__mine__" -> if (!viewerName.isNullOrBlank() && !issue.assigneeName.equals(viewerName, ignoreCase = true)) return@filter false
            "__unassigned__" -> if (!issue.assigneeName.isNullOrBlank()) return@filter false
            else -> if (!issue.assigneeName.equals(effectiveAssignee, ignoreCase = true)) return@filter false
        }
        when (projectId) {
            null -> {}
            "__none__" -> if (issue.projectId != null) return@filter false
            else -> if (issue.projectId != projectId) return@filter false
        }
        if (priority != null && issue.priority != priority) return@filter false
        if (needle.isNotEmpty()) {
            val hit = issue.identifier.lowercase().contains(needle) ||
                issue.title.lowercase().contains(needle) ||
                (issue.description?.lowercase()?.contains(needle) == true) ||
                (issue.assigneeName?.lowercase()?.contains(needle) == true) ||
                (issue.projectName?.lowercase()?.contains(needle) == true) ||
                issue.labels.any { it.lowercase().contains(needle) }
            if (!hit) return@filter false
        }
        true
    }
}

fun summarizeLinearProjects(
    projects: List<LinearProject>,
    issues: List<LinearIssue>,
    teamIds: Set<String> = emptySet(),
    query: String = "",
): List<LinearProjectSummary> {
    val needle = query.trim().lowercase()
    val byProj = issues
        .filter { teamIds.isEmpty() || it.teamId in teamIds }
        .filter { it.projectId != null }
        .groupBy { it.projectId!! }
    val matchingProjects = projects.filter { proj ->
        val matchesTeam = teamIds.isEmpty() || proj.teamIds.any { it in teamIds } || proj.id in byProj
        val matchesQuery = needle.isEmpty() ||
            proj.name.lowercase().contains(needle) ||
            (proj.leadName?.lowercase()?.contains(needle) == true)
        matchesTeam && matchesQuery
    }
    return matchingProjects.map { proj ->
        val list = byProj[proj.id].orEmpty()
        val done = list.count { it.state.type == "completed" }
        val active = list.count { it.state.type == "started" }
        val nonCanceled = list.count { it.state.type != "canceled" }
        val pct = if (nonCanceled > 0) {
            ((done * 100.0) / nonCanceled).roundToInt().coerceIn(0, 100)
        } else {
            (proj.progress * 100.0).roundToInt().coerceIn(0, 100)
        }
        LinearProjectSummary(proj, list.size, active, done, pct)
    }.sortedWith(compareByDescending<LinearProjectSummary> { it.active }.thenByDescending { it.total }.thenBy { it.project.name.lowercase() })
}

fun earliestStateOfType(states: List<LinearWorkflowState>, type: String): LinearWorkflowState? =
    states.filter { it.type == type }.minByOrNull { it.position }

fun buildDispatchPrompt(issue: LinearIssue, extraNote: String = ""): String = buildString {
    append("Work on Linear issue ${issue.identifier}: ${issue.title}\n")
    append("Priority: ${priorityLabel(issue.priority)} · Current state: ${issue.state.name}\n")
    issue.description?.trim()?.takeIf { it.isNotEmpty() }?.let { desc ->
        append("\nDetails:\n")
        append(desc.take(2400))
        append('\n')
    }
    extraNote.trim().takeIf { it.isNotEmpty() }?.let { note ->
        append("\nInstructions:\n")
        append(note)
        append('\n')
    }
}.trim()

fun buildCustomTaskPrompt(title: String, description: String): String = buildString {
    append("Task: ${title.trim()}")
    description.trim().takeIf { it.isNotEmpty() }?.let { desc ->
        append("\n\nDetails:\n")
        append(desc.take(2400))
    }
}

/**
 * Direct HTTPS GraphQL client for Linear (`https://api.linear.app/graphql`),
 * working independently from desktop availability.
 */
class LinearApi(private val apiKey: String) {
    suspend fun fetchWorkspace(): LinearWorkspace {
        val query = """
            query {
              viewer { id name email }
              teams(first: 50) {
                nodes {
                  id key name
                  states { nodes { id name type color position } }
                  activeCycle { id name number progress startsAt endsAt }
                }
              }
              projects(first: 50) {
                nodes {
                  id name state progress targetDate
                  lead { name }
                  teams(first: 10) { nodes { id } }
                }
              }
            }
        """.trimIndent()
        val data = post(query)
        val viewer = data.optJSONObject("viewer")?.let { v ->
            LinearViewer(
                id = v.text("id") ?: "",
                name = v.text("name") ?: "",
                email = v.text("email"),
            )
        }
        val teams = data.optJSONObject("teams")?.objects("nodes").orEmpty().map { t ->
            val states = t.optJSONObject("states")?.objects("nodes").orEmpty().map { s ->
                s.toWorkflowState()
            }.sortedBy { it.position }
            val cycle = t.optJSONObject("activeCycle")?.let { c ->
                LinearCycle(
                    id = c.text("id") ?: "",
                    name = c.text("name"),
                    number = c.optInt("number"),
                    progress = c.optDouble("progress", 0.0).takeUnless(Double::isNaN) ?: 0.0,
                    startsAt = c.text("startsAt"),
                    endsAt = c.text("endsAt"),
                )
            }
            LinearTeam(
                id = t.text("id") ?: "",
                key = t.text("key") ?: "",
                name = t.text("name") ?: "",
                states = states,
                activeCycle = cycle,
            )
        }
        val projects = data.optJSONObject("projects")?.objects("nodes").orEmpty().mapNotNull { p ->
            val id = p.text("id") ?: return@mapNotNull null
            val name = p.text("name") ?: return@mapNotNull null
            LinearProject(
                id = id,
                name = name,
                state = p.text("state") ?: "started",
                progress = p.optDouble("progress", 0.0).takeUnless(Double::isNaN) ?: 0.0,
                targetDate = p.text("targetDate"),
                leadName = p.optJSONObject("lead")?.text("name"),
                teamIds = p.optJSONObject("teams")?.objects("nodes").orEmpty().mapNotNull { it.text("id") },
            )
        }
        return LinearWorkspace(viewer, teams, projects)
    }

    suspend fun fetchIssues(teamId: String, includeClosed: Boolean = true): List<LinearIssue> =
        fetchIssuesForTeams(listOf(teamId), includeClosed)

    suspend fun fetchIssuesForTeams(teamIds: List<String>, includeClosed: Boolean = true): List<LinearIssue> {
        if (teamIds.isEmpty()) return emptyList()
        val filter = if (includeClosed) {
            "filter: { team: { id: { in: \$teamIds } } }"
        } else {
            "filter: { team: { id: { in: \$teamIds } }, state: { type: { nin: [\"completed\", \"canceled\"] } } }"
        }
        val query = """
            query(${"$"}teamIds: [ID!]!) {
              issues(first: 100, orderBy: updatedAt, $filter) {
                nodes {
                  id identifier title description priority url updatedAt
                  state { id name type color position }
                  assignee { name }
                  creator { name }
                  project { id name }
                  labels { nodes { name } }
                  team { id key }
                }
              }
            }
        """.trimIndent()
        val vars = JSONObject().put("teamIds", org.json.JSONArray(teamIds))
        val data = post(query, vars)
        return data.optJSONObject("issues")?.objects("nodes").orEmpty().map { it.toLinearIssue(teamIds.first()) }
    }

    suspend fun updateIssueState(issueId: String, stateId: String): Boolean {
        val query = """
            mutation(${"$"}id: String!, ${"$"}stateId: String!) {
              issueUpdate(id: ${"$"}id, input: { stateId: ${"$"}stateId }) { success }
            }
        """.trimIndent()
        val data = post(query, JSONObject().put("id", issueId).put("stateId", stateId))
        return data.optJSONObject("issueUpdate")?.optBoolean("success") == true
    }

    suspend fun createIssue(teamId: String, title: String, description: String?, priority: Int = 0): LinearIssue {
        val query = """
            mutation(${"$"}teamId: String!, ${"$"}title: String!, ${"$"}description: String, ${"$"}priority: Int) {
              issueCreate(input: { teamId: ${"$"}teamId, title: ${"$"}title, description: ${"$"}description, priority: ${"$"}priority }) {
                success
                issue {
                  id identifier title description priority url updatedAt
                  state { id name type color position }
                  assignee { name }
                  creator { name }
                  labels { nodes { name } }
                  team { id key }
                }
              }
            }
        """.trimIndent()
        val vars = JSONObject()
            .put("teamId", teamId)
            .put("title", title.trim())
            .put("priority", priority)
        description?.trim()?.takeIf { it.isNotEmpty() }?.let { vars.put("description", it) }
        val data = post(query, vars)
        val created = data.optJSONObject("issueCreate") ?: throw LinearException(200, "Linear returned empty issueCreate")
        if (!created.optBoolean("success")) throw LinearException(200, "Linear rejected issue creation")
        return created.optJSONObject("issue")?.toLinearIssue(teamId)
            ?: throw LinearException(200, "Linear did not return created issue")
    }

    suspend fun addComment(issueId: String, body: String): Boolean {
        val query = """
            mutation(${"$"}issueId: String!, ${"$"}body: String!) {
              commentCreate(input: { issueId: ${"$"}issueId, body: ${"$"}body }) { success }
            }
        """.trimIndent()
        val data = post(query, JSONObject().put("issueId", issueId).put("body", body.trim()))
        return data.optJSONObject("commentCreate")?.optBoolean("success") == true
    }

    private suspend fun post(query: String, variables: JSONObject = JSONObject()): JSONObject =
        withContext(Dispatchers.IO) {
            val payload = JSONObject().put("query", query).put("variables", variables).toString().toByteArray()
            val conn = (URI(LINEAR_ENDPOINT).toURL().openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                doOutput = true
                useCaches = false
                instanceFollowRedirects = false
                connectTimeout = LINEAR_CONNECT_MS
                readTimeout = LINEAR_READ_MS
                setRequestProperty("Content-Type", "application/json")
                setRequestProperty("Authorization", linearAuthHeader(apiKey))
                setRequestProperty("User-Agent", "OFA-Remote-Android")
            }
            try {
                conn.outputStream.use { it.write(payload) }
                val status = conn.responseCode
                val stream = if (status in 200..299) conn.inputStream else conn.errorStream
                val text = stream?.use(::readBounded) ?: ""
                if (status == 401 || status == 403) {
                    throw LinearException(status, "Linear refused the API key")
                }
                if (status == 429) {
                    throw LinearException(status, "Linear rate limit reached")
                }
                val json = runCatching { JSONObject(text) }.getOrNull()
                    ?: throw LinearException(status, "HTTP $status")
                json.optJSONArray("errors")?.optJSONObject(0)?.text("message")?.let { msg ->
                    throw LinearException(status, msg.take(200))
                }
                if (status !in 200..299) throw LinearException(status, "HTTP $status")
                json.optJSONObject("data") ?: throw LinearException(status, "Empty Linear response")
            } catch (e: IOException) {
                throw LinearException(0, e.message ?: "Network error")
            } finally {
                conn.disconnect()
            }
        }
}

private fun JSONObject.toWorkflowState() = LinearWorkflowState(
    id = text("id") ?: "",
    name = text("name") ?: "",
    type = text("type") ?: "unstarted",
    color = text("color"),
    position = optDouble("position", 0.0).takeUnless(Double::isNaN) ?: 0.0,
)

private fun JSONObject.toLinearIssue(fallbackTeamId: String): LinearIssue {
    val stateObj = optJSONObject("state")
    val teamObj = optJSONObject("team")
    val projectObj = optJSONObject("project")
    return LinearIssue(
        id = text("id") ?: "",
        identifier = text("identifier") ?: "",
        title = text("title") ?: "",
        description = text("description"),
        priority = optInt("priority", 0),
        state = stateObj?.toWorkflowState() ?: LinearWorkflowState("", "Open", "unstarted", null, 0.0),
        assigneeName = optJSONObject("assignee")?.text("name"),
        creatorName = optJSONObject("creator")?.text("name"),
        labels = optJSONObject("labels")?.objects("nodes").orEmpty().mapNotNull { it.text("name") },
        url = text("url"),
        updatedAt = text("updatedAt"),
        teamId = teamObj?.text("id") ?: fallbackTeamId,
        teamKey = teamObj?.text("key") ?: "",
        projectId = projectObj?.text("id"),
        projectName = projectObj?.text("name"),
    )
}

private fun readBounded(stream: InputStream): String {
    val out = ByteArrayOutputStream()
    val buf = ByteArray(16 * 1024)
    while (true) {
        val n = stream.read(buf)
        if (n < 0) break
        if (out.size() + n > LINEAR_MAX_BYTES) throw LinearException(0, "Linear response too large")
        out.write(buf, 0, n)
    }
    return out.toString(Charsets.UTF_8.name())
}
