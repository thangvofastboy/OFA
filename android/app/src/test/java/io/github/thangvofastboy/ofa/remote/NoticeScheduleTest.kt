package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NoticeScheduleTest {
    @Test
    fun overviewIsAskedOnFirstSightThenEveryFifteenMinutes() {
        assertTrue(overviewDue(null, 0))
        assertFalse(overviewDue(1_000, 1_000 + OVERVIEW_MS - 1))
        assertTrue(overviewDue(1_000, 1_000 + OVERVIEW_MS))
    }

    @Test
    fun moreIdIsStablePerComputerAndNotAnItemsId() {
        val origin = "http://10.0.0.1:8787"
        assertEquals(moreId(origin), moreId(origin))
        assertNotEquals(moreId(origin), moreId("http://10.0.0.2:8787"))
        assertNotEquals(moreId(origin), noticeId(NoticeKey(NoticeKind.BLOCKED, origin, "more")))
        assertTrue(moreId(origin) >= FIRST_NOTICE_ID)
    }

    @Test
    fun abilitiesChangeOnlyWhereTheyDiffer() {
        val a = "http://a"
        val b = "http://b"
        val before = mapOf(a to Abilities(true, false), b to Abilities(null, false))
        assertEquals(emptySet<String>(), changedAbilities(before, before))
        // A computer missing on one side is the unknown default, not a change.
        assertEquals(emptySet<String>(), changedAbilities(before, mapOf(a to Abilities(true, false))))
        assertEquals(setOf(a), changedAbilities(before, mapOf(a to Abilities(false, false), b to Abilities(null, false))))
        assertEquals(setOf(b), changedAbilities(before, before + (b to Abilities(null, true))))
    }
}
