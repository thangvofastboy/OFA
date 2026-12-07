package io.github.thangvofastboy.ofa.remote

import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val CLEANUP_POLL_MS = 1_000L

/**
 * The computer's Clean up, picked and confirmed here. Opens the computer's drawer once, then reads
 * it, polling only while it scans, counts down or removes. Nothing is removed without the confirm
 * dialog, and the phone's own unlock when the app lock is on.
 */
@Composable
fun CleanupScreen(api: Api, secret: MutableState<String?>, computer: String, say: (String?) -> Unit, close: () -> Unit) {
    val messages = Messages.current()
    val activity = LocalActivity.current as FragmentActivity
    val scope = rememberCoroutineScope()
    var view by remember { mutableStateOf<CleanupView?>(null) }
    var refusal by remember { mutableStateOf<CleanupRefusal?>(null) }
    var detail by remember { mutableStateOf<String?>(null) }
    var sent by remember { mutableStateOf<CleanupSent?>(null) }
    var opened by remember { mutableStateOf(false) }
    var reloads by remember { mutableIntStateOf(0) }
    var loading by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var confirming by remember { mutableStateOf(false) }
    val changed = stringResource(R.string.cleanup_changed)
    val lockTitle = stringResource(R.string.cleanup_lock_title)

    fun fail(error: Exception) {
        val why = cleanupRefusal(error)
        if (why == CleanupRefusal.Changed) {
            say(changed)
            reloads += 1
            return
        }
        // A wrong key is forgotten, so typing it again retries, as the terminal does.
        if (why == CleanupRefusal.NeedsSecret) secret.value = null
        refusal = why
        detail = messages.describe(error)
    }

    LaunchedEffect(api, secret.value, reloads) {
        refusal = null
        loading = true
        try {
            while (true) {
                var next = api.cleanup(secret.value)
                if (!opened && cleanupStage(next, sent) == CleanupStage.Closed) {
                    try {
                        api.cleanupOpen(secret.value)
                    } catch (error: ApiError) {
                        // Asked a moment ago: the drawer is already on its way.
                        if (error.status != 429) throw error
                    }
                    opened = true
                    next = api.cleanup(secret.value)
                }
                view = next
                loading = false
                // After a run the drawer rescans while the report's free space is still being read.
                if (!cleanupStage(next, sent).polls && next.phase != CleanupPhase.Scanning) break
                delay(CLEANUP_POLL_MS)
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            fail(error)
        } finally {
            loading = false
        }
    }

    fun remove(scan: CleanupScan, ids: List<Long>, before: CleanupReport?) {
        busy = true
        scope.launch {
            try {
                api.cleanupRemove(scan, ids, secret.value)
                sent = CleanupSent(scan, before)
                reloads += 1
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                fail(error)
            } finally {
                busy = false
            }
        }
    }

    val tooLate = stringResource(R.string.cleanup_nothing_pending)
    fun cancel(scan: CleanupScan) {
        busy = true
        scope.launch {
            try {
                api.cleanupCancel(scan, secret.value)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                // Said, not kept: the reload below would clear a kept refusal before it shows.
                if (cleanupRefusal(error) == CleanupRefusal.NothingPending) say(tooLate) else say(messages.describe(error))
            } finally {
                busy = false
                reloads += 1
            }
        }
    }

    fun again() {
        sent = null
        reloads += 1
    }

    BackHandler(onBack = close)
    val current = view
    val stage = current?.let { cleanupStage(it, sent) }
    var ticks by remember(current?.scan) { mutableStateOf(CleanupTicks.defaults(current?.lines.orEmpty())) }
    val picked = current?.let { ticks.selected(it.lines) }.orEmpty()

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 12.dp, top = 12.dp, end = 12.dp, bottom = 16.dp + bottomClearance()),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        item(key = "head") {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.cleanup_title), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                GlassIconButton(Icons.Rounded.Refresh, stringResource(R.string.refresh), { reloads += 1 }, size = 36.dp)
                Spacer(Modifier.size(8.dp))
                GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
            }
            if (loading || busy) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 8.dp))
        }
        val why = refusal
        when {
            why == CleanupRefusal.NeedsSecret -> item(key = "secret") { SecretForm { secret.value = it } }
            why != null -> item(key = "refused") {
                Note(refusalText(why, detail))
                TextButton(onClick = { reloads += 1 }) { Text(stringResource(R.string.fleet_retry)) }
            }
            current == null || stage == null -> Unit
            else -> stageItems(stage, current, ticks, busy, toggle = { ticks = ticks.toggle(it) }, cancel = { cancel(sent?.scan ?: it) }, again = ::again, reopen = {
                opened = false
                reloads += 1
            })
        }
        if (stage == CleanupStage.Review && refusal == null) {
            item(key = "go") {
                val total = cleanupTotal(picked)
                Button(
                    onClick = { confirming = true },
                    enabled = picked.isNotEmpty() && !busy,
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)),
                    modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                ) {
                    Text(pluralStringResource(R.plurals.cleanup_remove, picked.size, picked.size, sizeText(total)))
                }
            }
        }
    }

    val scan = current?.scan
    if (confirming && current != null && scan != null) {
        val total = cleanupTotal(picked)
        val groups = picked.map { it.group }.distinct()
        AlertDialog(
            onDismissRequest = { confirming = false },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.cleanup_confirm_title)) },
            text = {
                Text(
                    pluralStringResource(R.plurals.cleanup_confirm_count, picked.size, picked.size, sizeText(total)) + "\n" +
                        groups.map { groupLabel(it) }.joinToString(", ") + "\n\n" +
                        stringResource(R.string.cleanup_confirm_body, computer),
                )
            },
            dismissButton = { TextButton(onClick = { confirming = false }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(
                    onClick = {
                        confirming = false
                        val ids = picked.map { it.id }
                        val before = current.report
                        confirmWithLock(activity, lockTitle) { remove(scan, ids, before) }
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)),
                ) { Text(stringResource(R.string.cleanup_confirm)) }
            },
        )
    }
}

