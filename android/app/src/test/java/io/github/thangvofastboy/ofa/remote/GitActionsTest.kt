package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GitActionsTest {
    @Test
    fun buildsAndValidatesGitAndPrArgs() {
        assertEquals(listOf("git", "commit", "fix typo"), gitCommitArgs(" fix typo "))
        assertNull(gitCommitArgs("   "))
        assertNull(gitCommitArgs("a".repeat(MAX_GIT_MESSAGE + 1)))

        assertEquals(listOf("git", "push"), gitPushArgs())
        assertEquals(listOf("pr", "queue"), prQueueArgs())

        assertEquals(listOf("pr", "create"), prCreateArgs())
        assertEquals(
            listOf("pr", "create", "--title", "Ship it", "--body", "notes"),
            prCreateArgs(" Ship it ", " notes "),
        )
        assertNull(prCreateArgs("t".repeat(MAX_PR_TITLE_LEN + 1)))
        assertNull(prCreateArgs("ok", "b".repeat(MAX_GIT_MESSAGE + 1)))

        assertEquals(listOf("pr", "comment", "LGTM"), prCommentArgs(" LGTM "))
        assertNull(prCommentArgs(""))

        assertEquals(listOf("pr", "review", "approve"), prReviewArgs("APPROVE"))
        assertEquals(
            listOf("pr", "review", "changes", "--body", "fix nit"),
            prReviewArgs("changes", " fix nit "),
        )
        assertNull(prReviewArgs("bogus"))
    }
}
