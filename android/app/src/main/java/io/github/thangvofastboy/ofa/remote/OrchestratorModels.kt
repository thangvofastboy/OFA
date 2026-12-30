package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject

data class CompanySummary(
    val slug: String,
    val name: String,
    val active: Boolean,
    val members: Int,
    val repos: Int,
)

data class CompanyListData(
    val active: String,
    val companies: List<CompanySummary>,
    val skipped: List<String>,
)

data class BudgetData(
    val company: String,
    val name: String,
    val period: String,
    val since: String,
    val estimate: Boolean,
    val spendUsd: Double,
    val softUsd: Double?,
    val hardUsd: Double?,
    val state: String,
)

data class DigestMember(val member: String, val spendUsd: Double)
data class DigestActivity(val kind: String, val count: Long)

data class DigestData(
    val company: String,
    val since: String,
    val spendUsd: Double,
    val members: List<DigestMember>,
    val activity: List<DigestActivity>,
    val waiting: Int,
)

data class RoutineSummary(
    val name: String,
    val company: String,
    val enabled: Boolean,
    val cron: String,
    val catchUp: String,
    val nextRun: String?,
    val lastRun: String?,
    val lastOutcome: String?,
    val repo: String?,
    val issue: String?,
    val member: String?,
    val persona: String?,
    val agent: String?,
    val model: String?,
    val host: String?,
)

data class RoutineListData(
    val company: String,
    val routines: List<RoutineSummary>,
)

data class ModelSpend(
    val model: String,
    val costMicroUsd: Long,
    val samples: Long,
)

data class RunSpend(
    val run: String?,
    val host: String?,
    val branch: String?,
    val costMicroUsd: Long,
    val samples: Long,
)

data class CostReportData(
    val totalUsd: Double,
    val models: List<ModelSpend>,
    val runs: List<RunSpend>,
)

data class GateEntry(
    val kind: String,
    val state: String,
    val round: Int?,
    val max: Int?,
    val flaky: Long?,
    val findings: Int?,
    val reason: String?,
)

data class GateStatusData(
    val run: String,
    val branch: String?,
    val gates: List<GateEntry>,
)

data class TimelineEntry(
    val seq: Long,
    val at: String,
    val kind: String,
    val actor: String,
    val detail: String?,
)

data class TimelineData(
    val run: String,
    val branch: String?,
    val review: String?,
    val next: Long?,
    val entries: List<TimelineEntry>,
)

data class OrgMember(
    val id: String,
    val name: String,
    val role: String,
    val roleName: String?,
    val depth: Int,
    val reportsTo: String?,
    val persona: String?,
    val kind: String?,
    val model: String?,
    val host: String?,
)

data class OrgChartData(
    val company: String,
    val members: List<OrgMember>,
)

data class PersonaSummary(
    val id: String,
    val name: String,
    val emoji: String?,
    val description: String,
)

data class PersonaDetail(
    val id: String,
    val name: String,
    val emoji: String?,
    val description: String,
    val body: String,
)

data class OrchestratorItem(
    val identifier: String,
    val title: String,
    val state: String,
    val url: String?,
    val author: String?,
    val labels: List<String>,
    val pullRequest: Long?,
)

data class AgentMessageEntry(
    val at: String,
    val from: String?,
    val to: String,
    val outcome: String,
    val text: String,
    val note: String?,
)

private fun JSONObject.optDoubleOrNull(key: String): Double? =
    if (has(key) && !isNull(key)) optDouble(key).takeIf { !it.isNaN() } else null

private fun JSONObject.optLongOrNull(key: String): Long? =
    if (has(key) && !isNull(key)) optLong(key) else null

private fun JSONObject.optIntOrNull(key: String): Int? =
    if (has(key) && !isNull(key)) optInt(key) else null

private fun JSONObject.stringList(key: String): List<String> {
    val array = optJSONArray(key) ?: return emptyList()
    return buildList {
        for (index in 0 until array.length()) {
            array.optString(index)?.takeIf { it.isNotEmpty() }?.let(::add)
        }
    }
}

