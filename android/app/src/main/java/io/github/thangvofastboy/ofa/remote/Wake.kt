package io.github.thangvofastboy.ofa.remote

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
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
    /** It answered, even with a refusal or "no such route"; `wake` is what it gave, if anything. */
    class Up(val wake: Wake?) : Reach

    /** Silence: it could not be reached. */
    data object Down : Reach
}

/** Runs `fetch`, which asks the computer for its wake details: only silence is [Reach.Down]. */
internal suspend fun reach(fetch: suspend () -> Wake?): Reach = try {
    Reach.Up(fetch())
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (_: ApiError) {
    Reach.Up(null)
} catch (_: Exception) {
    Reach.Down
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