private fun LazyListScope.stageItems(
    stage: CleanupStage,
    view: CleanupView,
    ticks: CleanupTicks,
    busy: Boolean,
    toggle: (CleanupLine) -> Unit,
    cancel: (CleanupScan) -> Unit,
    again: () -> Unit,
    reopen: () -> Unit,
) {
    when (stage) {
        CleanupStage.Off -> item(key = "off") { Note(stringResource(R.string.cleanup_phone_off)) }
        CleanupStage.Outdated -> item(key = "outdated") { Note(stringResource(R.string.cleanup_phone_outdated)) }
        CleanupStage.Closed -> item(key = "closed") {
            Note(stringResource(R.string.cleanup_closed))
            TextButton(onClick = reopen) { Text(stringResource(R.string.cleanup_reopen)) }
        }
        CleanupStage.Scanning -> item(key = "scanning") { Note(stringResource(R.string.cleanup_scanning)) }
        // No rescan button: an open drawer ignores /open, so only the computer can scan again.
        is CleanupStage.Failed -> item(key = "failed") { Note(stage.message ?: stringResource(R.string.cleanup_scan_failed)) }
        is CleanupStage.Starting -> item(key = "starting") {
            Note(stringResource(R.string.cleanup_starting, stage.startsIn))
            view.scan?.let { scan ->
                OutlinedButton(onClick = { cancel(scan) }, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
                    Text(stringResource(R.string.cancel), color = Palette.bad)
                }
            }
        }
        is CleanupStage.Running -> item(key = "running") {
            Note(stringResource(R.string.cleanup_running, stage.done, stage.total))
            if (stage.total > 0) LinearProgressIndicator(progress = { stage.done.toFloat() / stage.total }, Modifier.fillMaxWidth().padding(vertical = 6.dp))
            stage.command?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted, fontFamily = FontFamily.Monospace) }
        }
        is CleanupStage.Report -> reportItems(stage.report, again)
        is CleanupStage.Stopped -> item(key = "stopped") {
            Note(stringResource(R.string.cleanup_stopped) + (stage.refused?.let { "\n${it.message}" } ?: ""))
            TextButton(onClick = again) { Text(stringResource(R.string.cleanup_review_again)) }
        }
        CleanupStage.Review -> reviewItems(view, ticks, toggle)
    }
}

