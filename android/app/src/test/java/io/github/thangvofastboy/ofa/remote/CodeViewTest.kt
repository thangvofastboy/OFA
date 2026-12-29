package io.github.thangvofastboy.ofa.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CodeViewTest {
    @Test
    fun buildsAndValidatesCodeAndSearchArgs() {
        assertEquals(
            listOf("search", "file", "main", "--repo", "/src/app", "--limit", "20"),
            searchArgs(true, "main", "/src/app"),
        )
        assertNull(searchArgs(false, "", "/src/app"))
        assertNull(searchArgs(false, "fn", ""))

        assertEquals(
            listOf("code", "read", "src/main.rs", "--repo", "/src/app", "--start", "10", "--lines", "40"),
            codeReadArgs("src/main.rs", "/src/app", 10, 40),
        )
        assertNull(codeReadArgs("../secret", "/src/app"))
        assertNull(codeReadArgs("/etc/passwd", "/src/app"))
        assertNull(codeReadArgs("src/main.rs", ""))

        assertEquals(listOf("code", "open", "src/main.rs:12"), codeOpenArgs("src/main.rs", 12))
        assertEquals(listOf("code", "edit", "src/main.rs:12"), codeEditArgs("src/main.rs", 12))
        assertEquals(listOf("scripts", "run"), scriptsRunArgs("run"))
        assertNull(scriptsRunArgs("archive"))
        assertEquals(listOf("assist", "explain"), assistExplainArgs())
        assertEquals(listOf("assist", "explain", "--company", "acme"), assistExplainArgs("acme"))
        assertNull(assistExplainArgs("--bad"))
    }

    @Test
    fun parsesSearchCodeReadAndScriptsJson() {
        val matches = parseSearchResults(
            JSONObject("""{"root":"/src/app","matches":[{"path":"src/lib.rs","line":4,"name":"run","kind":"fn"}]}"""),
        )
        assertEquals(1, matches.size)
        assertEquals("src/lib.rs", matches[0].path)
        assertEquals(4, matches[0].line)

        val excerpt = parseCodeRead(
            JSONObject("""{"path":"src/lib.rs","start":1,"lines":2,"truncated":true,"content":"a\nb"}"""),
        )
        assertTrue(excerpt.truncated)
        assertEquals("a\nb", excerpt.content)

        val scripts = parseScripts(JSONObject("""{"setup":"npm ci","run":"npm test"}"""))
        assertEquals("npm ci", scripts.setup)
        assertEquals("npm test", scripts.run)
    }
}
