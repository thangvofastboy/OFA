package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PullRequestTest {
    private fun pr(head: String = "feat/x", counts: CheckCounts = CheckCounts(12, 1, 2, 0)) =
        PullRequestView(123, "Title", "open", head, counts, emptyList(), truncated = false)

    @Test
    fun theHeadingNamesTheNumberAndTheBranch() {
        assertEquals("PR #123 · feat/x", cardHeading(pr()))
        assertEquals("PR #123", cardHeading(pr(head = "")))
    }

    @Test
    fun theSummaryCountsPassedFailedAndPending() {
        assertEquals("✓ 12 / ✗ 1 / ⏳ 2", checkSummary(CheckCounts(12, 1, 2, 0)))
    }

    @Test
    fun theSummaryLeavesOutZerosAndSkippedChecks() {
        assertEquals("✓ 3", checkSummary(CheckCounts(3, 0, 0, 5)))
        assertEquals("✗ 1 / ⏳ 2", checkSummary(CheckCounts(0, 1, 2, 0)))
        assertNull(checkSummary(CheckCounts(0, 0, 0, 4)))
        assertNull(checkSummary(CheckCounts(0, 0, 0, 0)))
    }

    @Test
    fun theTotalCoversEveryCheckNotOnlyTheListedOnes() {
        assertEquals(15, CheckCounts(12, 1, 2, 0).total)
    }

    @Test
    fun onlyAnHttpsLinkIsOpened() {
        assertEquals("https://github.com/o/r/actions/runs/1", safeLogUrl("https://github.com/o/r/actions/runs/1"))
        for (refused in listOf(
            null,
            "",
            "http://ci.example/log",
            "javascript:alert(1)",
            "intent://scan/#Intent;scheme=zxing;end",
            "file:///etc/passwd",
            "content://x/y",
            "ftp://ci.example/log",
            "hTTp://ci.example/log",
            "https://",
            "https:///path",
            "https://user:pw@ci.example/log",
            "https://ci.example/a b",
            "https://ci.example/\u001b[2J",
            "https://ci.example/" + "a".repeat(600),
            "//ci.example/log",
            "not a url",
        )) {
            assertNull("$refused", safeLogUrl(refused))
        }
    }

    @Test
    fun onlyAFailedCheckWithALinkOpensAnything() {
        val link = "https://ci.example/log"
        assertEquals(link, openableLink(PullRequestCheck("lint", CheckOutcome.Failed, link)))
        assertNull(openableLink(PullRequestCheck("lint", CheckOutcome.Failed, null)))
        assertNull(openableLink(PullRequestCheck("lint", CheckOutcome.Failed, "http://ci.example/log")))
        for (outcome in listOf(CheckOutcome.Passed, CheckOutcome.Pending, CheckOutcome.Skipped)) {
            assertNull(openableLink(PullRequestCheck("x", outcome, link)))
        }
    }
}