private fun LazyListScope.reviewItems(view: CleanupView, ticks: CleanupTicks, toggle: (CleanupLine) -> Unit) {
    val byGroup = view.lines.groupBy { it.group }
    val groups = byGroup.keys + view.more.keys.filter { it !in byGroup }
    if (groups.isEmpty()) item(key = "empty") { Note(stringResource(R.string.cleanup_nothing)) }
    groups.forEach { group ->
        item(key = "g:$group") {
            Text(groupLabel(group).uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted, modifier = Modifier.padding(top = 8.dp))
        }
        items(byGroup[group].orEmpty(), key = { "l:${it.id}" }) { line -> LineRow(line, line.id in ticks.ticked) { toggle(line) } }
        view.more[group]?.let { more ->
            item(key = "m:$group") {
                Text(pluralStringResource(R.plurals.cleanup_more, more, more), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
            }
        }
    }
}

@Composable
private fun LineRow(line: CleanupLine, ticked: Boolean, toggle: () -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        if (line.phone) {
            Checkbox(ticked, { toggle() })
        } else {
            Icon(Icons.Default.Lock, null, Modifier.padding(12.dp).size(20.dp), tint = Palette.muted)
        }
        Column(Modifier.weight(1f)) {
            Text(line.name, style = MaterialTheme.typography.bodyMedium)
            if (!line.phone) Text(stringResource(R.string.cleanup_computer_only), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        Text(sizeText(line.size), style = MaterialTheme.typography.bodySmall, color = Palette.muted, fontFamily = FontFamily.Monospace)
    }
}

private fun LazyListScope.reportItems(report: CleanupReport, done: () -> Unit) {
    item(key = "r:head") { Note(stringResource(R.string.cleanup_done)) }
    items(report.freed, key = { "r:f:${it.group}" }) { freed ->
        Row(Modifier.fillMaxWidth()) {
            Text(groupLabel(freed.group), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
            Text(sizeText(freed.size), style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
        }
    }
    if (report.skipped.isNotEmpty()) {
        item(key = "r:skipped") {
            Text(stringResource(R.string.cleanup_skipped).uppercase(), style = MaterialTheme.typography.labelSmall, color = Palette.muted, modifier = Modifier.padding(top = 8.dp))
        }
        items(report.skipped) { Text("${it.name}: ${it.reason}", style = MaterialTheme.typography.bodySmall) }
        if (report.moreSkipped > 0) item(key = "r:more") {
            Text(pluralStringResource(R.plurals.cleanup_more, report.moreSkipped, report.moreSkipped), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
    }
    items(report.space, key = { "r:s:${it.mount}" }) { space ->
        val context = LocalContext.current
        Text(
            stringResource(R.string.cleanup_space, space.mount, Formatter.formatShortFileSize(context, space.before), Formatter.formatShortFileSize(context, space.after)),
            style = MaterialTheme.typography.bodySmall,
            color = Palette.muted,
        )
    }
    item(key = "r:done") { TextButton(onClick = done) { Text(stringResource(R.string.cleanup_review_again)) } }
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(vertical = 12.dp))
}

/** A size as the phone shows it; a lower bound reads "≥". */
@Composable
private fun sizeText(size: CleanupSize?): String {
    size ?: return "?"
    val shown = Formatter.formatShortFileSize(LocalContext.current, size.bytes)
    return if (size.exact) shown else "≥ $shown"
}

@Composable
private fun groupLabel(group: String): String = when (group) {
    "app_caches" -> stringResource(R.string.cleanup_group_app_caches)
    "caches" -> stringResource(R.string.cleanup_group_caches)
    "dev_caches" -> stringResource(R.string.cleanup_group_dev_caches)
    "docker" -> stringResource(R.string.cleanup_group_docker)
    "ide_caches" -> stringResource(R.string.cleanup_group_ide_caches)
    "temp_files" -> stringResource(R.string.cleanup_group_temp_files)
    "worktrees" -> stringResource(R.string.cleanup_group_worktrees)
    else -> group.replace('_', ' ').replaceFirstChar { it.uppercase() }
}

@Composable
private fun refusalText(why: CleanupRefusal, detail: String?): String = when (why) {
    CleanupRefusal.Outdated -> stringResource(R.string.needs_update)
    CleanupRefusal.Disabled -> stringResource(R.string.cleanup_phone_off)
    CleanupRefusal.NoSecretSet -> stringResource(R.string.cleanup_no_secret_set)
    CleanupRefusal.NotLocal -> stringResource(R.string.cleanup_refused)
    CleanupRefusal.BadRequest, CleanupRefusal.NotAllowed -> stringResource(R.string.cleanup_not_allowed)
    CleanupRefusal.Changed -> stringResource(R.string.cleanup_changed)
    CleanupRefusal.Busy -> stringResource(R.string.cleanup_busy)
    CleanupRefusal.NothingPending -> stringResource(R.string.cleanup_nothing_pending)
    CleanupRefusal.TooSoon -> stringResource(R.string.cleanup_too_soon)
    CleanupRefusal.NeedsSecret, CleanupRefusal.Failed -> detail ?: stringResource(R.string.cleanup_failed)
}
