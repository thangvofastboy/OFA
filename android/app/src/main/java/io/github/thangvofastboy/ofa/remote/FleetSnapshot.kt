package io.github.thangvofastboy.ofa.remote

/**
 * What the watcher saves for the widget and for its own next start: per computer only its
 * origin, alias and counts, plus the refused pairings as origin and token hash. Never a token,
 * an agent's name or text, nor `nextAt` (monotonic, meaningless after a reboot).
 */
data class FleetSnapshot(
    val computers: List<ComputerSnapshot> = emptyList(),
    val refused: List<RefusalKey> = emptyList(),
    /** Wall-clock milliseconds; null only for the empty snapshot. */
    val savedAt: Long? = null,
)

/** `at` is the wall-clock time of the last good poll, null when there has been none. */
data class ComputerSnapshot(
    val origin: String,
    val alias: String?,
    val working: Int,
    val blocked: Int,
    val done: Int,
    val queue: Int,
    val at: Long?,
)

/** SharedPreferences file and key the watcher saves the encoded snapshot under; the widget reads it. */
internal const val FLEET_PREFS = "fleet"
internal const val FLEET_KEY = "snapshot"

internal const val MAX_SNAPSHOT_COMPUTERS = 32
private const val MAX_LINE = 480

// Each line fits MAX_LINE, and there are at most a header, a saved line and the two lists.
internal const val MAX_SNAPSHOT_CHARS = (MAX_SNAPSHOT_COMPUTERS + MAX_REFUSED + 2) * (MAX_LINE + 1)

private const val HEADER = "ofa-fleet 1"
private const val SAVED = "saved"
private const val COMPUTER = "computer"
private const val REFUSED = "refused"
private val SHA256_HEX = Regex("[0-9a-f]{64}")

/**
 * The fleet as saved at wall-clock `wall`. A computer not yet polled well since the watcher started
 * keeps its entry from `previous`, the last saved snapshot, so a restart does not wipe the widget's
 * counts and their age before the first good poll.
 */
fun Fleet.snapshot(wall: Long, previous: FleetSnapshot = FleetSnapshot()): FleetSnapshot {
    val before = previous.computers.associateBy { it.origin }
    return FleetSnapshot(
        computers = servers.map { state ->
            val kept = before[state.server.origin]
            if (state.at == null && kept != null) return@map kept.copy(alias = state.server.alias)
            // To the minute: a quiet fleet then writes at most once a minute, not every poll.
            val agents = state.agents?.agents.orEmpty()
            ComputerSnapshot(
                origin = state.server.origin,
                alias = state.server.alias,
                working = agents.count { it.status == "working" },
                blocked = agents.count { it.status == "blocked" },
                done = agents.count { it.status == "done" },
                queue = state.queue.size,
                at = state.at?.let { it - it % 60_000 },
            )
        },
        refused = refused,
        savedAt = wall,
    )
}

fun encodeFleet(fleet: Fleet, wall: Long): String = fleet.snapshot(wall).encode()

/** Lines too long to keep (an unusually long origin) are left out, which bounds the whole text. */
fun FleetSnapshot.encode(): String {
    val lines = computers.map { c ->
        listOf(COMPUTER, c.origin.escaped(), c.alias.orEmpty().escaped(), "${c.working}", "${c.blocked}", "${c.done}", "${c.queue}", c.at?.toString() ?: "-")
            .joinToString("\t")
    }.filter { it.length <= MAX_LINE }.take(MAX_SNAPSHOT_COMPUTERS) +
        refused.filter { SHA256_HEX.matches(it.hash) }.map { "$REFUSED\t${it.origin.escaped()}\t${it.hash}" }.filter { it.length <= MAX_LINE }.takeLast(MAX_REFUSED)
    return (listOf(HEADER, "$SAVED\t${savedAt ?: 0}") + lines).joinToString("\n")
}

/** The snapshot `text` holds; anything missing, corrupt, oversized or from another version gives the empty one. */
fun decodeFleet(text: String?): FleetSnapshot {
    if (text == null || text.length > MAX_SNAPSHOT_CHARS) return FleetSnapshot()
    return try {
        parse(text.split('\n'))
    } catch (_: IllegalArgumentException) {
        FleetSnapshot()
    }
}

private fun parse(lines: List<String>): FleetSnapshot {
    require(lines.size >= 2 && lines[0] == HEADER)
    val saved = lines[1].split('\t')
    require(saved.size == 2 && saved[0] == SAVED)
    val computers = mutableListOf<ComputerSnapshot>()
    val refused = mutableListOf<RefusalKey>()
    for (line in lines.drop(2)) {
        val f = line.split('\t')
        when (f[0]) {
            COMPUTER -> {
                require(f.size == 8)
                computers += ComputerSnapshot(
                    origin = f[1].unescaped().also { require(it.isNotEmpty()) },
                    alias = f[2].unescaped().ifEmpty { null },
                    working = f[3].count(),
                    blocked = f[4].count(),
                    done = f[5].count(),
                    queue = f[6].count(),
                    at = if (f[7] == "-") null else f[7].time(),
                )
            }
            REFUSED -> {
                require(f.size == 3 && SHA256_HEX.matches(f[2]))
                refused += RefusalKey(f[1].unescaped().also { require(it.isNotEmpty()) }, f[2])
            }
            else -> throw IllegalArgumentException("unknown line")
        }
    }
    require(computers.size <= MAX_SNAPSHOT_COMPUTERS && refused.size <= MAX_REFUSED)
    return FleetSnapshot(computers, refused, saved[1].time())
}

private fun String.count(): Int = toIntOrNull()?.takeIf { it >= 0 } ?: throw IllegalArgumentException("count")

private fun String.time(): Long = toLongOrNull()?.takeIf { it >= 0 } ?: throw IllegalArgumentException("time")

/**
 * The watcher's start after a restart: only the refused pairings come back, so a token the
 * computer refused is not tried again. The first [next] with the Store fills in the computers,
 * which drops any removed since.
 */
fun FleetSnapshot.restore(): Fleet = Fleet(refused = refused.takeLast(MAX_REFUSED))

/** Equal apart from when it was saved: a save only for a new time would be a wasted write. */
fun FleetSnapshot.sameContent(other: FleetSnapshot): Boolean = copy(savedAt = null) == other.copy(savedAt = null)

// Fields are tab-separated and records newline-separated, so those and the escape itself are encoded.
private fun String.escaped(): String = buildString {
    for (c in this@escaped) when (c) {
        '%' -> append("%25")
        '\t' -> append("%09")
        '\n' -> append("%0A")
        '\r' -> append("%0D")
        else -> append(c)
    }
}

private fun String.unescaped(): String = buildString {
    var i = 0
    val text = this@unescaped
    while (i < text.length) {
        val c = text[i]
        if (c != '%') {
            append(c)
            i++
            continue
        }
        append(
            when (text.substring(i + 1, (i + 3).coerceAtMost(text.length))) {
                "25" -> '%'
                "09" -> '\t'
                "0A" -> '\n'
                "0D" -> '\r'
                else -> throw IllegalArgumentException("escape")
            },
        )
        i += 3
    }
}
