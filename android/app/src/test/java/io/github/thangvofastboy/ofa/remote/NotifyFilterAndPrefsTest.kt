package io.github.thangvofastboy.ofa.remote

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NotifyFilterAndPrefsTest {
    private val server = Server("a", "http://10.0.0.1:8787", "token-a", alias = "workstation")

    private fun fleetWithBlockedAndProposal(): Fleet {
        val starred = Agent("p-star", "w1", "claude-star", "Needs review", "blocked", false, favorite = true, stateSeq = 1)
        val regular = Agent("p-reg", "w1", "claude-reg", "Needs input", "blocked", false, favorite = false, stateSeq = 2)
        val proposal = Proposal(42L, "Run build", "Cargo check", null, "claude")
        return Fleet()
            .next(listOf(server), emptyMap(), 0, 0)
            .next(
                listOf(server),
                mapOf(server to Poll.Done(Agents(emptyList(), listOf(starred, regular)), listOf(proposal))),
                0,
                1,
            )
    }

    @Test
    fun fleetNoticesHonorsBlockedProposalsFavoritesAndQuickActions() {
        val fleet = fleetWithBlockedAndProposal()
        val abilities = mapOf(server.origin to Abilities(approve = true, secretRefused = false))

        val noBlocked = fleet.notices(
            before = emptySet(),
            abilities = abilities,
            locked = false,
            sdkBelow31 = false,
            filter = NotifyFilter(blocked = false, proposals = true),
        )
        assertEquals(listOf(NoticeKind.PROPOSAL), noBlocked.show.map { it.kind })

        val noProposals = fleet.notices(
            before = emptySet(),
            abilities = abilities,
            locked = false,
            sdkBelow31 = false,
            filter = NotifyFilter(blocked = true, proposals = false),
        )
        assertTrue(noProposals.show.all { it.kind == NoticeKind.BLOCKED })
        assertEquals(2, noProposals.show.size)

        val starredNoActions = fleet.notices(
            before = emptySet(),
            abilities = abilities,
            locked = false,
            sdkBelow31 = false,
            filter = NotifyFilter(blocked = true, proposals = true, onlyFavorites = true, quickActions = false),
        )
        assertEquals(setOf("p-star", null), starredNoActions.show.map { it.paneId }.toSet())
        assertTrue(starredNoActions.show.all { it.actions.isEmpty() && it.quickChoices.isEmpty() && !it.authRequired })
    }

    @Test
    fun blockedNoticeWithoutQuickActionsKeepsDetailButStripsButtonsAndChoices() {
        val question = AgentQuestion(
            question = listOf("Proceed with deploy?"),
            choices = listOf(
                QuestionChoice(1, "Yes", null, false),
                QuestionChoice(2, "No", null, false),
            ),
            selected = 0,
        )
        val agent = Agent("p-1", "w1", "claude", "title", "blocked", true, stateSeq = 5)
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
            quickActions = false,
        )
        assertTrue(notice.detail?.contains("Proceed with deploy?") == true)
        assertTrue(notice.actions.isEmpty())
        assertTrue(notice.quickChoices.isEmpty())
        assertFalse(notice.authRequired)
        assertEquals(null, notice.question)
    }

    @Test
    fun remoteEventNoticesFiltersKindsAndFavoritesWhileAdvancingWatermark() {
        val batch = listOf(
            RemoteNotice(10, "needs_attention", "Prompt", "body", "claude", "p-star", "t1", "w1", 100),
            RemoteNotice(11, "finished", "Done star", "ok", "claude", "p-star", "t1", "w1", 101),
            RemoteNotice(12, "finished", "Done regular", "ok", "codex", "p-reg", "t2", "w1", 102),
            RemoteNotice(13, "custom", "Custom system", "info", null, null, null, null, 103),
        )

        val (seen1, onlyCustom) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            items = batch,
            lastSeenId = 9L,
            locked = false,
            filter = NotifyFilter(blocked = false, finished = false, custom = true, quickActions = false),
        )
        assertEquals(13L, seen1)
        assertEquals(listOf("Custom system"), onlyCustom.map { it.title })
        assertTrue(onlyCustom[0].actions.isEmpty())
        assertFalse(onlyCustom[0].authRequired)

        val (seen2, favOnly) = remoteEventNotices(
            origin = server.origin,
            computerLabel = server.label,
            many = false,
            items = batch,
            lastSeenId = 9L,
            locked = false,
            filter = NotifyFilter(blocked = true, finished = true, custom = true, onlyFavorites = true),
            favoritePanes = setOf("p-star"),
        )
        assertEquals(13L, seen2)
        assertEquals(listOf("Prompt", "Done star", "Custom system"), favOnly.map { it.title })
    }

    @Test
    fun chatModesNotesFilterAndPreferenceNormalizersWork() {
        assertEquals(ChatPollMode.Fast.activeMs, chatPollIntervalMs("working", false, ChatPollMode.Fast))
        assertEquals(ChatPollMode.Normal.idleMs, chatPollIntervalMs("idle", false, ChatPollMode.Normal))
        assertEquals(ChatPollMode.Battery.unavailableMs, chatPollIntervalMs("working", true, ChatPollMode.Battery))
        assertEquals(ChatPollMode.Normal, ChatPollMode.fromKey("unknown"))

        val items = listOf(
            ChatItem.User("hello"),
            ChatItem.Tool("read_file", "a.kt", "done"),
            ChatItem.Note("compacted context"),
            ChatItem.Assistant("hi"),
        )
        assertEquals(2, filterChatItems(items, showTools = false, query = "", showNotes = false).size)
        assertEquals(3, filterChatItems(items, showTools = false, query = "", showNotes = true).size)
        assertEquals(3, filterChatItems(items, showTools = true, query = "", showNotes = false).size)
        assertEquals(4, filterChatItems(items, showTools = true, query = "", showNotes = true).size)

        assertEquals(DefaultComputerTab.Chat, DefaultComputerTab.fromKey("chat"))
        assertEquals(DefaultComputerTab.Overview, DefaultComputerTab.fromKey("invalid"))
        assertEquals(15, normalizeBackgroundPollSec(5))
        assertEquals(120, normalizeBackgroundPollSec(120))
        assertEquals(300, normalizeBackgroundPollSec(999))
        assertEquals(0.5f, normalizeSpeechRate(0.1f), 0.001f)
        assertEquals(2.0f, normalizeSpeechRate(5.0f), 0.001f)

        val next = Fleet()
            .next(listOf(server), emptyMap(), 0, 0)
            .next(
                listOf(server),
                mapOf(server to Poll.Done(Agents(emptyList(), emptyList()), emptyList())),
                mono = 1_000L,
                wall = 5_000L,
                pollIntervalMs = 60_000L,
            )
        assertEquals(61_000L, next.servers.single().nextAt)
    }
}
