package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PrMergeTest {
    private fun samplePr(
        state: String = "open",
        headOid: String = "0123456789abcdef0123456789abcdef01234567",
        mergeMethods: List<String> = listOf("merge", "squash", "rebase"),
        mergeable: Boolean = true,
        mergeReason: String = "Clean",
        allowMerge: Boolean = true,
    ) = PullRequestView(
        number = 42,
        title = "Ship feature",
        state = state,
        head = "feat/x",
        counts = CheckCounts(3, 0, 0, 0),
        checks = emptyList(),
        truncated = false,
        headOid = headOid,
        mergeMethods = mergeMethods,
        mergeable = mergeable,
        mergeReason = mergeReason,
        allowMerge = allowMerge,
    )

    @Test
    fun mergeActionHiddenUnlessAllowedLiveOpenAndConfigured() {
        assertTrue(canShowMergeAction(samplePr(), offlineOrStale = false))
        assertFalse(canShowMergeAction(samplePr(allowMerge = false), offlineOrStale = false))
        assertFalse(canShowMergeAction(samplePr(), offlineOrStale = true))
        assertFalse(canShowMergeAction(samplePr(state = "draft"), offlineOrStale = false))
        assertFalse(canShowMergeAction(samplePr(state = "merged"), offlineOrStale = false))
        assertFalse(canShowMergeAction(samplePr(headOid = ""), offlineOrStale = false))
        assertFalse(canShowMergeAction(samplePr(mergeMethods = emptyList()), offlineOrStale = false))
    }

    @Test
    fun defaultMethodPrefersSquashThenMergeThenRebase() {
        assertEquals("squash", defaultMergeMethod(listOf("merge", "squash", "rebase")))
        assertEquals("merge", defaultMergeMethod(listOf("rebase", "merge")))
        assertEquals("rebase", defaultMergeMethod(listOf("rebase")))
        assertNull(defaultMergeMethod(emptyList()))
    }

    @Test
    fun readinessLabelReflectsMergeableAndReason() {
        assertEquals("Ready to merge", mergeReadinessLabel(samplePr(mergeable = true)))
        assertEquals(
            "Blocked by checks",
            mergeReadinessLabel(samplePr(mergeable = false, mergeReason = "Blocked by checks")),
        )
        assertEquals(
            "Not mergeable",
            mergeReadinessLabel(samplePr(mergeable = false, mergeReason = "")),
        )
    }
}
