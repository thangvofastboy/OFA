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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

private const val MAX_SERVICE_NAME = 253
private const val MAX_REPLICAS = 100

private fun cleanKubeName(input: String): String? {
    val trimmed = input.trim()
    if (trimmed.isEmpty() || trimmed.length > MAX_SERVICE_NAME) return null
    val edge = { c: Char -> c in 'a'..'z' || c in '0'..'9' }
    if (!edge(trimmed.first()) || !edge(trimmed.last())) return null
    if (!trimmed.all { it in 'a'..'z' || it in '0'..'9' || it == '-' || it == '.' }) return null
    return trimmed
}

private fun cleanKubeContext(input: String): String? {
    val trimmed = input.trim()
    if (trimmed.isEmpty() || trimmed.length > MAX_SERVICE_NAME) return null
    if (trimmed.startsWith('-') || trimmed.any { it.isISOControl() || it.isWhitespace() }) return null
    return trimmed
}

private fun cleanArgoName(input: String): String? {
    val trimmed = input.trim()
    if (trimmed.isEmpty() || trimmed.length > MAX_SERVICE_NAME || trimmed.startsWith('-')) return null
    if (!trimmed.all { (it.isLetterOrDigit() && it.code < 128) || it == '-' || it == '.' || it == '_' }) return null
    return trimmed
}

internal fun k8sPodsArgs(context: String?, namespace: String): List<String>? {
    val ns = cleanKubeName(namespace) ?: return null
    val ctx = context?.takeIf { it.isNotBlank() }?.let { cleanKubeContext(it) ?: return null }
    return buildList {
        add("k8s")
        add("pods")
        if (ctx != null) {
            add("--context")
            add(ctx)
        }
        add("--namespace")
        add(ns)
    }
}

internal fun k8sScaleArgs(context: String, namespace: String, deployment: String, replicas: Int): List<String>? {
    val ctx = cleanKubeContext(context) ?: return null
    val ns = cleanKubeName(namespace) ?: return null
    val dep = cleanKubeName(deployment) ?: return null
    if (replicas !in 0..MAX_REPLICAS) return null
    return listOf("k8s", "scale", "--context", ctx, "--namespace", ns, "--deployment", dep, "--replicas", replicas.toString())
}

internal fun k8sRestartArgs(context: String, namespace: String, deployment: String): List<String>? {
    val ctx = cleanKubeContext(context) ?: return null
    val ns = cleanKubeName(namespace) ?: return null
    val dep = cleanKubeName(deployment) ?: return null
    return listOf("k8s", "restart", "--context", ctx, "--namespace", ns, "--deployment", dep)
}

internal fun argoSyncArgs(app: String): List<String>? =
    cleanArgoName(app)?.let { listOf("argocd", "sync", it) }

internal fun argoRollbackArgs(app: String, revision: Long? = null): List<String>? {
    val name = cleanArgoName(app) ?: return null
    if (revision != null && revision <= 0L) return null
    return buildList {
        add("argocd")
        add("rollback")
        add(name)
        if (revision != null) {
            add("--revision")
            add(revision.toString())
        }
    }
}

internal fun skillToggleArgs(name: String, enable: Boolean): List<String>? {
    val clean = name.trim()
    if (clean.isEmpty() || clean.startsWith('-') || clean.any { it.isISOControl() }) return null
    return listOf("skills", if (enable) "enable" else "disable", clean)
}

data class K8sPodRow(val name: String, val status: String, val ready: Int, val containers: Int, val restarts: Int)
data class ArgoAppRow(val name: String, val project: String, val namespace: String, val revision: String, val sync: String, val health: String)
data class GrafanaAlertRow(val name: String, val summary: String, val state: String)
data class GrafanaDashboardRow(val title: String, val url: String)
data class SkillRow(val category: String, val name: String, val on: Boolean)

internal fun parseK8sContexts(json: JSONObject): Pair<String?, List<String>> {
    val current = json.optString("current").takeIf { it.isNotBlank() && it != "null" }
    val arr = json.optJSONArray("contexts")
    val list = buildList {
        if (arr != null) for (i in 0 until arr.length()) arr.optString(i).takeIf { it.isNotBlank() }?.let(this::add)
    }
    return current to list
}

