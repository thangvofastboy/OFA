package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OrchestratorTest {
    @Test
    fun parsesCompaniesBudgetAndDigest() {
        val companies = JSONObject(
            """
            {
              "active": "acme",
              "companies": [
                {"slug": "default", "name": "Default", "active": false, "members": 0, "repos": 0},
                {"slug": "acme", "name": "Acme Corp", "active": true, "members": 3, "repos": 2}
              ],
              "directory": "/home/me/.config/ofa/companies",
              "skipped": ["bad.toml: invalid"]
            }
            """.trimIndent(),
        ).toCompanyListData()
        assertEquals("acme", companies.active)
        assertEquals(2, companies.companies.size)
        assertTrue(companies.companies[1].active)
        assertEquals(listOf("bad.toml: invalid"), companies.skipped)

        val budget = JSONObject(
            """
            {
              "company": "acme",
              "name": "Acme Corp",
              "period": "month",
              "since": "2026-12-01T00:00:00Z",
              "estimate": true,
              "spend_usd": 12.5,
              "soft_usd": 20.0,
              "hard_usd": null,
              "state": "within"
            }
            """.trimIndent(),
        ).toBudgetData()
        assertEquals("acme", budget.company)
        assertEquals(12.5, budget.spendUsd, 0.001)
        assertEquals(20.0, budget.softUsd ?: -1.0, 0.001)
        assertNull(budget.hardUsd)
        assertEquals("within", budget.state)

        val digest = JSONObject(
            """
            {
              "company": "acme",
              "since": "2026-12-29",
              "estimate": true,
              "spend_usd": 4.25,
              "members": [{"member": "alice", "spend_usd": 3.0}],
              "activity": [{"kind": "dispatched", "count": 2}],
              "waiting": 1
            }
            """.trimIndent(),
        ).toDigestData()
        assertEquals(4.25, digest.spendUsd, 0.001)
        assertEquals("alice", digest.members.single().member)
        assertEquals(2L, digest.activity.single().count)
        assertEquals(1, digest.waiting)
    }

    @Test
    fun parsesRoutinesCostGatesAndTimeline() {
        val routines = JSONObject(
            """
            {
              "company": "acme",
              "routines": [
                {
                  "name": "nightly",
                  "company": "acme",
                  "enabled": true,
                  "cron": "0 2 * * *",
                  "catch_up": "skip",
                  "next_run": "2026-12-30T02:00:00Z",
                  "last_run": "2026-12-29T02:00:00Z",
                  "last_outcome": "ok",
                  "repo": "/src/app",
                  "issue": null,
                  "member": "bot",
                  "persona": null,
                  "agent": "claude",
                  "model": null,
                  "host": null
                }
              ]
            }
            """.trimIndent(),
        ).toRoutineListData()
        assertEquals("nightly", routines.routines.single().name)
        assertTrue(routines.routines.single().enabled)
        assertEquals("ok", routines.routines.single().lastOutcome)

        val cost = JSONObject(
            """
            {
              "estimate": true,
              "total_usd": 2.5,
              "models": [{"model": "claude-sonnet", "cost_micro_usd": 2500000, "samples": 4}],
              "runs": [{"run": "r1", "host": "local", "branch": "feat/x", "cost_micro_usd": 1500000, "samples": 2}]
            }
            """.trimIndent(),
        ).toCostReportData()
        assertEquals(2.5, cost.totalUsd, 0.001)
        assertEquals(2_500_000L, cost.models.single().costMicroUsd)
        assertEquals(4L, cost.models.single().samples)
        assertEquals("r1", cost.runs.single().run)
        assertEquals(1_500_000L, cost.runs.single().costMicroUsd)

        val gates = JSONObject(
            """
            {
              "run": "r1",
              "branch": "feat/x",
              "gates": {
                "checks": {"state": "passed", "round": 1, "flaky": 0},
                "e2e": {"state": "running", "round": 1, "max": 3},
                "review": {"state": "failed", "round": 2, "max": 3, "findings": 4},
                "lint": {"state": "error", "reason": "missing tool"},
                "smoke": {"state": "pending"}
              }
            }
            """.trimIndent(),
        ).toGateStatusData()
        assertEquals("passed", gates.gates.first { it.kind == "checks" }.state)
        assertEquals(0L, gates.gates.first { it.kind == "checks" }.flaky)
        assertEquals(3, gates.gates.first { it.kind == "e2e" }.max)
        assertEquals(4, gates.gates.first { it.kind == "review" }.findings)
        assertEquals("missing tool", gates.gates.first { it.kind == "lint" }.reason)
        assertEquals("pending", gates.gates.first { it.kind == "smoke" }.state)

        val timeline = JSONObject(
            """
            {
              "run": "r1",
              "branch": "feat/x",
              "review": "pending",
              "next": 7,
              "entries": [
                {"seq": 7, "at": "2026-12-29T10:00:00Z", "kind": "dispatched", "actor": "user", "payload": {"branch": "feat/x"}}
              ]
            }
            """.trimIndent(),
        ).toTimelineData()
        assertEquals(7L, timeline.next)
        assertEquals("feat/x", timeline.entries.single().detail)
    }

    @Test
    fun parsesOrgPersonasBoardAndMessages() {
        val org = JSONObject(
            """
            {
              "company": "acme",
              "members": [
                {"id": "lead", "name": "Lead", "role": "eng", "role_name": "Engineer", "depth": 0, "reports_to": null, "persona": "architect", "kind": "claude", "model": "opus", "host": null}
              ]
            }
            """.trimIndent(),
        ).toOrgChartData()
        assertEquals("Engineer", org.members.single().roleName)

        val personas = JSONArray(
            """[{"id":"reviewer","name":"Reviewer","emoji":"🔍","description":"Finds bugs"}]""",
        ).toPersonaList()
        assertEquals("reviewer", personas.single().id)
        assertEquals("🔍", personas.single().emoji)

        val detail = JSONObject(
            """{"id":"reviewer","name":"Reviewer","emoji":"🔍","description":"Finds bugs","body":"Check edge cases."}""",
        ).toPersonaDetail()
        assertEquals("Check edge cases.", detail?.body)

        val board = JSONArray(
            """[{"identifier":"OFA-1","title":"Fix bug","state":"open","url":null,"author":"alice","labels":["bug"],"pull_request":42}]""",
        ).toOrchestratorItems()
        assertEquals("OFA-1", board.single().identifier)
        assertEquals(listOf("bug"), board.single().labels)
        assertEquals(42L, board.single().pullRequest)

        val log = JSONObject(
            """{"entries":[{"at":"2026-12-29 10:00:00","from":"p1","to":"p2","outcome":"sent","text":"ping","note":null}]}""",
        ).toAgentMessageLog()
        assertEquals("p2", log.single().to)
        assertEquals("sent", log.single().outcome)
    }

    @Test
    fun buildsAndValidatesRelayArgs() {
        assertEquals(listOf("company", "use", "acme"), companyUseArgs(" acme "))
        assertNull(companyUseArgs("   "))
        assertEquals(listOf("routine", "run", "--company", "acme", "nightly"), routineRunArgs("nightly", "acme"))
        assertEquals(listOf("routine", "run", "nightly"), routineRunArgs("nightly", ""))
        assertNull(routineRunArgs(""))
        assertEquals(listOf("gate", "status", "--run", "r1"), gateStatusArgs("r1"))
        assertNull(gateStatusArgs(" "))
        assertEquals(listOf("gate", "run", "checks", "--run", "r1"), gateRunArgs("CHECKS", "r1"))
        assertNull(gateRunArgs("bogus", "r1"))
        assertEquals(listOf("timeline", "r1", "--limit", "100"), timelineArgs("r1", 999))
        assertNull(timelineArgs(""))
        assertEquals(listOf("retry", "r1"), retryArgs("r1"))
        assertNull(retryArgs(""))
        assertEquals(
            listOf("review", "verdict", "approve", "--run", "r1", "--repo", "/src/app", "--note", "lgtm"),
            reviewVerdictArgs("approve", "r1", "/src/app", "lgtm"),
        )
        assertNull(reviewVerdictArgs("invalid", "r1", "/src/app"))
        assertNull(reviewVerdictArgs("approve", "r1", ""))
        assertEquals(listOf("fan-out", "--agent", "claude:8", "check"), fanOutArgs("check", "Claude", 20))
        assertNull(fanOutArgs("", "claude", 2))
        assertEquals(listOf("message", "send", "--to", "3", "hi"), messageSendArgs("3", "hi"))
        assertNull(messageSendArgs("3", " "))
        assertEquals(listOf("orchestrator", "items", "--repo", "/src/app"), orchestratorItemsArgs("/src/app"))
        assertNull(orchestratorItemsArgs(" "))
        assertEquals(listOf("persona", "show", "reviewer"), personaShowArgs("reviewer"))
        assertNull(personaShowArgs(""))
    }

    @Test
    fun extractsOpenReposAndFormatsRelayedNotes() {
        val tabs = listOf(
            Tab("t1", "w1", 1, "a", "idle", false, cwd = "/src/b"),
            Tab("t2", "w1", 2, "b", "idle", false, cwd = "  "),
            Tab("t3", "w1", 3, "c", "idle", false, cwd = "/src/a"),
            Tab("t4", "w1", 4, "d", "idle", false, cwd = "/src/b"),
            Tab("t5", "w1", 5, "e", "idle", false, cwd = null),
        )
        assertEquals(listOf("/src/a", "/src/b"), openRepoPaths(tabs))

        assertEquals("term off", relayedNote(Relayed.NeedsTerminal("terminal_disabled", "term off")))
        assertEquals("confirm PC", relayedNote(Relayed.ConfirmOnComputer("confirm PC")))
        assertEquals("Approve this phone in Settings on the computer first", relayedNote(Relayed.NeedsApproval))
        assertEquals("wait", relayedNote(Relayed.NotNow("wait")))
        assertEquals("boom", relayedNote(Relayed.Failed("not_found", "boom")))
        assertEquals("nope", relayedNote(Relayed.Refused("needs_repo", "nope")))
        assertEquals("done", relayedNote(Relayed.Ran(JSONObject().put("message", "done"))))
        assertNull(relayedNote(Relayed.Started("t1")))
    }
}
