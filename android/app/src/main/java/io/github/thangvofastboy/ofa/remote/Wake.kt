package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress

/** The UDP port Wake-on-LAN packets go to. */
internal const val WAKE_PORT = 9

/** Six 0xFF bytes, then the card's address sixteen times. */
internal const val MAGIC_SIZE = 102

/** How long a woken computer is waited for, and how often it is asked. */
internal const val WAKE_WAIT_MS = 60_000L
internal const val WAKE_STEP_MS = 3_000L

/**
 * What wakes a computer: its network card's hardware address and its network's broadcast address,
 * as the computer gave them when pairing. A packet reaches it only across its own LAN.
 */
data class Wake(val mac: String, val broadcast: String)

/** A [Wake] that passed [target]'s checks, ready to send. */
class WakeTarget(val mac: ByteArray, val broadcast: InetAddress)

/**
 * Six hex pairs separated by `:` or `-`; null for anything else, for the all-zero placeholder, and
 * for a group address (low bit of the first byte), which no card has.
 */
fun parseMac(text: String): ByteArray? {
    val parts = text.trim().split(':', '-')
    if (parts.size != 6) return null
    val bytes = ByteArray(6)
    for ((index, part) in parts.withIndex()) {
        if (part.length != 2 || !part.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) return null
        bytes[index] = part.toInt(16).toByte()
    }
    if (bytes.all { it.toInt() == 0 } || bytes[0].toInt() and 1 == 1) return null
    return bytes
}

/** The 102-byte magic packet for the card `mac`. */
fun magicPacket(mac: ByteArray): ByteArray {
    require(mac.size == 6) { "a hardware address is six bytes" }
    val packet = ByteArray(MAGIC_SIZE) { 0xFF.toByte() }
    for (copy in 1..16) mac.copyInto(packet, copy * 6)
    return packet
}

/**
 * A broadcast address given as four decimal numbers, never a name, so nothing is looked up. Only a
 * private IPv4 network counts: a stored address that points anywhere else is not sent to.
 */
internal fun parseBroadcast(text: String): InetAddress? {
    val parts = text.trim().split('.')
    if (parts.size != 4) return null
    val bytes = ByteArray(4)
    for ((index, part) in parts.withIndex()) {
        if (part.isEmpty() || part.length > 3 || !part.all { it in '0'..'9' }) return null
        val value = part.toInt()
        if (value > 255) return null
        bytes[index] = value.toByte()
    }
    val first = bytes[0].toInt() and 0xff
    val second = bytes[1].toInt() and 0xff
    val private = first == 10 || (first == 172 && second in 16..31) || (first == 192 && second == 168)
    return if (private) InetAddress.getByAddress(bytes) else null
}

/** The packet's destination, or null when the stored details do not pass the checks above. */
fun Wake.target(): WakeTarget? {
    val card = parseMac(mac) ?: return null
    val address = parseBroadcast(broadcast) ?: return null
    return WakeTarget(card, address)
}

internal fun JSONObject.toWake(): Wake? {
    val wake = Wake(text("mac") ?: return null, text("broadcast") ?: return null)
    return wake.takeIf { it.target() != null }
}

internal fun Wake.toJson(): JSONObject = JSONObject().put("mac", mac).put("broadcast", broadcast)

/**
 * Whether `server` gets a wake button: it has valid details, and is not reached over Tailscale,
 * which a broadcast on the phone's own network does not cross.
 */
fun canWake(server: Server): Boolean {
    val host = parseTarget(server.origin)?.host ?: return false
    return server.wake?.target() != null && !onTailnet(host)
}

/**
 * Sends the magic packet to the network's broadcast address and to the limited broadcast. It fails
 * only when both sends do: one reaching the network is enough.
 */
suspend fun sendMagic(target: WakeTarget) = withContext(Dispatchers.IO) {
    val packet = magicPacket(target.mac)
    DatagramSocket().use { socket ->
        socket.broadcast = true
        sendToAny(listOf(target.broadcast, InetAddress.getByAddress(byteArrayOf(-1, -1, -1, -1)))) {
            socket.send(DatagramPacket(packet, packet.size, it, WAKE_PORT))
        }
    }
}

/** Runs `send` for every address; throws the last failure only when none succeeded. */
internal fun <T> sendToAny(addresses: List<T>, send: (T) -> Unit) {
    var failure: IOException? = null
    var sent = false
    for (address in addresses) {
        try {
            send(address)
            sent = true
        } catch (error: IOException) {
            failure = error
        }
    }
    if (!sent) throw failure ?: IOException("no address to send to")
}

/** What asking a computer whether it is there came to. */
internal sealed interface Reach {
    /** It answered, even with "no such route"; `wake` is what it gave, if anything. */
    class Up(val wake: Wake?) : Reach

    /**
     * It answered 401: it is on, but this pairing is gone. Every further ask is a strike toward the
     * lockout that refuses this phone, and every phone on its network, so it is not asked again.
     */
    data object Refused : Reach

