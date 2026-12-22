package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CleanupAiPickTest {

    private fun line(id: Long, group: String, kind: String, phone: Boolean, ticked: Boolean) = CleanupLine(
        id = id,
        group = group,
        kind = kind,
        name = "item-$id",
        size = CleanupSize(1024L * id, true),
        ticked = ticked,
        phone = phone,
    )

    @Test
    fun parsesAiPickJson() {
        val raw = JSONObject("""{"ids":[1,3],"source":"claude","summary":"Cleaned caches"}""")
        val parsed = raw.toCleanupAiPick()
        assertEquals(listOf(1L, 3L), parsed.ids)
        assertEquals("claude", parsed.source)
        assertEquals("Cleaned caches", parsed.summary)
    }

    @Test
    fun smartRulePickRespectsPhoneEligibilityAndProtectsVolumes() {
        val lines = listOf(
            line(1L, "caches", "cache", phone = true, ticked = false),
            line(2L, "docker", "volume", phone = true, ticked = false),
            line(3L, "system", "apt_cache", phone = false, ticked = false),
            line(4L, "worktrees", "workspace", phone = true, ticked = true),
            line(5L, "docker", "running_container", phone = true, ticked = false),
        )
        val pick = smartRulePick(lines)
        assertEquals("rules", pick.source)
        assertEquals(listOf(1L, 4L), pick.ids)
        assertTrue(pick.summary.contains("computer-only"))
    }

    @Test
    fun ticksWithIdsAndToggleGroupFilterNonPhoneLines() {
        val lines = listOf(
            line(1L, "caches", "cache", phone = true, ticked = false),
            line(2L, "caches", "cache", phone = true, ticked = true),
            line(3L, "caches", "cache", phone = false, ticked = true),
        )
        val initial = CleanupTicks.defaults(lines)
        assertEquals(setOf(2L), initial.ticked)

        val toggledOn = initial.toggleGroup("caches", lines)
        assertEquals(setOf(1L, 2L), toggledOn.ticked)

        val toggledOff = toggledOn.toggleGroup("caches", lines)
        assertEquals(emptySet<Long>(), toggledOff.ticked)

        val applied = toggledOff.withIds(listOf(1L, 3L, 99L), lines)
        assertEquals(setOf(1L), applied.ticked)
    }
}
