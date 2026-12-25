package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class TerminalTabDevicesTest {
    // "zeta" is listed first but sorts after "alpha" by id and by workspace label.
    private fun order(focusedHost: String, favorites: Set<String> = emptySet()): List<TerminalTabEntry> {
        fun workspace(id: String, label: String, host: String) =
            Workspace(id, label, "main", "idle", focused = host == focusedHost, hostId = host)
        fun tab(workspaceId: String, number: Int, label: String, host: String) =
            Tab(label, workspaceId, number, label, "idle", focused = host == focusedHost && number == 1, hostId = host)
        return buildTerminalTabEntries(
            listOf(
                tab("w_a", 1, "A1", "alpha"),
                tab("w_y", 1, "Y1", "zeta"),
                tab("w_z", 2, "Z2", "zeta"),
                tab("w_z", 1, "Z1", "zeta"),
                tab("w_b", 1, "B1", "alpha"),
            ),
            emptyList(),
            listOf(
                workspace("w_z", "Zulu", "zeta"),
                workspace("w_a", "Alpha", "alpha"),
                workspace("w_y", "Yankee", "zeta"),
                workspace("w_b", "Beta", "alpha"),
            ),
            favorites,
        )
    }

    private fun titles(entries: List<TerminalTabEntry>) = entries.map { it.primaryTitle }

    @Test
    fun deviceBlocksFollowTheComputersOrderThenWorkspaceThenNumber() {
        assertEquals(listOf("Y1", "Z1", "Z2", "A1", "B1"), titles(order("zeta")))
    }

    @Test
    fun focusOnTheOtherDeviceDoesNotReorder() {
        assertEquals(titles(order("zeta")), titles(order("alpha")))
    }

    @Test
    fun favouritesStayOnTopOfEveryDeviceBlock() {
        assertEquals(listOf("A1", "Y1", "Z1", "Z2", "B1"), titles(order("zeta", setOf("tab:alpha:A1"))))
    }

    private fun entries(vararg hosts: String, favorites: Set<String> = emptySet(), blocked: Set<String> = emptySet()) =
        buildTerminalTabEntries(
            hosts.flatMapIndexed { index, host ->
                (1..2).map { number ->
                    val id = "$host$number"
                    Tab(id, "w$index", number, id, if (id in blocked) "blocked" else "idle", focused = false, hostId = host)
                }
            },
            emptyList(),
            hosts.mapIndexed { index, host -> Workspace("w$index", host, "main", "idle", focused = false, hostId = host) },
            favorites,
        )

    @Test
    fun aHostKeepsItsColourWhenAnotherGainsOrLosesItsFirstTab() {
        // "Aa" and "BB" share a hash, so "BB" moves if it is coloured without "Aa".
        val listed = listOf("Aa", "BB", "local")
        val without = deviceStripes(listed, entries("BB", "local"))
        val with = deviceStripes(listed, entries("Aa", "BB", "local"))
        assertEquals(with["BB"], without["BB"])
        assertEquals(with["local"], without["local"])
    }

    @Test
    fun hostsTheComputerDidNotListStillGetAColour() {
        assertEquals(2, deviceStripes(emptyList(), entries("local", "ssh:box")).values.distinct().size)
        assertEquals(emptyMap<String?, FeatureHue>(), deviceStripes(listOf("local", "ssh:box"), entries("local")))
    }

    @Test
    fun hostsWhoseHashesCollideGetDifferentColours() {
        assertEquals("Aa".hashCode(), "BB".hashCode())
        val hues = deviceHues(listOf("Aa", "BB"))
        assertNotEquals(hues["Aa"], hues["BB"])
    }

    @Test
    fun coloursAreDistinctUntilThePaletteRunsOut() {
        val hosts = (1..DEVICE_HUES.size).map { "host-$it" }
        assertEquals(DEVICE_HUES.size, deviceHues(hosts).values.distinct().size)
    }

    @Test
    fun eachDeviceBlockGetsOneHeaderStartingUnderTheFavourites() {
        val list = entries("local", "box", favorites = setOf("tab:local:local1"))
        val headers = rowHeaders(list, multiDevice = true, multiWorkspace = true)

        assertEquals(listOf("local1", "local2", "box1", "box2"), titles(list))
        assertEquals(listOf(true, false, false, false), headers.map { it.favorites })
        assertEquals(listOf(false, true, true, false), headers.map { it.device })
        assertEquals(listOf(false, true, true, false), headers.map { it.workspace })
    }

    @Test
    fun oneDeviceAndOneWorkspaceHaveNoHeaders() {
        val headers = rowHeaders(entries("local"), multiDevice = false, multiWorkspace = false)
        assertEquals(List(2) { RowHeaders(favorites = false, device = false, workspace = false) }, headers)
    }

    @Test
    fun theSmartFilterKeepsDeviceBlocksContiguous() {
        val all = entries("local", "box", blocked = setOf("local1", "box1", "box2"))
        val smart = filterTerminalTabEntries(all, smartOnly = true, seenDone = emptySet())

        assertEquals(listOf("local1", "box1", "box2"), titles(smart))
        val headers = rowHeaders(smart, multiDevice = true, multiWorkspace = true)
        assertEquals(listOf(true, true, false), headers.map { it.device })
    }
}