    /** This phone could not use its saved token, so nothing was asked: neither up nor down. */
    data object Unasked : Reach

    /** Silence: it could not be reached. */
    data object Down : Reach
}

/** The computer answered, a refusal included. */
internal val Reach.answered: Boolean get() = this is Reach.Up || this is Reach.Refused

/** Asking this pairing again cannot change the answer, and a refusal would only add to the lockout. */
internal val Reach.final: Boolean get() = this is Reach.Refused || this is Reach.Unasked

/**
 * Runs `fetch`, which asks the computer for its wake details: only silence is [Reach.Down]. The
 * phone's own refusals of a lost or unreadable token never reached the computer, so they are
 * [Reach.Unasked], not an answer.
 */
internal suspend fun reach(fetch: suspend () -> Wake?): Reach = try {
    Reach.Up(fetch())
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (error: ApiError) {
    when {
        error.code == TOKEN_LOST || error.code == VAULT_UNAVAILABLE -> Reach.Unasked
        error.status == 401 -> Reach.Refused
        else -> Reach.Up(null)
    }
} catch (_: Exception) {
    Reach.Down
}

/** How long the computers list waits before asking a silent computer again: longer each time it stays silent. */
internal val REACH_STEPS_MS = longArrayOf(5_000, 30_000, 60_000)

/**
 * What the computers list knows of each pairing, and whom it asks next. Only a silent computer is
 * asked again, sooner while it has just gone quiet and less often the longer it stays so: one that
 * answered stays known until [restart], and a [final] answer is never asked again, as a refusal
 * adds to the computer's lockout. A new token is a new pairing, so it is asked. One loop owns it.
 *
 * `refused` holds the refusals by [RefusalKey], never a raw token. It outlives this poll, so a
 * pairing refused on one visit to the screen is not asked on the next: by default it is the one
 * set of the whole process, and [seed] adds those the fleet snapshot saved, which a cold start keeps.
 */
internal class ReachPoll(private val refused: MutableSet<RefusalKey> = REFUSED) {
    private val last = HashMap<Pairing, Reach>()
    private val silent = Backoff<Pairing>(REACH_STEPS_MS)

    fun seed(keys: Collection<RefusalKey>) {
        refused += keys
    }

    /** On return to the screen, or when the user acts: every pairing not [final] is asked once more. */
    fun restart() {
        last.values.removeAll { !it.final }
        silent.reset()
    }

    private fun due(server: Server, now: Long): Boolean = when (last[server.key()]) {
        null -> true
        Reach.Down -> silent.due(server.key(), now)
        else -> false
    }

    /** Asks every due server at once; gives each server's latest answer by origin. */
    suspend fun round(servers: List<Server>, now: Long, ask: suspend (Server) -> Reach): Map<String, Reach> {
        servers.filter { it.key() !in last && it.refusalKey() in refused }.forEach { last[it.key()] = Reach.Refused }
        val asked = coroutineScope {
            servers.filter { due(it, now) }.map { server -> async { server to ask(server) } }.awaitAll()
        }
        for ((server, answer) in asked) {
            if (answer == Reach.Down) silent.record(server.key(), now, quiet = last[server.key()] == Reach.Down)
            last[server.key()] = answer
            if (answer == Reach.Refused) refused += server.refusalKey()
        }
        return servers.mapNotNull { server -> last[server.key()]?.let { server.origin to it } }.toMap()
    }

    /** How long until a silent server among `servers` is due, or null when none is silent. */
    fun nextIn(servers: List<Server>, now: Long): Long? =
        silent.nextIn(servers.filter { last[it.key()] == Reach.Down }.map { it.key() }, now)

    companion object {
        /** Refusals the computers list has seen in this process. */
        private val REFUSED: MutableSet<RefusalKey> = java.util.Collections.synchronizedSet(HashSet())

        /** The user asked for `key` to be tried again (All agents' Retry): the next visit asks it. */
        fun forget(key: RefusalKey) {
            REFUSED -= key
        }
    }
}

/**
 * Asks `up` every [step] ms until it says yes or [within] ms pass; true when it did. The whole wait
 * is cut at [within], so a probe still running then is cancelled rather than finishing late.
 * `pause` and `clock` are injected so a test needs no real minute.
 */
internal suspend fun waitUntilUp(
    up: suspend () -> Boolean,
    within: Long = WAKE_WAIT_MS,
    step: Long = WAKE_STEP_MS,
    clock: () -> Long = System::nanoTime.let { nano -> { nano() / 1_000_000 } },
    pause: suspend (Long) -> Unit = { delay(it) },
): Boolean = withTimeoutOrNull(within) {
    val start = clock()
    var found = up()
    while (!found && clock() - start + step <= within) {
        pause(step)
        found = up()
    }
    found
} ?: false

/** The computer's wake details from `GET /api/wake-info`; null when it has none. */
internal suspend fun Api.wakeDetails(): Wake? = wakeInfo().optJSONObject("wake")?.toWake()
