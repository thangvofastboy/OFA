package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetAddress

class RemoteTest {
    @Test
    fun readsTypedAddressesAndThePairingQr() {
        assertEquals(Endpoint("http://100.101.102.103:7878", "100.101.102.103", null), parseTarget("100.101.102.103"))
        assertEquals(Endpoint("http://mac.tail1.ts.net:9000", "mac.tail1.ts.net", null), parseTarget(" mac.tail1.ts.net:9000 "))
        assertEquals("123456", parseTarget("http://100.64.0.1:7878/#code=123456")?.code)
        assertEquals("http://[fd7a:115c:a1e0::1]:7878", parseTarget("http://[fd7a:115c:a1e0::1]:7878")?.origin)
        assertNull(parseTarget("http://100.64.0.1:7878/#code=12ab56")?.code)
        assertNull(parseTarget("https://100.64.0.1"))
        assertNull(parseTarget(""))
    }

    @Test
    fun permitsOnlyTheRangesOfaBinds() {
        val ok = listOf("127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.5", "169.254.1.1", "100.64.0.1", "100.127.255.255", "::1", "fd7a:115c:a1e0::1", "fe80::1")
        val no = listOf("8.8.8.8", "100.63.255.255", "100.128.0.1", "172.32.0.1", "2001:4860::1", "0.0.0.0")
        ok.forEach { assertTrue(it, permitted(InetAddress.getByName(it))) }
        no.forEach { assertFalse(it, permitted(InetAddress.getByName(it))) }
        assertTrue(tailnet(InetAddress.getByName("fd7a:115c:a1e0::1")))
        assertFalse(tailnet(InetAddress.getByName("192.168.1.5")))
    }

    @Test
    fun readsTheServersAnsi() {
        val palette = List(16) { 0xff000000.toInt() or it }
        val ansi = "\u001b[?25l\u001b[1;1H\u001b[0;1;31mok\u001b[0m\u001b[K" +
            "\u001b[2;1H\u001b[0;38;2;1;2;3;48;5;232mx\u001b[0m\u001b[K\u001b[2;5H\u001b[?25h"
        val grid = parseAnsi(ansi, 2, palette)
        assertEquals(listOf(Run("ok", Style(fg = palette[1], bold = true))), grid.rows[0])
        assertEquals(Run("x", Style(fg = 0xff010203.toInt(), bg = 0xff080808.toInt())), grid.rows[1][0])
        assertEquals(1 to 4, grid.cursor)
        // A truncated escape ends the screen rather than leaking into text.
        assertEquals(emptyList<Run>(), parseAnsi("\u001b[1;1H\u001b[0;3", 1, palette).rows[0])
    }

    @Test
    fun typesVietnameseAsNfcWithinTheServersLimit() {
        // e, circumflex, acute: a Telex keyboard's "ees" spelled out, which NFC makes "ế".
        assertEquals(listOf(Input.Text("Viết"), Input.Key("enter")), typing("Vie\u0302\u0301t", enter = true))
        // e, circumflex, dot below: "Việt".
        assertEquals(listOf(Input.Text("Việt")), typing("Vie\u0302\u0323t", enter = false))
        assertEquals(listOf(Input.Text("a"), Input.Key("enter"), Input.Text("b")), typing("a\r\nb", enter = false))
        val long = typing("ế".repeat(300), enter = false)
        assertEquals(listOf(256, 44), long.map { (it as Input.Text).text.codePointCount(0, it.text.length) })
    }

    @Test
    fun aTabReachesThePaneAsItsOwnKey() {
        assertEquals(
            listOf(Input.Text("a"), Input.Key("tab"), Input.Text("b"), Input.Key("enter")),
            typing("a\tb", enter = true),
        )
        assertEquals(listOf(Input.Key("tab"), Input.Text("x")), typing("\tx", enter = false))
    }

    @Test
    fun aClippedNameNeverEndsInsideAnEmoji() {
        val name = "a".repeat(39) + "\uD83D\uDE00"
        assertEquals("a".repeat(39), name.clip(40))
        assertEquals("short", "short".clip(40))
        assertEquals(name, name.clip(41))
    }
}
