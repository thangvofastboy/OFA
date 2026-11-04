package io.github.thangvofastboy.ofa.remote

import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.URI

/** What the user typed or scanned: OFA's origin, and the pairing code when a QR carried one. */
data class Endpoint(val origin: String, val host: String, val code: String?)

private const val DEFAULT_PORT = 7878

/**
 * Reads `100.x.y.z`, `host:port`, `http://host:port`, or the pairing QR's
 * `http://host:port/#code=123456`. Only plain HTTP: OFA serves no TLS.
 */
fun parseTarget(input: String): Endpoint? {
    val text = input.trim()
    if (text.isEmpty()) return null
    val uri = runCatching { URI(if ("://" in text) text else "http://$text") }.getOrNull() ?: return null
    if (uri.scheme?.lowercase() != "http") return null
    val host = uri.host?.removePrefix("[")?.removeSuffix("]")?.takeIf { it.isNotEmpty() } ?: return null
    val port = if (uri.port == -1) DEFAULT_PORT else uri.port
    val code = uri.rawFragment
        ?.split('&')
        ?.firstNotNullOfOrNull { it.removePrefix("code=").takeIf { value -> value != it } }
        ?.takeIf { it.length == 6 && it.all(Char::isDigit) }
    val shown = if (':' in host) "[$host]" else host
    return Endpoint("http://$shown:$port", host, code)
}

/**
 * The addresses OFA itself may bind, mirrored from `remote::config::permitted`:
 * this device, a private network, link local, or Tailscale (100.64/10, and
 * fd7a:115c:a1e0::/48 inside fc00::/7). Anything else would send the device
 * token in plain text across the Internet.
 */
fun permitted(ip: InetAddress): Boolean {
    val b = ip.address.map { it.toInt() and 0xff }
    return when (ip) {
        is Inet4Address -> ip.isLoopbackAddress ||
            b[0] == 10 ||
            (b[0] == 172 && b[1] in 16..31) ||
            (b[0] == 192 && b[1] == 168) ||
            (b[0] == 169 && b[1] == 254) ||
            (b[0] == 100 && b[1] in 64..127)
        is Inet6Address -> ip.isLoopbackAddress ||
            (b[0] and 0xfe) == 0xfc ||
            (b[0] == 0xfe && (b[1] and 0xc0) == 0x80)
        else -> false
    }
}

/** Whether `ip` is in Tailscale's ranges, where WireGuard encrypts the plain HTTP. */
fun tailnet(ip: InetAddress): Boolean {
    val b = ip.address.map { it.toInt() and 0xff }
    return when (ip) {
        is Inet4Address -> b[0] == 100 && b[1] in 64..127
        is Inet6Address -> b[0] == 0xfd && b[1] == 0x7a && b[2] == 0x11 && b[3] == 0x5c && b[4] == 0xa1 && b[5] == 0xe0
        else -> false
    }
}
