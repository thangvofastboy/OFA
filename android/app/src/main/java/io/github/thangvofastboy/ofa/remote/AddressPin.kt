package io.github.thangvofastboy.ofa.remote

import java.net.InetAddress

/**
 * The addresses `host`'s lookup passed [permitted], reused for `ttlNs` and stepped past one that
 * stops answering. The lookup runs outside the state lock: a slow or hanging one never holds up a
 * call that can use the cached address, nor [unreachable]. One lookup runs at a time; calls that
 * find no usable address wait for it and then use what it found.
 */
internal class AddressPin(
    private val host: String,
    private val ttlNs: Long,
    private val lookup: (proxied: Boolean) -> List<InetAddress>,
) {
    /**
     * The addresses a lookup passed, until when, whether through the app's Tailscale node and
     * which run of it, and the one in use.
     */
    private class Checked(val addresses: List<InetAddress>, val until: Long, val proxied: Boolean, val node: Long) {
        var next = 0

        fun usable(now: Long, proxied: Boolean, node: Long) = now < until && this.proxied == proxied && this.node == node
    }

    // Guarded by `this`; `version` moves on every change to `checked`.
    private var checked: Checked? = null
    private var version = 0L

    private val lookingUp = Any()

    /**
     * The address to connect to; throws [NotPermitted] when any address the name resolves to is not
     * permitted. `node` names the run of the app's Tailscale node, so a new run (another account,
     * a relogin) never reuses an address the last one gave.
     */
    fun check(proxied: Boolean, node: Long, now: Long = System.nanoTime()): InetAddress {
        cached(proxied, node, now)?.let { return it }
        synchronized(lookingUp) {
            val seen = synchronized(this) {
                checked?.let { if (it.usable(now, proxied, node)) return it.addresses[it.next] }
                version
            }
            val addresses = lookup(proxied)
            if (addresses.isEmpty() || !addresses.all(::permitted)) throw NotPermitted(host)
            synchronized(this) {
                // Calls stepped past addresses while the lookup was out, maybe all of them: an
                // answer from before that is not kept, and the next call looks up again.
                if (version != seen) return addresses.first()
                checked = Checked(addresses, now + ttlNs, proxied, node)
                version++
                return addresses.first()
            }
        }
    }

    @Synchronized
    private fun cached(proxied: Boolean, node: Long, now: Long): InetAddress? =
        checked?.takeIf { it.usable(now, proxied, node) }?.let { it.addresses[it.next] }

    /**
     * The address in use did not answer: the next one the lookup passed is
     * tried, and past the last the name is looked up again, so a computer
     * that moved to a new address is found without waiting out the cache.
     * Only a failure on the address in use moves on: calls that failed on it
     * together move one step, not one each, so no address is skipped.
     */
    @Synchronized
    fun unreachable(failed: InetAddress) {
        val current = checked ?: return
        if (current.addresses[current.next] != failed) return
        if (current.next + 1 < current.addresses.size) current.next++ else checked = null
        version++
    }
}
