package io.github.thangvofastboy.ofa.remote

import io.github.thangvofastboy.ofa.remote.widget.TAB_CHAT
import io.github.thangvofastboy.ofa.remote.widget.noticeLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AlertsNotificationsTest {
    private val server = Server("a", "http://10.0.0.1:8787", "token-a", alias = "workstation")

    @Test
    fun remoteEventNoticesUsesHighWaterMarkThenEmitsFreshRespectingMuteAndQuiet() {
        val initial = listOf(
            RemoteNotice(1, "finished", "Old done", "body 1", "claude", "p1", "t1", "w1", 100),
            RemoteNotice(2, "needs_attention", "Old question", "body 2", "agy", "p2", "t2", "w2", 101),
        )
        val (seen0, firstShow) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            items = initial,
            lastSeenId = null,
            locked = false,
        )
        assertEquals(2L, seen0)
        assertTrue("First connect sets watermark without replaying old history", firstShow.isEmpty())

        val incoming = initial + listOf(
            RemoteNotice(3, "needs_attention", "Approve edit?", "Allow cargo test", "agy", "p2", "t2", "w2", 102),
            RemoteNotice(4, "finished", "Muted done", "hidden", "claude", "p-muted", "t3", "w3", 103),
        )
        val (seen1, nextShow) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = true,
            items = incoming,
            lastSeenId = seen0,
            locked = false,
            mutedAgents = setOf("p-muted"),
        )
        assertEquals(4L, seen1)
        assertEquals(1, nextShow.size)
        assertEquals(NoticeKind.EVENT, nextShow[0].kind)
        assertEquals("Approve edit?", nextShow[0].title)
        assertEquals("Allow cargo test", nextShow[0].detail)
        assertEquals("p2", nextShow[0].paneId)
        assertEquals("workstation", nextShow[0].computer)

        val (seen2, quietShow) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            items = incoming + RemoteNotice(5, "finished", "Quiet event", null, "agy", "p2", "t2", "w2", 104),
            lastSeenId = seen1,
            locked = false,
            quietNow = true,
        )
        assertEquals(5L, seen2)
        assertTrue(quietShow.isEmpty())
    }

    @Test
    fun blockedNoticePrefersQuestionPreviewAndChatDeepLinkCarriesPaneId() {
        val question = AgentQuestion(
            question = listOf("Apply patch to Cargo.toml?"),
            choices = listOf(
                QuestionChoice(1, "Yes", null, false),
                QuestionChoice(2, "No", null, false),
            ),
            selected = 0,
        )
        val preview = formatQuestionPreview(question)
        assertTrue(preview.contains("Apply patch to Cargo.toml?"))
        assertTrue(preview.contains("1. Yes"))

        val agent = Agent("p-agy", "w1", "agy-agent", "old title", "blocked", true, stateSeq = 4)
        val fleet = Fleet()
            .next(listOf(server), emptyMap(), 0, 0)
            .next(listOf(server), mapOf(server to Poll.Done(Agents(emptyList(), listOf(agent)), emptyList())), 0, 1)
        val round = fleet.notices(
            before = emptySet(),
            abilities = mapOf(server.origin to Abilities(true, false)),
            locked = false,
            sdkBelow31 = false,
            questions = mapOf((server.origin to "p-agy") to preview),
        )
        val blocked = round.show.single()
        assertEquals(preview, blocked.detail)

        val link = noticeLink(listOf(server), server.origin, TAB_CHAT, "p-agy")!!
        assertEquals(CHAT_TAB, link.tab)
        assertEquals("p-agy", link.paneId)
    }

    @Test
    fun suppressesNeedsAttentionForActiveBlockedPanesDeduplicatesBatchAndResetsOnRestart() {
        val batch = listOf(
            RemoteNotice(10, "needs_attention", "Approve?", "Allow edit", "claude", "p-blocked", "t1", "w1", 1_700_000_010),
            RemoteNotice(11, "finished", "Done!", "Tests passed", "codex", "p-done", "t2", "w1", 1_700_000_011),
            RemoteNotice(12, "finished", "  done!  ", "tests   passed", "codex", "p-done", "t2", "w1", 1_700_000_012),
        )
        val (seen1, shown1) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            items = batch,
            lastSeenId = 9L,
            locked = false,
            activeBlockedPanes = setOf("p-blocked"),
            nowEpochSec = 1_700_000_020L,
        )
        assertEquals(12L, seen1)
        assertEquals(1, shown1.size)
        assertEquals("p-done", shown1[0].paneId)
        assertEquals("Done!", shown1[0].title)
        val expectedStableId = noticeId(NoticeKey(NoticeKind.EVENT, server.origin, "pane:p-done:finished"))
        assertEquals(expectedStableId, shown1[0].id)

        // PC restart resets monotonic id below lastSeenId (12 -> 2): old epoch items are skipped,
        // recent items within 60s are delivered without replaying older history.
        val restarted = listOf(
            RemoteNotice(1, "finished", "Stale before restart", null, "codex", "p-old", "t1", "w1", 1_699_999_800),
            RemoteNotice(2, "finished", "Fresh after restart", null, "claude", "p-fresh", "t2", "w1", 1_700_000_090),
        )
        val (seen2, shown2) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            items = restarted,
            lastSeenId = seen1,
            locked = false,
            nowEpochSec = 1_700_000_100L,
        )
        assertEquals(2L, seen2)
        assertEquals(listOf("Fresh after restart"), shown2.map { it.title })
    }

    @Test
    fun blockedNoticeWithPromptAttachesQuickChoicesAndHidesThemWhenLocked() {
        val question = AgentQuestion(
            question = listOf("Run migration?"),
            choices = listOf(
                QuestionChoice(1, "Yes", null, false),
                QuestionChoice(2, "Always allow", null, false),
                QuestionChoice(3, "No", null, false),
                QuestionChoice(4, "Type something", null, true),
            ),
            selected = 0,
        )
        val agent = Agent("p-mig", "w1", "claude", "title", "blocked", true, stateSeq = 7)
        val notice = blockedNotice(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            agent = agent,
            detail = null,
            question = question,
            can = Abilities(approve = true, secretRefused = false),
            locked = false,
            sdkBelow31 = false,
        )
        assertEquals(listOf(question.choices[0], question.choices[1]), notice.quickChoices)
        assertEquals(listOf(NoticeAction.REPLY), notice.actions)
        assertTrue(notice.authRequired)
        assertEquals(listOf("3. No"), remoteInputChoices(question, notice.quickChoices))
        val encoded = notice.extras()[NotificationContract.EXTRA_QUESTION_JSON] as String
        assertEquals(
            question.copy(choices = question.choices.map { it.copy(detail = null) }),
            decodeQuestion(encoded),
        )

        // Single non-text choice keeps OPEN alongside REPLY.
        val singleChoiceQ = question.copy(choices = listOf(question.choices[0]))
        val singleNotice = blockedNotice(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            agent = agent,
            detail = null,
            question = singleChoiceQ,
            can = Abilities(approve = true, secretRefused = false),
            locked = false,
            sdkBelow31 = false,
        )
        assertEquals(listOf(singleChoiceQ.choices[0]), singleNotice.quickChoices)
        assertEquals(listOf(NoticeAction.REPLY, NoticeAction.OPEN), singleNotice.actions)

        // Locked hides question, quickChoices, and all option labels from notice & extras.
        val lockedNotice = blockedNotice(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            agent = agent,
            detail = null,
            question = question,
            can = Abilities(approve = true, secretRefused = false),
            locked = true,
            sdkBelow31 = false,
        )
        assertNull(lockedNotice.question)
        assertTrue(lockedNotice.quickChoices.isEmpty())
        val dump = "${lockedNotice}\n${lockedNotice.extras()}"
        for (secret in listOf("Run migration?", "Always allow", "Type something")) {
            assertFalse(secret, secret in dump)
        }
    }

    @Test
    fun remoteEventNoticesAllowsInlineCommandWhenPaneAvailableAndUnlocked() {
        val withPane = listOf(
            RemoteNotice(10, "finished", "Done", "Tests green", "claude", "p1", "t1", "w1", 200),
        )
        val (_, shown) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            items = withPane,
            lastSeenId = 9L,
            locked = false,
        )
        val eventNotice = shown.single()
        assertEquals(listOf(NoticeAction.REPLY, NoticeAction.OPEN), eventNotice.actions)
        assertTrue(eventNotice.authRequired)
        assertEquals("EVENT", eventNotice.extras()[NotificationContract.EXTRA_NOTICE_KIND])

        val noPane = listOf(
            RemoteNotice(11, "finished", "Done", null, "claude", null, "t1", "w1", 201),
        )
        val (_, noPaneShown) = remoteEventNotices(server.origin, server.label, false, noPane, 10L, locked = false)
        assertEquals(listOf(NoticeAction.OPEN), noPaneShown.single().actions)
        assertFalse(noPaneShown.single().authRequired)

        val (_, refusedShown) = remoteEventNotices(
            server.origin,
            server.label,
            false,
            withPane,
            9L,
            locked = false,
            secretRefused = true,
        )
        assertEquals(listOf(NoticeAction.OPEN), refusedShown.single().actions)
        assertFalse(refusedShown.single().authRequired)

        val (_, lockedOldShown) = remoteEventNotices(
            server.origin,
            server.label,
            false,
            withPane,
            9L,
            locked = true,
            sdkBelow31 = true,
        )
        assertTrue(lockedOldShown.single().actions.isEmpty())
        assertFalse(lockedOldShown.single().authRequired)
    }
}
