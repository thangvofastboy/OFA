package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DevLoopModelsTest {

    @Test
    fun computeLineNumbersTracksUnifiedDiffHunks() {
        val rows = listOf(
            DiffRow('h', "diff --git a/src/lib.rs b/src/lib.rs"),
            DiffRow('@', "@@ -10,3 +20,4 @@ fn demo()"),
            DiffRow(' ', "let a = 1;"),
            DiffRow('-', "let b = 2;"),
            DiffRow('+', "let b = 3;"),
            DiffRow('+', "let c = 4;"),
            DiffRow(' ', "let d = 5;"),
        )
        assertEquals(listOf(null, null, 20, 11, 21, 22, 23), computeLineNumbers(rows))
    }

    @Test
    fun reviewFeedbackBodySerializesNotesAndOptionalLine() {
        val body = reviewFeedbackBody(
            listOf(
                DiffLineComment("src/main.rs", 42, "new", "+let x = 1;", "Use a const"),
                DiffLineComment("README.md", null, "old", "-old doc", "Clean this up"),
            ),
        )
        val notes = body.getJSONArray("notes")
        assertEquals(2, notes.length())
        val first = notes.getJSONObject(0)
        assertEquals("src/main.rs", first.getString("path"))
        assertEquals(42, first.getInt("line"))
        assertEquals("new", first.getString("side"))
        assertEquals("+let x = 1;", first.getString("code"))
        assertEquals("Use a const", first.getString("comment"))

        val second = notes.getJSONObject(1)
        assertFalse(second.has("line"))
        assertEquals("old", second.getString("side"))
    }

    @Test
    fun parsesCaffeineAndCostAndActivityJson() {
        assertEquals(CaffeineMode.Off, JSONObject("""{"state":"off"}""").toCaffeineMode())
        assertEquals(CaffeineMode.Pending, JSONObject("""{"state":"pending"}""").toCaffeineMode())
        assertEquals(CaffeineMode.Indefinite, JSONObject("""{"state":"indefinite"}""").toCaffeineMode())
        assertEquals(CaffeineMode.UntilAgentsFinish, JSONObject("""{"state":"until_agents_finish"}""").toCaffeineMode())

        val activity = JSONObject(
            """
            {
              "pane_id": "%7",
              "plan": [{"status":"done","text":"Step 1"}],
              "sub_agents": [{"label":"research","state":"running","started":10,"ended":null}],
              "shells": [{"label":"cargo test","state":"done","started":5,"ended":9}],
              "files": ["crates/ofa/src/lib.rs"]
            }
            """.trimIndent(),
        ).toClaudeActivity()
        assertEquals("%7", activity.paneId)
        assertEquals(1, activity.plan.size)
        assertEquals("done", activity.plan[0].status)
        assertEquals("research", activity.subAgents[0].label)
        assertNull(activity.subAgents[0].ended)
        assertEquals(9L, activity.shells[0].ended)
        assertEquals(listOf("crates/ofa/src/lib.rs"), activity.files)

        val cost = JSONObject(
            """
            {
              "available": true,
              "today_usd": "$1.25",
              "month_usd": "$18.40",
              "today_tokens": "12K",
              "month_tokens": "210K",
              "today_micro": 1250000,
              "month_micro": 18400000
            }
            """.trimIndent(),
        ).toCostSummary()
        assertTrue(cost.available)
        assertEquals("$1.25", cost.todayUsd)
        assertEquals(18400000L, cost.monthMicro)
    }

    @Test
    fun parsesCheckpointsPrStackNotebookLessonsSecurityAndGates() {
        val cpList = JSONObject(
            """
            {
              "branch": "main",
              "checkpoints": [{"id":"cp-1","created":100,"label":"before edit","branch":"feat","files":3,"additions":12,"deletions":4}]
            }
            """.trimIndent(),
        ).toCheckpointList()
        assertEquals("main", cpList.branch)
        assertEquals("cp-1", cpList.checkpoints[0].id)
        assertEquals(12L, cpList.checkpoints[0].additions)

        val diff = JSONObject("""{"from":"cp-1","diff":"+new line","truncated":true}""").toCheckpointDiff()
        assertEquals("cp-1", diff.from)
        assertTrue(diff.truncated)

        val stack = JSONObject(
            """
            {
              "items": [{
                "workspace_id":"ws-1","workspace_name":"api","number":42,"title":"Add endpoint",
                "state":"open","branch":"feat/a","base_branch":"main","parent_number":40,
                "review_decision":"APPROVED","merge_state":"CLEAN","checks_passed":4,"checks_failed":0,"checks_pending":1,"url":"https://example.com"
              }]
            }
            """.trimIndent(),
        ).toPrStack()
        assertEquals(1, stack.size)
        assertEquals(40L, stack[0].parentNumber)
        assertEquals("APPROVED", stack[0].reviewDecision)

        val notes = JSONObject(
            """{"notes":[{"id":"n1","kind":"task","title":"Test","body":"Run gradle","pinned":true,"done":false,"updated":"now"}]}""",
        ).toNotebookList()
        assertEquals(1, notes.size)
        assertTrue(notes[0].pinned)

        val lessons = JSONObject(
            """{"repo_id":"ofa","lessons":[{"number":1,"kind":"gotcha","confidence":90,"pinned":true,"seen":3,"text":"Keep under 1000 lines"}]}""",
        ).toLessonsList()
        assertEquals("ofa", lessons.repoId)
        assertEquals("gotcha", lessons.lessons[0].kind)

        val security = JSONObject(
            """
            {
              "read_at": "12:00",
              "repositories": [{
                "name":"OFA","url":"https://example.com","state":"ok","total":1,"error":null,
                "alerts":[{"number":7,"severity":"high","package":"openssl","summary":"Advisory","url":"https://example.com/7"}]
              }]
            }
            """.trimIndent(),
        ).toSecurityOverview()
        assertEquals("OFA", security.repositories[0].name)
        assertEquals("high", security.repositories[0].alerts[0].severity)

        val gates = JSONObject(
            """{"runs":[{"run_id":"r1","branch":"main","persona":"reviewer","e2e":"passed","e2e_label":"passed","code_review":"running","code_review_label":"running"}]}""",
        ).toGatesOverview()
        assertEquals("r1", gates[0].runId)
        assertEquals("passed", gates[0].e2e)
        assertEquals("running", gates[0].codeReview)
    }
}
