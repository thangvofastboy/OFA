package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentTaskProfilesTest {
    private fun task(
        state: AgentTaskState = AgentTaskState.RUNNING,
        kind: String = "claude",
        local: Boolean = true,
        pane: String? = "p1",
    ) = AgentTask(
        id = 2, rootId = 1, parentId = 1, title = "t", prompt = null, kind = kind, model = null, effort = null,
        state = state, rawState = state.wire, reason = null, reportStatus = null, report = null, branch = null, afterId = null,
        depth = 1, local = local, pane = pane,
    )

    private val profiles = listOf(TaskProfile("work", false), TaskProfile("old", true), TaskProfile("home", false))
    private val limits = AgentTaskLimits(3, 8, 2, listOf("claude"), null)

    @Test
    fun parsesProfilesRowsAndTreeLists() {
        val list = JSONObject(
            """{"tasks":[{"id":1,"state":"running","profile":"auto","launch_profile":"work"}],
               "trees":{"1":{"root":1,"limits":{"max_running":3,"max_total":8,"max_depth":2,"allowed_kinds":[],"allowed_profiles":["work","home"]},"running":1,"total":1}},
               "defaults":{"limits":{"max_running":3,"max_total":8,"max_depth":2,"allowed_kinds":["claude"],"allowed_profiles":[]},
                           "profiles":[{"name":"work","disabled":false},{"name":"old","disabled":true}]}}""",
        ).toAgentTaskList()
        val row = list.tasks.single()
        assertEquals("auto", row.profile)
        assertEquals("work", row.launchProfile)
        assertEquals("work", shownProfile(row))
        assertEquals(listOf("work", "home"), list.trees.getValue(1).limits?.allowedProfiles)
        assertEquals(listOf(TaskProfile("work", false), TaskProfile("old", true)), list.profiles)
        assertEquals(emptyList<String>(), list.limits?.allowedProfiles)
    }

    @Test
    fun anOlderComputerWithoutProfilesHidesThem() {
        val list = JSONObject("""{"tasks":[{"id":3,"state":"queued"}],"defaults":{"limits":{"max_running":1,"max_total":1,"max_depth":1,"allowed_kinds":[]}}}""").toAgentTaskList()
        assertTrue(list.profiles.isEmpty())
        assertNull(list.tasks.single().profile)
        assertNull(shownProfile(list.tasks.single()))
        assertEquals(emptyList<String>(), list.limits?.allowedProfiles)
        assertFalse(canPickProfile(task(), list.profiles))
    }

    @Test
    fun limitsJsonAlwaysSendsTheProfileListInOrder() {
        val with = limits.copy(allowedProfiles = listOf("work", "gone"))
        assertEquals(listOf("work", "gone"), List(with.toJson().getJSONArray("allowed_profiles").length()) { with.toJson().getJSONArray("allowed_profiles").getString(it) })
        assertEquals(with, with.toJson().toAgentTaskLimits())
        assertEquals(0, limits.toJson().getJSONArray("allowed_profiles").length())
    }

    @Test
    fun profileBodyKeepsTheAskedProfileWhenNull() {
        assertEquals("{}", profileBody(null).toString())
        assertEquals("auto", profileBody(AUTO_PROFILE).getString("profile"))
        assertEquals("work", profileBody("work").getString("profile"))
    }

    @Test
    fun widensProfilesMirrorsTheComputer() {
        // (was, new, widens)
        listOf<Triple<List<String>, List<String>, Boolean>>(
            Triple(emptyList(), emptyList(), false),
            Triple(emptyList(), listOf("a"), false),
            Triple(listOf("a"), emptyList(), true),
            Triple(listOf("a"), listOf("a", "b"), true),
            Triple(listOf("a", "b"), listOf("a"), false),
            Triple(listOf("a", "b"), listOf("b", "a"), false),
            Triple(listOf("a"), listOf("b"), true),
        ).forEach { (was, new, widens) -> assertEquals("$was -> $new", widens, widensProfiles(was, new)) }
        val was = limits.copy(allowedProfiles = listOf("a"))
        assertTrue(limitsRaise(was, was.copy(allowedProfiles = emptyList())))
        assertFalse(limitsRaise(was.copy(allowedProfiles = listOf("a", "b")), was))
    }

    @Test
    fun parseLimitsInputCarriesThePickedProfiles() {
        assertEquals(limits.copy(allowedProfiles = listOf("work")), parseLimitsInput("3", "8", "2", "", listOf("claude"), listOf("work")))
    }

    @Test
    fun chipsKeepTheStoredListFirstAndAddEnabledProfiles() {
        val chips = allowedProfileChips(listOf("home", "gone"), profiles)
        assertEquals(listOf("home", "gone", "work"), chips)
        // An unchanged pick compares equal to the stored list, so Save stays off.
        assertEquals(listOf("home", "gone"), orderedSelection(chips, setOf("gone", "home")))
        assertEquals(listOf("work", "home"), enabledProfiles(profiles))
    }

    @Test
    fun supervisorPickStaysInsideTheAllowedList() {
        assertEquals(AUTO_PROFILE, supervisorPick(AUTO_PROFILE, listOf("work")))
        assertEquals("work", supervisorPick("work", listOf("work")))
        assertEquals(AUTO_PROFILE, supervisorPick("home", listOf("work")))
        assertEquals("home", supervisorPick("home", emptyList()))
    }

    @Test
    fun profileActionsNeedClaudeOnThisComputer() {
        assertTrue(canPickProfile(task(state = AgentTaskState.AWAITING_APPROVAL), profiles))
        assertTrue(canPickProfile(task(kind = "CLAUDE"), profiles))
        assertFalse(canPickProfile(task(kind = "codex"), profiles))
        assertFalse(canPickProfile(task(local = false), profiles))
        assertFalse(canPickProfile(task(), emptyList()))
        assertTrue(canSwitchProfile(task(), profiles))
        assertFalse(canSwitchProfile(task(pane = null), profiles))
        assertFalse(canSwitchProfile(task(state = AgentTaskState.STARTING), profiles))
        assertFalse(canSwitchProfile(task(state = AgentTaskState.DONE), profiles))
        assertFalse(canSwitchProfile(task(kind = "codex"), profiles))
    }

    @Test
    fun profileRefusalsAndReasonHaveThePhonesWords() {
        mapOf(
            "conversation_not_shared" to R.string.agent_tasks_err_conversation_not_shared,
            "no_allowed_profile" to R.string.agent_tasks_err_no_allowed_profile,
            "no_other_profile" to R.string.agent_tasks_err_no_other_profile,
            "not_claude" to R.string.agent_tasks_err_not_claude,
            "on_host" to R.string.agent_tasks_err_on_host,
            "profile_unavailable" to R.string.agent_tasks_err_profile_unavailable,
            "same_profile" to R.string.agent_tasks_err_same_profile,
            "stop_failed" to R.string.agent_tasks_err_stop_failed,
            "switch_in_progress" to R.string.agent_tasks_err_switch_in_progress,
        ).forEach { (code, res) -> assertEquals(code, res, agentTaskErrorRes(code)) }
        // Its message says whether the old profile runs again, so the computer's words are kept.
        assertNull(agentTaskErrorRes("switch_failed"))
        assertNull(agentTaskErrorRes("bad_request"))
        assertEquals(R.string.agent_task_reason_profile_not_allowed, agentTaskReasonRes("profile_not_allowed"))
    }
}