private fun JSONArray.toObjectList(): List<JSONObject> = buildList {
    for (index in 0 until length()) {
        optJSONObject(index)?.let(::add)
    }
}

internal fun JSONObject.toCompanyListData() = CompanyListData(
    active = text("active") ?: "default",
    companies = objects("companies").mapNotNull { obj ->
        val slug = obj.text("slug") ?: return@mapNotNull null
        CompanySummary(
            slug = slug,
            name = obj.text("name") ?: slug,
            active = obj.optBoolean("active"),
            members = obj.optInt("members"),
            repos = obj.optInt("repos"),
        )
    },
    skipped = stringList("skipped"),
)

internal fun JSONObject.toBudgetData() = BudgetData(
    company = text("company") ?: "default",
    name = text("name") ?: (text("company") ?: "default"),
    period = text("period") ?: "",
    since = text("since") ?: "",
    estimate = optBoolean("estimate", true),
    spendUsd = optDouble("spend_usd", 0.0).takeIf { !it.isNaN() } ?: 0.0,
    softUsd = optDoubleOrNull("soft_usd"),
    hardUsd = optDoubleOrNull("hard_usd"),
    state = text("state") ?: "unknown",
)

internal fun JSONObject.toDigestData() = DigestData(
    company = text("company") ?: "default",
    since = text("since") ?: "",
    spendUsd = optDouble("spend_usd", 0.0).takeIf { !it.isNaN() } ?: 0.0,
    members = objects("members").mapNotNull { obj ->
        val name = obj.text("member") ?: return@mapNotNull null
        DigestMember(name, obj.optDouble("spend_usd", 0.0).takeIf { !it.isNaN() } ?: 0.0)
    },
    activity = objects("activity").mapNotNull { obj ->
        val kind = obj.text("kind") ?: return@mapNotNull null
        DigestActivity(kind, obj.optLong("count"))
    },
    waiting = optInt("waiting"),
)

internal fun JSONObject.toRoutineListData() = RoutineListData(
    company = text("company") ?: "default",
    routines = objects("routines").mapNotNull { obj ->
        val name = obj.text("name") ?: return@mapNotNull null
        RoutineSummary(
            name = name,
            company = obj.text("company") ?: "",
            enabled = obj.optBoolean("enabled"),
            cron = obj.text("cron") ?: "",
            catchUp = obj.text("catch_up") ?: "",
            nextRun = obj.text("next_run"),
            lastRun = obj.text("last_run"),
            lastOutcome = obj.text("last_outcome"),
            repo = obj.text("repo"),
            issue = obj.text("issue"),
            member = obj.text("member"),
            persona = obj.text("persona"),
            agent = obj.text("agent"),
            model = obj.text("model"),
            host = obj.text("host"),
        )
    },
)

internal fun JSONObject.toCostReportData() = CostReportData(
    totalUsd = optDouble("total_usd", 0.0).takeIf { !it.isNaN() } ?: 0.0,
    models = objects("models").mapNotNull { obj ->
        val model = obj.text("model") ?: return@mapNotNull null
        ModelSpend(
            model = model,
            costMicroUsd = obj.optLong("cost_micro_usd"),
            samples = obj.optLong("samples"),
        )
    },
    runs = objects("runs").map { obj ->
        RunSpend(
            run = obj.text("run"),
            host = obj.text("host"),
            branch = obj.text("branch"),
            costMicroUsd = obj.optLong("cost_micro_usd"),
            samples = obj.optLong("samples"),
        )
    },
)

private val GATE_ORDER = listOf("checks", "e2e", "review")

