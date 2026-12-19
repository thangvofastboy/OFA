package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

/** Fixed-capacity ring buffer keeping the latest metric samples for sparklines. */
class MetricHistory(private val max: Int = 24) {
    private val items = ArrayDeque<Float>(max)

    @Synchronized
    fun add(value: Float) {
        if (!value.isFinite()) return
        val clamped = value.coerceIn(0f, 100f)
        if (items.size >= max) items.removeFirst()
        items.addLast(clamped)
    }

    @Synchronized
    fun samples(): List<Float> = items.toList()

    @Synchronized
    fun clear() = items.clear()
}

enum class MachineLink { Checking, Online, Offline, Refused }

data class MachineTelemetry(
    val server: Server,
    val link: MachineLink,
    val health: Health? = null,
    val overview: Overview? = null,
    val agents: Agents? = null,
    val queue: List<Proposal> = emptyList(),
    val rttMs: Long? = null,
    val cpuHistory: List<Float> = emptyList(),
    val ramHistory: List<Float> = emptyList(),
)

data class SystemSummary(
    val online: Int,
    val total: Int,
    val working: Int,
    val blocked: Int,
    val waitingProposals: Int,
    val hotMachines: Int,
)

internal val MONITOR_STEPS_MS = longArrayOf(6_000, 20_000, 60_000)

/** Summarizes the current fleet state for the top System HUD card. */
fun summarizeFleet(machines: List<MachineTelemetry>): SystemSummary {
    var online = 0
    var working = 0
    var blocked = 0
    var waitingProposals = 0
    var hotMachines = 0
    for (m in machines) {
        if (m.link == MachineLink.Online) {
            online += 1
            val workspaces = m.agents?.workspaces.orEmpty()
            working += workspaces.count { it.status == "working" }
            blocked += workspaces.count { it.status == "blocked" }
            waitingProposals += m.overview?.waiting ?: m.queue.size
            val h = m.health
            if (h != null && isHot(h)) hotMachines += 1
        }
    }
    return SystemSummary(
        online = online,
        total = machines.size,
        working = working,
        blocked = blocked,
        waitingProposals = waitingProposals,
        hotMachines = hotMachines,
    )
}

internal fun isHot(health: Health): Boolean {
    val cpuLevel = level(health.cpu, health.warn.cpu)
    val ramLevel = level(health.memoryPercent, health.warn.memory)
    val diskLevel = level(health.diskPercent, health.warn.disk)
    return cpuLevel != Level.Ok || ramLevel != Level.Ok || diskLevel != Level.Ok
}

/**
 * Fetches health, agents, queue, and overview for one paired machine in parallel.
 * Partial support (e.g. an older OFA without `/api/health`) stays Online with null health.
 */
suspend fun pollMachine(server: Server, api: Api): MachineTelemetry = coroutineScope {
    val healthCall = async { runCatching { api.health() } }
    val agentsCall = async { runCatching { api.agents() } }
    val queueCall = async { runCatching { api.queue() } }
    val overviewCall = async { runCatching { api.overview() } }

    val healthRes = healthCall.await()
    val agentsRes = agentsCall.await()
    val queueRes = queueCall.await()
    val overviewRes = overviewCall.await()

    val results = listOf(healthRes, agentsRes, queueRes, overviewRes)
    results.forEach { res ->
        val err = res.exceptionOrNull()
        if (err is CancellationException) throw err
    }

    val refused = results.any { res ->
        val err = res.exceptionOrNull()
        err is ApiError && err.status == 401
    }
    if (refused) {
        return@coroutineScope MachineTelemetry(server = server, link = MachineLink.Refused)
    }

    // Core endpoints (agents/queue/overview) determine whether OFA answered; health may 404 on older OFA.
    val coreAnswered = agentsRes.isSuccess || queueRes.isSuccess || overviewRes.isSuccess ||
        (healthRes.isSuccess)
    if (!coreAnswered) {
        return@coroutineScope MachineTelemetry(server = server, link = MachineLink.Offline)
    }

    val health = healthRes.getOrNull()
    val agents = agentsRes.getOrNull()
    val queue = queueRes.getOrNull()
    val overview = overviewRes.getOrNull()
    val rtt = api.lastRttMs
    val cache = ApiPool.update(
        origin = server.origin,
        overview = overview,
        agents = agents,
        queue = queue,
        health = health,
        rttMs = rtt,
    )
    MachineTelemetry(
        server = server,
        link = MachineLink.Online,
        health = cache.health,
        overview = cache.overview,
        agents = cache.agents,
        queue = cache.queue,
        rttMs = cache.rttMs,
        cpuHistory = cache.cpuHistory.samples(),
        ramHistory = cache.ramHistory.samples(),
    )
}

/**
 * Prevents brief network hiccups from flapping an Online machine to Offline: a single transient
 * Offline poll keeps [prev] (`misses = 1`), and two consecutive misses mark it Offline while
 * preserving its last known telemetry/agents snapshot. Refusals (401) surface immediately.
 */
fun reconcileMachinePoll(
    prev: MachineTelemetry?,
    fresh: MachineTelemetry,
    consecutiveMisses: Int,
): Pair<MachineTelemetry, Int> = when (fresh.link) {
    MachineLink.Online, MachineLink.Refused -> fresh to 0
    MachineLink.Offline -> {
        val misses = consecutiveMisses + 1
        if (prev?.link == MachineLink.Online && misses < 2) {
            prev to misses
        } else {
            val carried = fresh.copy(
                health = prev?.health ?: fresh.health,
                overview = prev?.overview ?: fresh.overview,
                agents = prev?.agents ?: fresh.agents,
                queue = prev?.queue ?: fresh.queue,
                rttMs = prev?.rttMs ?: fresh.rttMs,
                cpuHistory = prev?.cpuHistory ?: fresh.cpuHistory,
                ramHistory = prev?.ramHistory ?: fresh.ramHistory,
            )
            carried to misses
        }
    }
    MachineLink.Checking -> fresh to consecutiveMisses
}
