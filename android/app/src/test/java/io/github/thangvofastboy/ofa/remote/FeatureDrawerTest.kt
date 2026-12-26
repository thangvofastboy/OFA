package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FeatureDrawerTest {
    private val everything = DrawerAvailability(shown = AppFeature.entries.toSet(), profiles = true, chatBubble = true, devices = true, hub = true)
    private val nothing = DrawerAvailability(shown = emptySet(), profiles = false, chatBubble = false, devices = false, hub = false)

    private fun List<DrawerGroup>.entries() = flatMap { it.entries }

    @Test
    fun withEverythingOfferedEveryEntryShowsOnce() {
        val shown = drawerGroups(everything).entries()
        assertEquals(DrawerEntry.entries.toSet(), shown.toSet())
        assertEquals(shown.size, shown.toSet().size)
    }

    @Test
    fun groupsKeepTheirOrder() {
        val kinds = drawerGroups(everything).map { it.kind }
        assertEquals(DrawerGroupKind.entries.filter { it in kinds }, kinds)
    }

    @Test
    fun runningAgentsStayReachable() {
        assertTrue(DrawerEntry.Workspaces in drawerGroups(nothing).entries())
    }

    @Test
    fun hiddenFeaturesAndMissingOnesAreLeftOut() {
        val shown = drawerGroups(nothing).entries()
        listOf(
            DrawerEntry.Browser, DrawerEntry.Changes, DrawerEntry.Cleanup, DrawerEntry.PcControl,
            DrawerEntry.Reports, DrawerEntry.DevTools, DrawerEntry.Profiles, DrawerEntry.ChatBubble, DrawerEntry.Devices,
            DrawerEntry.Tasks, DrawerEntry.FleetAgents, DrawerEntry.Studio, DrawerEntry.Computers,
        ).forEach { assertFalse("$it shown", it in shown) }
    }

    @Test
    fun anEmptyGroupIsDropped() {
        val groups = drawerGroups(nothing)
        assertFalse(groups.any { it.kind == DrawerGroupKind.Claude })
        assertFalse(groups.any { it.kind == DrawerGroupKind.DevLoop })
        assertTrue(groups.all { it.entries.isNotEmpty() })
    }

    @Test
    fun oneFeatureShownBringsBackOnlyItsEntry() {
        val shown = drawerGroups(nothing.copy(shown = setOf(AppFeature.Cleanup))).entries()
        assertTrue(DrawerEntry.Cleanup in shown)
        assertFalse(DrawerEntry.Browser in shown)
    }

    @Test
    fun everyEntryBelongsToExactlyOneGroup() {
        val all = DrawerGroupKind.entries.flatMap { it.entries }
        assertEquals(DrawerEntry.entries.toSet(), all.toSet())
        assertEquals(all.size, all.toSet().size)
    }

    @Test
    fun titlesAndEntriesEachFitTheirOwnSetOfDistinctTints() {
        // Keys stand in for the label names; distinctness is what each set buys.
        listOf(DrawerTitleLabels, DrawerEntryLabels).forEach { labels ->
            val keys = labels.map { "label_$it" }
            assertEquals(keys.size, keys.toSet().size)
            assertTrue(keys.size <= IconTint.SLOTS)
            assertEquals(keys.size, IconTint.distinct(keys).values.toSet().size)
        }
    }

    @Test
    fun noGroupSharesAnIconWithItsEntries() {
        DrawerGroupKind.entries.forEach { kind -> assertFalse(kind.name, kind.entries.any { it.icon == kind.icon }) }
    }

    @Test
    fun eachPluginHasItsOwnGroupLeadingToItsCommands() {
        val groups = drawerGroups(nothing)
        listOf(
            DrawerGroupKind.ClaudeProfile to "profile",
            DrawerGroupKind.ClaudeMods to "mods",
            DrawerGroupKind.ClaudeTutien to "tutien",
        ).forEach { (kind, plugin) ->
            assertEquals(listOf(plugin), groups.single { it.kind == kind }.entries.map { it.commands })
        }
        // Their titles are in the set whose tints stay distinct, which their entries wear.
        val titles = DrawerTitleLabels.map { "label_$it" }
        val tints = IconTint.distinct(titles)
        val plugins = listOf(DrawerGroupKind.ClaudeProfile, DrawerGroupKind.ClaudeMods, DrawerGroupKind.ClaudeTutien)
        assertEquals(3, plugins.map { tints.getValue("label_${it.title}") }.toSet().size)
        assertEquals(titles.size, tints.values.toSet().size)
        assertTrue(plugins.flatMap { it.entries }.none { it.label in DrawerEntryLabels })
        // Not inside the Claude group, which keeps the profiles card alone.
        assertTrue(DrawerGroupKind.Claude.entries.all { it.commands == null })
    }
}