internal fun JSONObject.toGateStatusData(): GateStatusData {
    val map = optJSONObject("gates")
    val entries = buildList {
        if (map != null) {
            val keys = buildList {
                for (kind in GATE_ORDER) if (map.has(kind)) add(kind)
                val iter = map.keys()
                while (iter.hasNext()) {
                    val key = iter.next()
                    if (key !in GATE_ORDER) add(key)
                }
            }
            for (kind in keys) {
                val obj = map.optJSONObject(kind) ?: continue
                add(
                    GateEntry(
                        kind = kind,
                        state = obj.text("state") ?: "pending",
                        round = obj.optIntOrNull("round"),
                        max = obj.optIntOrNull("max"),
                        flaky = obj.optLongOrNull("flaky"),
                        findings = obj.optIntOrNull("findings"),
                        reason = obj.text("reason"),
                    ),
                )
            }
        }
    }
    return GateStatusData(
        run = text("run") ?: "",
        branch = text("branch"),
        gates = entries,
    )
}

private fun timelineDetail(payload: JSONObject?): String? {
    if (payload == null) return null
    return listOf("branch", "text", "verdict", "gate", "checkpoint", "reason", "note")
        .firstNotNullOfOrNull { payload.text(it) }
}

internal fun JSONObject.toTimelineData() = TimelineData(
    run = text("run") ?: "",
    branch = text("branch"),
    review = text("review"),
    next = optLongOrNull("next"),
    entries = objects("entries").map { obj ->
        TimelineEntry(
            seq = obj.optLong("seq"),
            at = obj.text("at") ?: "",
            kind = obj.text("kind") ?: "",
            actor = obj.text("actor") ?: "",
            detail = timelineDetail(obj.optJSONObject("payload")),
        )
    },
)

internal fun JSONObject.toOrgChartData() = OrgChartData(
    company = text("company") ?: "default",
    members = objects("members").mapNotNull { obj ->
        val id = obj.text("id") ?: return@mapNotNull null
        OrgMember(
            id = id,
            name = obj.text("name") ?: id,
            role = obj.text("role") ?: "",
            roleName = obj.text("role_name"),
            depth = obj.optInt("depth").coerceAtLeast(0),
            reportsTo = obj.text("reports_to"),
            persona = obj.text("persona"),
            kind = obj.text("kind"),
            model = obj.text("model"),
            host = obj.text("host"),
        )
    },
)

internal fun JSONArray.toPersonaList(): List<PersonaSummary> = toObjectList().mapNotNull { obj ->
    val id = obj.text("id") ?: return@mapNotNull null
    PersonaSummary(
        id = id,
        name = obj.text("name") ?: id,
        emoji = obj.text("emoji"),
        description = obj.text("description") ?: "",
    )
}

internal fun JSONObject.toPersonaDetail(): PersonaDetail? {
    val id = text("id") ?: return null
    return PersonaDetail(
        id = id,
        name = text("name") ?: id,
        emoji = text("emoji"),
        description = text("description") ?: "",
        body = optString("body", ""),
    )
}

internal fun JSONArray.toOrchestratorItems(): List<OrchestratorItem> = toObjectList().mapNotNull { obj ->
    val identifier = obj.text("identifier") ?: return@mapNotNull null
    OrchestratorItem(
        identifier = identifier,
        title = obj.text("title") ?: "",
        state = obj.text("state") ?: "",
        url = obj.text("url"),
        author = obj.text("author"),
        labels = obj.stringList("labels"),
        pullRequest = obj.optLongOrNull("pull_request"),
    )
}

internal fun JSONObject.toAgentMessageLog(): List<AgentMessageEntry> = objects("entries").map { obj ->
    AgentMessageEntry(
        at = obj.text("at") ?: "",
        from = obj.text("from"),
        to = obj.text("to") ?: "",
        outcome = obj.text("outcome") ?: "",
        text = optString("text", ""),
        note = obj.text("note"),
    )
}

private val VALID_GATES = setOf("checks", "e2e", "review")
private val VALID_VERDICTS = setOf("approve", "changes", "ready")