internal fun parseK8sPods(json: JSONObject): List<K8sPodRow> = buildList {
    val arr = json.optJSONArray("pods") ?: return@buildList
    for (i in 0 until arr.length()) {
        val obj = arr.optJSONObject(i) ?: continue
        val name = obj.optString("name").takeIf { it.isNotBlank() } ?: continue
        add(K8sPodRow(name, obj.optString("status"), obj.optInt("ready"), obj.optInt("containers"), obj.optInt("restarts")))
    }
}

internal fun parseArgoApps(json: JSONObject): List<ArgoAppRow> = buildList {
    val arr = json.optJSONArray("apps") ?: return@buildList
    for (i in 0 until arr.length()) {
        val obj = arr.optJSONObject(i) ?: continue
        val name = obj.optString("name").takeIf { it.isNotBlank() } ?: continue
        add(
            ArgoAppRow(
                name = name,
                project = obj.optString("project"),
                namespace = obj.optString("namespace"),
                revision = obj.optString("revision"),
                sync = obj.optString("sync"),
                health = obj.optString("health"),
            ),
        )
    }
}

internal fun parseGrafanaAlerts(json: JSONObject): List<GrafanaAlertRow> = buildList {
    val arr = json.optJSONArray("alerts") ?: return@buildList
    for (i in 0 until arr.length()) {
        val obj = arr.optJSONObject(i) ?: continue
        add(GrafanaAlertRow(obj.optString("name"), obj.optString("summary"), obj.optString("state")))
    }
}

internal fun parseGrafanaDashboards(json: JSONObject): List<GrafanaDashboardRow> = buildList {
    val arr = json.optJSONArray("dashboards") ?: return@buildList
    for (i in 0 until arr.length()) {
        val obj = arr.optJSONObject(i) ?: continue
        add(GrafanaDashboardRow(obj.optString("title"), obj.optString("url")))
    }
}

internal fun parseSkills(list: JSONArray): List<SkillRow> = buildList {
    for (i in 0 until list.length()) {
        val obj = list.optJSONObject(i) ?: continue
        val name = obj.optString("name").takeIf { it.isNotBlank() } ?: continue
        add(SkillRow(obj.optString("category"), name, obj.optBoolean("on", false)))
    }
}

private enum class ServicesTab { K8s, Argo, Grafana, Skills }

