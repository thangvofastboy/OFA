package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

private const val MAX_CODE_ARG = 1024
private val ALLOWED_SCRIPTS = setOf("setup", "run")

private fun isRelativeInsideRepo(path: String): Boolean {
    if (path.isBlank() || path.startsWith('/') || path.any { it.isISOControl() }) return false
    val parts = path.replace('\\', '/').split('/')
    return parts.none { it == ".." || it.contains(':') }
}

internal fun searchArgs(files: Boolean, query: String, repo: String, limit: Int = 20): List<String>? {
    val cleanQuery = query.trim()
    val cleanRepo = repo.trim()
    if (cleanQuery.isEmpty() || cleanRepo.isEmpty() || cleanQuery.any { it.isISOControl() } || cleanRepo.any { it.isISOControl() }) {
        return null
    }
    return listOf(
        "search",
        if (files) "file" else "symbol",
        cleanQuery,
        "--repo",
        cleanRepo,
        "--limit",
        limit.coerceIn(1, 200).toString(),
    )
}

internal fun codeReadArgs(path: String, repo: String, start: Int = 1, lines: Int = 120): List<String>? {
    val cleanPath = path.trim()
    val cleanRepo = repo.trim()
    if (!isRelativeInsideRepo(cleanPath) || cleanRepo.isEmpty() || cleanRepo.any { it.isISOControl() }) {
        return null
    }
    return listOf(
        "code",
        "read",
        cleanPath,
        "--repo",
        cleanRepo,
        "--start",
        start.coerceIn(1, 1_000_000).toString(),
        "--lines",
        lines.coerceIn(1, 400).toString(),
    )
}

internal fun codeOpenArgs(path: String, line: Int? = null): List<String>? {
    val clean = path.trim()
    if (clean.isEmpty() || clean.length > MAX_CODE_ARG || clean.any { it.isISOControl() }) return null
    val target = if (line != null && line > 0) "$clean:$line" else clean
    return listOf("code", "open", target)
}

internal fun codeEditArgs(path: String, line: Int? = null): List<String>? {
    val clean = path.trim()
    if (clean.isEmpty() || clean.length > MAX_CODE_ARG || clean.any { it.isISOControl() }) return null
    val target = if (line != null && line > 0) "$clean:$line" else clean
    return listOf("code", "edit", target)
}

internal fun scriptsRunArgs(kind: String): List<String>? {
    val clean = kind.trim().lowercase()
    return if (clean in ALLOWED_SCRIPTS) listOf("scripts", clean) else null
}

internal fun assistExplainArgs(company: String? = null): List<String>? {
    val clean = company?.trim()?.takeIf { it.isNotEmpty() }
    if (clean != null && (clean.startsWith('-') || clean.any { it.isISOControl() })) return null
    return buildList {
        add("assist")
        add("explain")
        if (clean != null) {
            add("--company")
            add(clean)
        }
    }
}

data class SearchMatchRow(val path: String, val line: Int?, val name: String?, val kind: String?)
data class CodeExcerpt(val path: String, val start: Int, val lines: Int, val truncated: Boolean, val content: String)
data class ScriptsView(val setup: String?, val run: String?)

internal fun parseSearchResults(json: JSONObject): List<SearchMatchRow> = buildList {
    val arr = json.optJSONArray("matches") ?: return@buildList
    for (i in 0 until arr.length()) {
        val obj = arr.optJSONObject(i) ?: continue
        val path = obj.optString("path").takeIf { it.isNotBlank() } ?: continue
        add(
            SearchMatchRow(
                path = path,
                line = if (obj.has("line") && !obj.isNull("line")) obj.optInt("line") else null,
                name = obj.optString("name").takeIf { it.isNotBlank() && it != "null" },
                kind = obj.optString("kind").takeIf { it.isNotBlank() && it != "null" },
            ),
        )
    }
}

internal fun parseCodeRead(json: JSONObject): CodeExcerpt = CodeExcerpt(
    path = json.optString("path", ""),
    start = json.optInt("start", 1),
    lines = json.optInt("lines", 0),
    truncated = json.optBoolean("truncated", false),
    content = json.optString("content", ""),
)