internal fun companyUseArgs(slug: String): List<String>? =
    slug.trim().takeIf { it.isNotEmpty() }?.let { listOf("company", "use", it) }

internal fun routineRunArgs(name: String, company: String? = null): List<String>? {
    val trimmed = name.trim()
    if (trimmed.isEmpty()) return null
    return buildList {
        add("routine")
        add("run")
        val slug = company?.trim()?.takeIf { it.isNotEmpty() }
        if (slug != null) {
            add("--company")
            add(slug)
        }
        add(trimmed)
    }
}

internal fun gateStatusArgs(run: String): List<String>? =
    run.trim().takeIf { it.isNotEmpty() }?.let { listOf("gate", "status", "--run", it) }

internal fun gateRunArgs(gate: String, run: String): List<String>? {
    val g = gate.trim().lowercase()
    val r = run.trim()
    if (g !in VALID_GATES || r.isEmpty()) return null
    return listOf("gate", "run", g, "--run", r)
}

internal fun timelineArgs(run: String, limit: Int = 25): List<String>? =
    run.trim().takeIf { it.isNotEmpty() }?.let { listOf("timeline", it, "--limit", limit.coerceIn(1, 100).toString()) }

internal fun retryArgs(run: String): List<String>? =
    run.trim().takeIf { it.isNotEmpty() }?.let { listOf("retry", it) }

internal fun reviewVerdictArgs(verdict: String, run: String, repo: String, note: String? = null): List<String>? {
    val v = verdict.trim().lowercase()
    val r = run.trim()
    val p = repo.trim()
    if (v !in VALID_VERDICTS || r.isEmpty() || p.isEmpty()) return null
    return buildList {
        add("review")
        add("verdict")
        add(v)
        add("--run")
        add(r)
        add("--repo")
        add(p)
        val n = note?.trim()?.takeIf { it.isNotEmpty() }
        if (n != null) {
            add("--note")
            add(n)
        }
    }
}

internal fun fanOutArgs(prompt: String, agentKind: String, count: Int): List<String>? {
    val p = prompt.trim()
    val k = agentKind.trim().lowercase()
    if (p.isEmpty() || k.isEmpty()) return null
    return listOf("fan-out", "--agent", "$k:${count.coerceIn(1, 8)}", p)
}

internal fun messageSendArgs(toPane: String, text: String): List<String>? {
    val pane = toPane.trim()
    val body = text.trim()
    if (pane.isEmpty() || body.isEmpty()) return null
    return listOf("message", "send", "--to", pane, body)
}

internal fun orchestratorItemsArgs(repo: String): List<String>? =
    repo.trim().takeIf { it.isNotEmpty() }?.let { listOf("orchestrator", "items", "--repo", it) }

internal fun personaShowArgs(id: String): List<String>? =
    id.trim().takeIf { it.isNotEmpty() }?.let { listOf("persona", "show", it) }

internal fun openRepoPaths(tabs: List<Tab>): List<String> =
    tabs.mapNotNull { it.cwd?.trim()?.takeIf(String::isNotEmpty) }.distinct().sorted()

/** Set from resources when the activity starts, as [relayedNote] runs outside composition. */
internal var needsApprovalNote = "Approve this phone in Settings on the computer first"

internal fun relayedNote(relayed: Relayed): String? = when (relayed) {
    is Relayed.Ran -> relayed.output.text("message")
    is Relayed.Started -> null
    is Relayed.NeedsTerminal -> relayed.message
    is Relayed.ConfirmOnComputer -> relayed.message
    is Relayed.NeedsApproval -> needsApprovalNote
    is Relayed.NotNow -> relayed.message
    is Relayed.Failed -> relayed.message
    is Relayed.Refused -> relayed.message
    is Relayed.BadCommand -> relayed.message
    is Relayed.TicketSpent -> relayed.message
    is Relayed.TargetChanged -> relayed.message
    is Relayed.UseTypedRoute -> relayed.message
    is Relayed.ConfirmRequired -> relayed.text
}
