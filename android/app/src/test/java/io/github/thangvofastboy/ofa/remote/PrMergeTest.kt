package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PrMergeTest {
    private val head = "0123456789abcdef0123456789abcdef01234567"

    private fun pr(json: String) = JSONObject(json).toPullRequest()!!

    private fun ready(extra: String = "") = pr(
        """{"number": 12, "title": "Fix", "state": "open", "head": "feat/x", "head_oid": "$head",
            "merge_methods": ["squash", "fast-forward", "rebase"], "mergeable": true, "merge_block": null,
            "allow_merge": true, "checks": [{"name": "build", "outcome": "failed", "log": true}] $extra}""",
    )

    @Test
    fun theCardReadsTheHeadMethodsAndReadiness() {
        val pr = ready()
        assertEquals(head, pr.headOid)
        assertEquals(listOf("squash", "rebase"), pr.mergeMethods)
        assertTrue(pr.mergeable)
        assertNull(pr.mergeBlock)
        assertTrue(pr.allowMerge)
        assertTrue(pr.checks.single().hasLog)
        assertNull(readinessText(pr))
        assertTrue(mergeOffered(pr))
    }

    @Test
    fun anOlderOfaOffersNoMergeAndNoLog() {
        val pr = pr("""{"number": 12, "state": "open", "checks": [{"name": "build", "outcome": "failed"}]}""")
        assertFalse(mergeOffered(pr))
        assertFalse(pr.checks.single().hasLog)
        assertEquals("", pr.headOid)
    }

    @Test
    fun theMergeIsHiddenUnlessTheComputerAllowsItOnAnOpenPullRequest() {
        assertFalse(mergeOffered(ready().copy(allowMerge = false)))
        assertFalse(mergeOffered(ready().copy(state = "draft")))
        assertFalse(mergeOffered(ready().copy(headOid = "")))
        assertFalse(mergeOffered(ready().copy(mergeMethods = emptyList())))
    }

    @Test
    fun readinessSaysWhyItCannotBeMerged() {
        val blocked = ready().copy(mergeable = false)
        assertEquals(R.string.pr_block_review_required, readinessText(blocked.copy(mergeBlock = "review_required")))
        assertEquals(R.string.pr_block_conflicts, readinessText(blocked.copy(mergeBlock = "conflicts")))
        assertEquals(R.string.pr_block_checking, readinessText(blocked.copy(mergeBlock = "checking")))
        assertEquals(R.string.pr_block_blocked, readinessText(blocked.copy(mergeBlock = "something new")))
        assertEquals(R.string.pr_block_blocked, readinessText(blocked.copy(mergeBlock = null)))
    }

    @Test
    fun theConfirmSheetNamesTheShortHeadAndTheMethod() {
        assertEquals("0123456", shortHead(head))
        assertEquals(R.string.pr_method_squash, methodLabel("squash"))
        assertEquals(R.string.pr_method_rebase, methodLabel("rebase"))
        assertEquals(R.string.pr_method_merge, methodLabel("merge"))
    }

    @Test
    fun refusalsKeepTheirMeaningAndAnUnknownOutcomeIsNotCalledAFailure() {
        assertEquals(R.string.pr_merge_moved, mergeFailure(ApiError(409, "head_moved", "moved")))
        assertEquals(R.string.pr_merge_not_ready, mergeFailure(ApiError(422, "not_mergeable", "no")))
        assertEquals(R.string.pr_merge_running, mergeFailure(ApiError(409, "merge_running", "busy")))
        assertEquals(R.string.pr_merge_disabled, mergeFailure(ApiError(403, "merge_disabled", "off")))
        assertEquals(R.string.pr_merge_unknown, mergeFailure(java.net.SocketTimeoutException()))
        // The focused workspace has no pull request: definitely not merged, so not "may have gone through".
        assertEquals(R.string.pr_merge_not_followed, mergeFailure(ApiError(404, "not_found", "none")))
        assertEquals("Base branch was modified", mergeDetail(ApiError(502, "github", "Base branch was modified")))
        assertNull(mergeDetail(ApiError(409, "head_moved", "moved")))
    }

    @Test
    fun aMergeAnswerSaysWhetherItMerged() {
        assertEquals(
            MergeResult(true, "Merged pull request #12"),
            JSONObject("""{"merged": true, "number": 12, "message": "Merged pull request #12"}""").toMergeResult(),
        )
        assertFalse(JSONObject("""{"merged": false, "message": "queued"}""").toMergeResult().merged)
    }

    @Test
    fun theLogSheetReadsTheExcerptAndSaysWhyThereIsNone() {
        val log = JSONObject("""{"check": "build", "excerpt": "##[error]boom", "truncated": true}""").toCheckLog()
        assertEquals(CheckLog("build", "##[error]boom", true), log)
        assertEquals(R.string.pr_log_none, logFailure(ApiError(404, "not_found", "none")))
        assertEquals(R.string.pr_log_github, logFailure(ApiError(502, "github", "down")))
        assertEquals(R.string.pr_log_busy, logFailure(ApiError(503, "busy", "busy")))
        assertEquals(R.string.pr_log_failed, logFailure(java.io.IOException()))
        // The computer gates a log as it does the terminal.
        for (code in listOf("terminal_disabled", "terminal_secret", "terminal_network")) {
            assertEquals(R.string.pr_log_terminal, logFailure(ApiError(403, code, "gated")))
        }
    }
}
