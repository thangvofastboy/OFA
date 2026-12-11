package io.github.thangvofastboy.ofa.remote

/**
 * Process-wide pool of [Api] instances (sharing DNS pinning and HTTP keep-alive
 * across Hub, Monitor, Detail Sheet, and HomeScreen) plus a bounded in-memory
 * stale-while-revalidate telemetry cache so switching computers or tabs paints
 * immediately with zero waiting.
 */
object ApiPool {
    private const val MAX_APIS = 32
    private const val MAX_CACHE = 32

    private val lock = Any()
    private val apis = LinkedHashMap<Pairing, Api>(16, 0.75f, true)
    private val caches = LinkedHashMap<String, ServerCache>(16, 0.75f, true)

    data class ServerCache(
        val overview: Overview? = null,
        val agents: Agents? = null,
        val queue: List<Proposal> = emptyList(),
        val health: Health? = null,
        val processes: ProcessList? = null,
        val rttMs: Long? = null,
        val cpuHistory: MetricHistory = MetricHistory(),
        val ramHistory: MetricHistory = MetricHistory(),
    )

    fun get(server: Server): Api = synchronized(lock) {
        val key = server.key()
        apis[key]?.let { return it }
        if (apis.size >= MAX_APIS) {
            val eldest = apis.keys.firstOrNull()
            if (eldest != null) apis.remove(eldest)
        }
        return Api(server.origin, server.token).also { apis[key] = it }
    }

    fun cached(origin: String): ServerCache? = synchronized(lock) { caches[origin] }

    fun snapshotCaches(): Map<String, ServerCache> = synchronized(lock) { caches.toMap() }

    fun update(
        origin: String,
        overview: Overview? = null,
        agents: Agents? = null,
        queue: List<Proposal>? = null,
        health: Health? = null,
        processes: ProcessList? = null,
        rttMs: Long? = null,
    ): ServerCache = synchronized(lock) {
        val current = caches[origin] ?: run {
            if (caches.size >= MAX_CACHE) {
                val eldest = caches.keys.firstOrNull()
                if (eldest != null) caches.remove(eldest)
            }
            ServerCache()
        }
        if (health != null) {
            health.cpu?.let { current.cpuHistory.add(it.toFloat()) }
            health.memoryPercent?.let { current.ramHistory.add(it.toFloat()) }
        }
        val next = current.copy(
            overview = overview ?: current.overview,
            agents = agents ?: current.agents,
            queue = queue ?: current.queue,
            health = health ?: current.health,
            processes = processes ?: current.processes,
            rttMs = rttMs ?: current.rttMs,
        )
        caches[origin] = next
        next
    }

    fun forget(origin: String) {
        synchronized(lock) {
            apis.keys.removeAll { it.first == origin }
            caches.remove(origin)
        }
    }

    fun clear() {
        synchronized(lock) {
            apis.clear()
            caches.clear()
        }
    }
}