/** Kubernetes, Argo CD (mutations via remote confirm), Grafana (read-only), and bundled Skills. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ServicesScreen(
    api: Api,
    secret: String?,
    say: (String) -> Unit,
    onClose: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable { mutableStateOf(ServicesTab.K8s) }
    var refreshTick by remember { mutableIntStateOf(0) }
    var busy by remember { mutableStateOf(false) }
    var confirmStep by remember { mutableStateOf<ConfirmStep>(ConfirmStep.Idle) }

    var contexts by remember { mutableStateOf<List<String>>(emptyList()) }
    var contextInput by rememberSaveable { mutableStateOf("") }
    var namespaceInput by rememberSaveable { mutableStateOf("default") }
    var deploymentInput by rememberSaveable { mutableStateOf("") }
    var replicasInput by rememberSaveable { mutableStateOf("1") }
    var pods by remember { mutableStateOf<List<K8sPodRow>>(emptyList()) }

    var argoApps by remember { mutableStateOf<List<ArgoAppRow>>(emptyList()) }
    var alerts by remember { mutableStateOf<List<GrafanaAlertRow>>(emptyList()) }
    var dashboards by remember { mutableStateOf<List<GrafanaDashboardRow>>(emptyList()) }
    var dashQuery by rememberSaveable { mutableStateOf("") }
    var skills by remember { mutableStateOf<List<SkillRow>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var loadNote by remember { mutableStateOf<String?>(null) }
    val startedText = stringResource(R.string.services_mutation_started)

    fun runConfirm(words: List<String>, ticket: String? = null) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val reply = runControl(api, words, secret, ticket)
                if (reply is Relayed.Started) {
                    confirmStep = ConfirmStep.Idle
                    say(startedText)
                    refreshTick++
                } else {
                    val (next, note) = nextConfirmStep(words, reply)
                    confirmStep = next
                    note?.let(say)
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

    fun runSimple(words: List<String>, onDone: (Relayed.Ran) -> Unit = {}) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                when (val reply = runControl(api, words, secret)) {
                    is Relayed.Ran -> onDone(reply)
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

    LaunchedEffect(tab, refreshTick) {
        loading = true
        loadNote = null
        suspend fun load(words: List<String>): Relayed.Ran? {
            val reply = runControl(api, words, secret)
            if (reply !is Relayed.Ran) relayedNote(reply)?.let { loadNote = it }
            return reply as? Relayed.Ran
        }
        try {
            when (tab) {
                ServicesTab.K8s -> {
                    val c = load(listOf("k8s", "contexts"))
                    if (c != null) {
                        val (current, list) = parseK8sContexts(c.output)
                        contexts = list
                        if (contextInput.isBlank() && current != null) contextInput = current
                    }
                    k8sPodsArgs(contextInput.ifBlank { null }, namespaceInput)?.let { args ->
                        val p = load(args)
                        if (p != null) pods = parseK8sPods(p.output)
                    }
                }
                ServicesTab.Argo -> {
                    val a = load(listOf("argocd", "apps"))
                    if (a != null) argoApps = parseArgoApps(a.output)
                }
                ServicesTab.Grafana -> {
                    val a = load(listOf("grafana", "alerts"))
                    if (a != null) alerts = parseGrafanaAlerts(a.output)
                    val dArgs = if (dashQuery.isBlank()) listOf("grafana", "dashboards") else listOf("grafana", "dashboards", dashQuery.trim())
                    val d = load(dArgs)
                    if (d != null) dashboards = parseGrafanaDashboards(d.output)
                }
                ServicesTab.Skills -> {
                    val s = load(listOf("skills", "list"))
                    if (s != null) s.list?.let { skills = parseSkills(it) }
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            loadNote = error.message
            error.message?.let(say)
        } finally {
            loading = false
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
                stringResource(R.string.services_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = { refreshTick++ }) {
                Icon(Icons.Rounded.Refresh, stringResource(R.string.refresh))
            }
        }

        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf(
                ServicesTab.K8s to R.string.services_tab_k8s,
                ServicesTab.Argo to R.string.services_tab_argocd,
                ServicesTab.Grafana to R.string.services_tab_grafana,
                ServicesTab.Skills to R.string.services_tab_skills,
            ).forEach { (item, label) ->
                GlassChip(stringResource(label), { tab = item }, selected = tab == item)
            }
        }

        LoadStatus(loading, loadNote)

        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (tab) {
                ServicesTab.K8s -> {
                    item {
                        ServicesCard(stringResource(R.string.services_tab_k8s)) {
                            if (contexts.isNotEmpty()) {
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    contexts.take(6).forEach { ctx ->
                                        GlassChip(ctx, { contextInput = ctx; refreshTick++ }, selected = contextInput == ctx)
                                    }
                                }
                            }
                            OutlinedTextField(
                                value = contextInput,
                                onValueChange = { contextInput = it },
                                label = { Text(stringResource(R.string.services_k8s_context)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                value = namespaceInput,
                                onValueChange = { namespaceInput = it },
                                label = { Text(stringResource(R.string.services_k8s_namespace)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                value = deploymentInput,
                                onValueChange = { deploymentInput = it },
                                label = { Text(stringResource(R.string.services_k8s_deployment)) },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                value = replicasInput,
                                onValueChange = { replicasInput = it.filter(Char::isDigit).take(3) },
                                label = { Text(stringResource(R.string.services_k8s_replicas)) },
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                                modifier = Modifier.fillMaxWidth(),
                            )
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                val replicas = replicasInput.toIntOrNull()
                                val scaleArgs = if (replicas != null) k8sScaleArgs(contextInput, namespaceInput, deploymentInput, replicas) else null
                                val restartArgs = k8sRestartArgs(contextInput, namespaceInput, deploymentInput)
                                Button(onClick = { scaleArgs?.let(::runConfirm) }, enabled = !busy && scaleArgs != null) {
                                    Text(stringResource(R.string.services_scale))
                                }
                                OutlinedButton(
                                    onClick = { restartArgs?.let(::runConfirm) },
                                    enabled = !busy && restartArgs != null,
                                    colors = ButtonDefaults.outlinedButtonColors(contentColor = Palette.bad),
                                ) { Text(stringResource(R.string.services_restart)) }
                            }
                        }
                    }
                    if (pods.isEmpty()) {
                        item { ServicesCard(stringResource(R.string.services_k8s_pods)) { Text(emptyListText(loading), color = Palette.muted) } }
                    } else {
                        items(withUniqueKeys(pods) { it.name }, key = { it.first }) { (_, pod) ->
                            ServicesCard(pod.name) {
                                Text(
                                    "${pod.status} · ${pod.ready}/${pod.containers} · ${stringResource(R.string.services_pod_restarts, pod.restarts)}",
                                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                                    color = Palette.muted,
                                )
                            }
                        }
                    }
                }
                ServicesTab.Argo -> {
                    if (argoApps.isEmpty()) {
                        item { ServicesCard(stringResource(R.string.services_tab_argocd)) { Text(emptyListText(loading), color = Palette.muted) } }
                    } else {
                        items(withUniqueKeys(argoApps) { it.name }, key = { it.first }) { (_, app) ->
                            ServicesCard(app.name) {
                                Text("${app.sync} · ${app.health} · ${app.namespace} (${app.revision})", style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Button(onClick = { argoSyncArgs(app.name)?.let(::runConfirm) }, enabled = !busy) {
                                        Text(stringResource(R.string.services_sync))
                                    }
                                    OutlinedButton(onClick = { argoRollbackArgs(app.name)?.let(::runConfirm) }, enabled = !busy) {
                                        Text(stringResource(R.string.services_rollback))
                                    }
                                }
                            }
                        }
                    }
                }
                ServicesTab.Grafana -> {
                    item {
                        ServicesCard(stringResource(R.string.services_grafana_dashboards)) {
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                                OutlinedTextField(
                                    value = dashQuery,
                                    onValueChange = { dashQuery = it },
                                    label = { Text(stringResource(R.string.services_grafana_search)) },
                                    singleLine = true,
                                    modifier = Modifier.weight(1f),
                                )
                                Button(onClick = { refreshTick++ }, enabled = !busy) {
                                    Text(stringResource(R.string.refresh))
                                }
                            }
                        }
                    }
                    items(withUniqueKeys(alerts) { "a_${it.name}_${it.state}" }, key = { it.first }) { (_, alert) ->
                        ServicesCard("[${alert.state}] ${alert.name}") {
                            if (alert.summary.isNotBlank()) Text(alert.summary, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                        }
                    }
                    items(withUniqueKeys(dashboards) { "d_${it.url}" }, key = { it.first }) { (_, dash) ->
                        ServicesCard(dash.title) {
                            Text(dash.url, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace), color = Palette.muted)
                        }
                    }
                }
                ServicesTab.Skills -> {
                    if (skills.isEmpty()) {
                        item { ServicesCard(stringResource(R.string.services_tab_skills)) { Text(emptyListText(loading), color = Palette.muted) } }
                    } else {
                        items(withUniqueKeys(skills) { it.name }, key = { it.first }) { (_, skill) ->
                            ServicesCard(skill.name) {
                                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                    Text("${skill.category} · ${stringResource(if (skill.on) R.string.services_skill_on else R.string.services_skill_off)}", modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                                    TextButton(
                                        onClick = {
                                            skillToggleArgs(skill.name, !skill.on)?.let { args ->
                                                runSimple(args) { refreshTick++ }
                                            }
                                        },
                                        enabled = !busy,
                                    ) { Text(stringResource(if (skill.on) R.string.services_disable else R.string.services_enable)) }
                                }
                            }
                        }
                    }
                }
            }
            item { Spacer(Modifier.size(64.dp)) }
        }
    }

    RemoteConfirmDialog(
        step = confirmStep,
        busy = busy,
        onConfirm = { ask -> runConfirm(ask.words, ask.confirm.ticket) },
        onReask = { reask -> runConfirm(reask.words) },
        onDismiss = { confirmStep = ConfirmStep.Idle },
    )
}

@Composable
private fun ServicesCard(title: String, content: @Composable () -> Unit) {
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
