package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WorktreesTest {
    @Test
    fun aBranchIsTrimmedAndEmptyLetsHerdrNameOne() {
        assertEquals("fix/login", branchName("  fix/login "))
        assertEquals("", branchName("   "))
    }

    @Test
    fun aNameGitWouldRefuseIsNotSent() {
        for (bad in listOf("-x", "a..b", "a b", "HEAD", "@", "x.lock", "a/.b", "a//b", "a~1", "x.", "a@{1}", "b".repeat(201))) {
            assertNull(bad, branchName(bad))
        }
        assertEquals("b".repeat(200), branchName("b".repeat(200)))
    }

    @Test
    fun onlyAGitCheckoutWithAnIdBranches() {
        val workspace = Workspace("w_1", "web", "main", "idle", false)
        assertTrue(canBranch(workspace))
        assertFalse(canBranch(workspace.copy(branch = null)))
        assertFalse(canBranch(workspace.copy(id = null)))
    }
}