internal fun parseScripts(json: JSONObject): ScriptsView = ScriptsView(
    setup = json.optString("setup").takeIf { it.isNotBlank() && it != "null" },
    run = json.optString("run").takeIf { it.isNotBlank() && it != "null" },
)

private enum class CodeTab { Search, Read, Scripts, Explain }

/** Bounded code search/read inside an open checkout, open/edit on PC, scripts, and explain. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CodeViewScreen(
    api: Api,
    secret: String?,
    agents: Agents,
    say: (String) -> Unit,
    onClose: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable { mutableStateOf(CodeTab.Search) }
    var busy by remember { mutableStateOf(false) }
    var repo by rememberSaveable { mutableStateOf("") }
    var query by rememberSaveable { mutableStateOf("") }
    var searchFiles by rememberSaveable { mutableStateOf(true) }
    var matches by remember { mutableStateOf<List<SearchMatchRow>>(emptyList()) }
    var filePath by rememberSaveable { mutableStateOf("") }
    var excerpt by remember { mutableStateOf<CodeExcerpt?>(null) }
    var scripts by remember { mutableStateOf<ScriptsView?>(null) }
    var explainInput by rememberSaveable { mutableStateOf("") }
    var explainAnswer by remember { mutableStateOf<String?>(null) }

    val quickRepos = remember(agents.tabs) { openRepoPaths(agents.tabs).take(4) }

    fun send(words: List<String>, onRan: (Relayed.Ran) -> Unit = {}) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                when (val reply = runControl(api, words, secret)) {
                    is Relayed.Ran -> onRan(reply)
                    else -> relayedNote(reply)?.let(say)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                error.message?.let(say)
            } finally {
                busy = false
            }
        }
    }

    BackHandler(onBack = onClose)
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onClose) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, stringResource(R.string.back))
            }
            Text(
                stringResource(R.string.code_view_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            if (tab == CodeTab.Scripts) {
                IconButton(onClick = { send(listOf("scripts")) { scripts = parseScripts(it.output) } }) {
                    Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh))
                }
            }
        }

        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf(
                CodeTab.Search to R.string.code_tab_search,
                CodeTab.Read to R.string.code_tab_read,
                CodeTab.Scripts to R.string.code_tab_scripts,
                CodeTab.Explain to R.string.code_tab_explain,
            ).forEach { (item, label) ->
                GlassChip(stringResource(label), { tab = item }, selected = tab == item)
            }
        }

        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (tab == CodeTab.Search || tab == CodeTab.Read) {
                item {
                    CodeCard(stringResource(R.string.code_repo_label)) {
                        if (quickRepos.isNotEmpty()) {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                quickRepos.forEach { path ->
                                    GlassChip(path.substringAfterLast('/').ifBlank { path }, { repo = path }, selected = repo == path)
                                }
                            }
                        }
                        OutlinedTextField(
                            value = repo,
                            onValueChange = { repo = it },
                            label = { Text(stringResource(R.string.code_repo_hint)) },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }

            when (tab) {
                CodeTab.Search -> {
                    item {
                        CodeCard(stringResource(R.string.code_tab_search)) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                GlassChip(stringResource(R.string.code_files), { searchFiles = true }, selected = searchFiles)
                                GlassChip(stringResource(R.string.code_symbols), { searchFiles = false }, selected = !searchFiles)
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                                OutlinedTextField(
                                    value = query,
                                    onValueChange = { query = it },
                                    label = { Text(stringResource(R.string.code_query_hint)) },
                                    singleLine = true,
                                    modifier = Modifier.weight(1f),
                                )
                                Button(
                                    onClick = { searchArgs(searchFiles, query, repo)?.let { args -> send(args) { matches = parseSearchResults(it.output) } } },
                                    enabled = !busy && searchArgs(searchFiles, query, repo) != null,
                                ) { Text(stringResource(R.string.code_tab_search)) }
                            }
                        }
                    }
                    items(withUniqueKeys(matches) { "${it.path}_${it.line}_${it.name}" }, key = { it.first }) { (_, hit) ->
                        CodeCard("${hit.path}${hit.line?.let { ":$it" }.orEmpty()}") {
                            hit.name?.let { Text("$it ${hit.kind?.let { k -> "($k)" }.orEmpty()}", style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                TextButton(onClick = {
                                    filePath = hit.path
                                    tab = CodeTab.Read
                                    codeReadArgs(hit.path, repo, hit.line ?: 1)?.let { args ->
                                        send(args) { excerpt = parseCodeRead(it.output) }
                                    }
                                }) { Text(stringResource(R.string.code_tab_read)) }
                                TextButton(onClick = { codeOpenArgs(hit.path, hit.line)?.let { send(it) } }) {
                                    Text(stringResource(R.string.devices_open))
                                }
                            }
                        }
                    }
                }
                CodeTab.Read -> {
                    item {
                        CodeCard(stringResource(R.string.code_tab_read)) {
                            OutlinedTextField(
                                value = filePath,
                                onValueChange = { filePath = it },
                                label = { Text(stringResource(R.string.code_file_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                Button(
                                    onClick = { codeReadArgs(filePath, repo)?.let { args -> send(args) { excerpt = parseCodeRead(it.output) } } },
                                    enabled = !busy && codeReadArgs(filePath, repo) != null,
                                ) { Text(stringResource(R.string.code_tab_read)) }
                                OutlinedButton(onClick = { codeOpenArgs(filePath)?.let { send(it) } }, enabled = !busy && codeOpenArgs(filePath) != null) {
                                    Text(stringResource(R.string.code_open_pc))
                                }
                                OutlinedButton(onClick = { codeEditArgs(filePath)?.let { send(it) } }, enabled = !busy && codeEditArgs(filePath) != null) {
                                    Text(stringResource(R.string.code_edit_pc))
                                }
                            }
                        }
                    }
                    excerpt?.let { ex ->
                        item {
                            val title = if (ex.truncated) R.string.code_excerpt_truncated else R.string.code_excerpt
                            CodeCard(stringResource(title, ex.path, ex.start, ex.lines)) {
                                Text(ex.content, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace))
                            }
                        }
                    }
                }
                CodeTab.Scripts -> {
                    item {
                        CodeCard(stringResource(R.string.code_tab_scripts)) {
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = { send(listOf("scripts")) { scripts = parseScripts(it.output) } }, enabled = !busy) {
                                    Text(stringResource(R.string.refresh))
                                }
                                scriptsRunArgs("setup")?.let { args ->
                                    OutlinedButton(onClick = { send(args) }, enabled = !busy) { Text(stringResource(R.string.code_run_setup)) }
                                }
                                scriptsRunArgs("run")?.let { args ->
                                    OutlinedButton(onClick = { send(args) }, enabled = !busy) { Text(stringResource(R.string.code_run_script)) }
                                }
                            }
                            scripts?.let { s ->
                                s.setup?.let { Text(stringResource(R.string.code_script_setup, it), style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace)) }
                                s.run?.let { Text(stringResource(R.string.code_script_run, it), style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace)) }
                            }
                        }
                    }
                }
                CodeTab.Explain -> {
                    item {
                        CodeCard(stringResource(R.string.code_tab_explain)) {
                            OutlinedTextField(
                                value = explainInput,
                                onValueChange = { explainInput = it },
                                label = { Text(stringResource(R.string.code_explain_hint)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Button(
                                onClick = {
                                    assistExplainArgs(explainInput)?.let { args ->
                                        send(args) { explainAnswer = it.output.toString() }
                                    }
                                },
                                enabled = !busy && assistExplainArgs(explainInput) != null,
                            ) { Text(stringResource(R.string.code_tab_explain)) }
                        }
                    }
                    explainAnswer?.let { answer ->
                        item { CodeCard(stringResource(R.string.code_tab_explain)) { Text(answer, style = MaterialTheme.typography.bodySmall) } }
                    }
                }
            }
            item { Spacer(Modifier.size(64.dp)) }
        }
    }
}

@Composable
private fun CodeCard(title: String, content: @Composable () -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = Palette.raised,
        shape = RoundedCornerShape(14.dp),
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = Palette.text)
            content()
        }
    }
}
