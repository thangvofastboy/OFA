package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

internal const val MAX_REMOTE_LOG_LINES = 200

internal fun updateArgs(action: String): List<String>? =
    when (action.trim().lowercase()) {
        "status", "check", "install" -> listOf("update", action.trim().lowercase())
        else -> null
    }

internal fun logsArgs(lines: Int = 50): List<String> =
    listOf("logs", "--lines", lines.coerceIn(1, MAX_REMOTE_LOG_LINES).toString())

internal fun dbListArgs(): List<String> = listOf("db", "list")
internal fun discordStatusArgs(): List<String> = listOf("discord", "status")

internal fun guardStatusArgs(repo: String): List<String>? {
    val clean = repo.trim()
    if (clean.isEmpty() || clean.any { it.isISOControl() }) return null
    return listOf("guard", "status", "--repo", clean)
}

data class UpdateStatusView(val state: String, val latest: String?, val detail: String?)

internal fun parseUpdateStatus(json: JSONObject): UpdateStatusView = UpdateStatusView(
    state = json.optString("state", "unknown"),
    latest = json.optString("latest").takeIf { it.isNotBlank() && it != "null" },
    detail = json.optString("detail").takeIf { it.isNotBlank() && it != "null" },
)

internal fun parseRedactedLogs(json: JSONObject): List<String> = buildList {
    val arr = json.optJSONArray("lines") ?: return@buildList
    for (i in 0 until arr.length()) {
        arr.optString(i).takeIf { it.isNotEmpty() }?.let(this::add)
    }
}

/** Updates (status/check/PC-confirmed install) and redacted secret-gated logs inside `PcControlScreen`. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PcUpdatesAndLogsSection(
    api: Api,
    secret: String?,
    say: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var update by remember { mutableStateOf<UpdateStatusView?>(null) }
    var logs by remember { mutableStateOf<List<String>>(emptyList()) }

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

    HudCard {
        Text(stringResource(R.string.app_relay_updates_logs), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(8.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            updateArgs("status")?.let { args ->
                OutlinedButton(onClick = { send(args) { update = parseUpdateStatus(it.output) } }, enabled = !busy) {
                    Text(stringResource(R.string.app_relay_update_status))
                }
            }
            updateArgs("check")?.let { args ->
                OutlinedButton(onClick = { send(args) { update = parseUpdateStatus(it.output) } }, enabled = !busy) {
                    Text(stringResource(R.string.app_relay_update_check))
                }
            }
            updateArgs("install")?.let { args ->
                Button(onClick = { send(args) }, enabled = !busy) {
                    Text(stringResource(R.string.app_relay_update_install))
                }
            }
            OutlinedButton(onClick = { send(logsArgs(50)) { logs = parseRedactedLogs(it.output) } }, enabled = !busy) {
                Text(stringResource(R.string.app_relay_logs))
            }
        }
        update?.let { u ->
            Spacer(Modifier.height(6.dp))
            Text(
                listOfNotNull(u.state, u.latest, u.detail).joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.muted,
            )
        }
        if (logs.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                logs.takeLast(20).forEach { line ->
                    Text(line, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace), color = Palette.text)
                }
            }
        }
    }
}
