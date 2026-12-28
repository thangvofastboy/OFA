package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.time.Instant

private const val CLEANUP_ASK_RESET_MS = 6_000L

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
    var aiBusy by remember { mutableStateOf(false) }
    var aiResult by remember(view?.scan) { mutableStateOf<CleanupAiPick?>(null) }
    var collapsed by remember(view?.scan) { mutableStateOf<Set<String>>(emptySet()) }
    var confirming by remember { mutableStateOf(false) }
    var askState by remember(api) { mutableStateOf(CleanupState.Idle) }
    val autoCalls = remember { AutoCallGate() }
    var autoFollowing by remember { mutableStateOf<AutoFollow?>(null) }
    var autoConfirm by remember { mutableStateOf<Pair<AutoChange, AutoConfirm>?>(null) }
    var junkConfirm by remember { mutableStateOf<Pair<JunkChange, AutoConfirm>?>(null) }
    var junkStarted by remember { mutableStateOf<JunkStarted?>(null) }
    var pickingInterval by remember { mutableStateOf(false) }
    var pickingJunkInterval by remember { mutableStateOf(false) }
    var confirmingRun by remember { mutableStateOf(false) }
    LaunchedEffect(askState) {
        if (askState == CleanupState.Idle || askState == CleanupState.Sending) return@LaunchedEffect
        delay(CLEANUP_ASK_RESET_MS)
        askState = CleanupState.Idle
    }
    val changed = stringResource(R.string.cleanup_changed)
    val lockTitle = stringResource(R.string.cleanup_lock_title)
    val confirmExpired = stringResource(R.string.auto_confirm_expired)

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

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(api, secret.value, reloads, lifecycle) {
        refusal = null
        loading = true
        try {
            // Reads only while the screen is in front; coming back reads once more.
            lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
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
                    autoFollowing = autoFollowing?.let { autoFollow(it, next.auto) }
                    // Once the run shows, its own phase line says what the start line said.
                    if (next.junk?.running != null) junkStarted = null
                    // After a run the drawer rescans while the report's free space is still being read;
                    // an automatic run is followed, more slowly, until it ends.
                    val drawerPolls = cleanupStage(next, sent).polls || next.phase == CleanupPhase.Scanning
                    val autoRuns = next.auto?.running != null || next.junk?.running != null
                    delay(cleanupPollMs(drawerPolls, autoRuns) ?: break)
                }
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
                if (cleanupRefusal(error) == CleanupRefusal.NothingPending) say(tooLate) else say(messages.describe(error))
            } finally {
                busy = false
                reloads += 1
            }
        }
    }

    /**
     * One automatic or junk clean up call; [onConfirm] keeps a first turn-on's confirm for the
     * setting it sent. Nothing is sent again: a 504 may have reached the computer, so the screen
     * reloads instead.
     */
    fun <T> autoCall(onConfirm: ((AutoConfirm) -> Unit)?, call: suspend () -> T, onDone: (T) -> Unit = {}) {
        if (autoCalls.busy) return
        scope.launch {
            when (val outcome = autoCalls.run(call)) {
                null -> Unit
                is AutoOutcome.Done -> {
                    onDone(outcome.value)
                    reloads += 1
                }
                is AutoOutcome.Failed -> when (val after = outcome.after) {
                    AutoAfterError.AskSecret -> secret.value = null
                    is AutoAfterError.Confirm -> if (onConfirm != null) onConfirm(after.ask) else reloads += 1
                    is AutoAfterError.Reload -> {
                        say(autoRefusalRes(after.why)?.let { activity.getString(it) } ?: messages.describe(after.error))
                        reloads += 1
                    }
                }
            }
        }
    }

    fun autoSend(change: AutoChange, confirm: String? = null) =
        autoCall({ autoConfirm = change to it }, { api.cleanupAuto(change, confirm, secret.value) })

    fun junkSend(change: JunkChange, confirm: String? = null) =
        autoCall({ junkConfirm = change to it }, { api.cleanupJunk(change, confirm, secret.value) })

    fun junkRunNow() = autoCall(null, { api.cleanupJunkRun(secret.value) }) { junkStarted = it }

    fun autoRunNow() {
        val since = Instant.now()
        autoCall(null, { api.cleanupAutoRun(secret.value) }) { autoFollowing = AutoFollow(it, since) }
    }

    fun again() {
        sent = null
        reloads += 1
    }

    fun askOnComputer() {
        if (askState == CleanupState.Sending) return
        askState = CleanupState.Sending
        scope.launch {
            askState = try {
                api.cleanupOpen(secret.value)
                cleanupOutcome(null)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                cleanupOutcome(error)
            }
        }
    }

    BackHandler(onBack = close)
    val current = view
    val stage = current?.let { cleanupStage(it, sent) }
    var ticks by remember(current?.scan) { mutableStateOf(CleanupTicks.defaults(current?.lines.orEmpty())) }
    val picked = current?.let { ticks.selected(it.lines) }.orEmpty()
    val aiPickedIds = aiResult?.ids?.toHashSet().orEmpty()

    fun runAiPick() {
        val snapshot = current ?: return
        if (aiBusy) return
        aiBusy = true
        scope.launch {
            try {
                val res = try {
                    api.cleanupAiPick(secret.value)
                } catch (err: ApiError) {
                    if (err.status == 404) smartRulePick(snapshot.lines) else throw err
                }
                ticks = ticks.withIds(res.ids, snapshot.lines)
                aiResult = res
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                fail(error)
            } finally {
                aiBusy = false
            }
        }
    }

    Column(Modifier.fillMaxSize()) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp + LocalReadableGutter.current, vertical = 10.dp),
        ) {
            FeatureIcon(Icons.Rounded.CleaningServices, FeatureHue.Cleanup, null, size = 30.dp)
            Spacer(Modifier.size(8.dp))
            Text(stringResource(R.string.cleanup_title), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
            GlassIconButton(Icons.Rounded.Refresh, stringResource(R.string.refresh), { reloads += 1 }, size = 36.dp)
            Spacer(Modifier.size(8.dp))
            GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
        }
        if (loading || busy) LinearProgressIndicator(Modifier.fillMaxWidth())

        Box(Modifier.weight(1f).fillMaxWidth()) {
            val showStickyBar = stage == CleanupStage.Review && refusal == null && cleanupMayRemove(current)
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = readablePadding(
                    horizontal = 12.dp,
                    top = 4.dp,
                    bottom = (if (showStickyBar) 92.dp else 16.dp) + bottomClearance(),
                ),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                val why = refusal
                val auto = current?.auto
                if (why == null && current?.setting == CleanupSetting.ConfirmOnPhone && auto != null && auto.whole) {
                    item(key = "auto") {
                        AutoCleanupCard(
                            auto = auto,
                            busy = autoCalls.busy,
                            started = autoFollowing?.started,
                            onAfterScan = { autoSend(AutoChange.AfterScan(it)) },
                            onInterval = { pickingInterval = true },
                            onRunNow = { confirmingRun = true },
                            onCancel = { run ->
                                autoCall(null, { api.cleanupAutoCancel(run, secret.value) }) { autoFollowing = null }
                            },
                        )
                    }
                }
                val junk = current?.junk
                if (why == null && current?.setting == CleanupSetting.ConfirmOnPhone && junk != null && junk.whole) {
                    item(key = "junk") {
                        JunkCleanupCard(
                            junk = junk,
                            busy = autoCalls.busy,
                            started = junkStarted,
                            onInterval = { pickingJunkInterval = true },
                            onDockerOff = { junkSend(JunkChange.DockerOff) },
                            onRunNow = { confirmWithLock(activity, lockTitle) { junkRunNow() } },
                            onCancel = { run ->
                                autoCall(null, { api.cleanupAutoCancel(run, secret.value) }) { junkStarted = null }
                            },
                        )
                    }
                }
                when {
                    why == CleanupRefusal.NeedsSecret -> item(key = "secret") { SecretForm { secret.value = it } }
                    why != null -> item(key = "refused") {
                        Note(refusalText(why, detail))
                        TextButton(onClick = { reloads += 1 }) { Text(stringResource(R.string.fleet_retry)) }
                    }
                    current == null || stage == null -> Unit
                    else -> stageItems(
                        stage = stage,
                        view = current,
                        picked = picked,
                        ticks = ticks,
                        aiPickedIds = aiPickedIds,
                        aiBusy = aiBusy,
                        aiResult = aiResult,
                        collapsed = collapsed,
                        busy = busy,
                        askState = askState,
                        onAiPick = ::runAiPick,
                        onClear = {
                            ticks = ticks.clear()
                            aiResult = null
                        },
                        onDefaults = {
                            ticks = CleanupTicks.defaults(current.lines)
                            aiResult = null
                        },
                        onDismissAi = { aiResult = null },
                        onToggleExpand = { grp ->
                            collapsed = if (grp in collapsed) collapsed - grp else collapsed + grp
                        },
                        onToggleGroup = { grp -> ticks = ticks.toggleGroup(grp, current.lines) },
                        toggle = { ticks = ticks.toggle(it) },
                        cancel = { cancel(sent?.scan ?: it) },
                        again = ::again,
                        askOnComputer = ::askOnComputer,
                        reopen = {
                            opened = false
                            reloads += 1
                        },
                    )
                }
            }

            if (showStickyBar) {
                val total = cleanupTotal(picked)
                Row(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(start = 12.dp + LocalReadableGutter.current, end = 12.dp + LocalReadableGutter.current, bottom = 10.dp + bottomClearance())
                        .glass(RoundedCornerShape(16.dp), tint = Palette.raised)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Button(
                        onClick = { confirming = true },
                        enabled = picked.isNotEmpty() && !busy,
                        colors = ButtonDefaults.buttonColors(containerColor = Palette.bad, contentColor = Palette.theme.on(Palette.bad)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(pluralStringResource(R.plurals.cleanup_remove, picked.size, picked.size, sizeText(total)))
                    }
                }
            }
        }
    }

    val everyHours = current?.auto?.everyHours
    if (pickingInterval && everyHours != null) {
        AutoIntervalDialog(
            current = everyHours,
            onPick = { hours ->
                pickingInterval = false
                autoSend(AutoChange.EveryHours(hours))
            },
            onDismiss = { pickingInterval = false },
        )
    }
    autoConfirm?.let { (change, ask) ->
        AutoConfirmDialog(
            confirm = ask,
            onConfirm = {
                autoConfirm = null
                confirmWithLock(activity, lockTitle) { autoSend(change, ask.nonce) }
            },
            onDismiss = { autoConfirm = null },
            onExpired = {
                autoConfirm = null
                say(confirmExpired)
            },
        )
    }
    val everyMinutes = current?.junk?.everyMinutes
    if (pickingJunkInterval && everyMinutes != null) {
        JunkIntervalDialog(
            current = everyMinutes,
            onPick = { minutes ->
                pickingJunkInterval = false
                junkSend(JunkChange.EveryMinutes(minutes))
            },
            onDismiss = { pickingJunkInterval = false },
        )
    }
    junkConfirm?.let { (change, ask) ->
        AutoConfirmDialog(
            confirm = ask,
            onConfirm = {
                junkConfirm = null
                confirmWithLock(activity, lockTitle) { junkSend(change, ask.nonce) }
            },
            onDismiss = { junkConfirm = null },
            onExpired = {
                junkConfirm = null
                say(confirmExpired)
            },
            doesTitle = R.string.junk_confirm_stops,
            neverTitle = R.string.junk_confirm_never,
        )
    }
    val maxGib = current?.auto?.maxGib
    if (confirmingRun && maxGib != null) {
        AutoRunNowDialog(
            maxGib = maxGib,
            onConfirm = {
                confirmingRun = false
                confirmWithLock(activity, lockTitle) { autoRunNow() }
            },
            onDismiss = { confirmingRun = false },
        )
    }

    val scan = current?.scan
    // A rescan of an SSH device while the dialog is open: nothing to confirm here.
    LaunchedEffect(current?.host) { if (!cleanupMayRemove(current)) confirming = false }
    if (confirming && cleanupMayRemove(current) && current != null && scan != null) {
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
    picked: List<CleanupLine>,
    ticks: CleanupTicks,
    aiPickedIds: Set<Long>,
    aiBusy: Boolean,
    aiResult: CleanupAiPick?,
    collapsed: Set<String>,
    busy: Boolean,
    askState: CleanupState,
    onAiPick: () -> Unit,
    onClear: () -> Unit,
    onDefaults: () -> Unit,
    onDismissAi: () -> Unit,
    onToggleExpand: (String) -> Unit,
    onToggleGroup: (String) -> Unit,
    toggle: (CleanupLine) -> Unit,
    cancel: (CleanupScan) -> Unit,
    again: () -> Unit,
    askOnComputer: () -> Unit,
    reopen: () -> Unit,
) {
    when (stage) {
        CleanupStage.Off -> item(key = "off") { Note(stringResource(R.string.cleanup_phone_off)) }
        CleanupStage.AskOnly -> item(key = "ask_only") {
            Note(stringResource(R.string.cleanup_ask_only_note))
            Button(
                onClick = askOnComputer,
                enabled = askState != CleanupState.Sending,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.cleanup_open_on_pc))
            }
            val askMessage = when (askState) {
                CleanupState.Sent -> R.string.cleanup_sent
                CleanupState.Already -> R.string.cleanup_already
                CleanupState.Off -> R.string.cleanup_off
                CleanupState.Refused -> R.string.cleanup_refused
                CleanupState.Missing -> R.string.needs_update
                CleanupState.Failed -> R.string.cleanup_failed
                CleanupState.Idle, CleanupState.Sending -> null
            }
            askMessage?.let {
                Text(
                    stringResource(it),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (askState == CleanupState.Sent || askState == CleanupState.Already) Palette.good else Palette.muted,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        }
        CleanupStage.Outdated -> item(key = "outdated") { Note(stringResource(R.string.cleanup_phone_outdated)) }
        CleanupStage.Closed -> item(key = "closed") {
            Note(stringResource(R.string.cleanup_closed))
            TextButton(onClick = reopen) { Text(stringResource(R.string.cleanup_reopen)) }
        }
        CleanupStage.Scanning -> item(key = "scanning") { ScanningStageCard() }
        is CleanupStage.Failed -> item(key = "failed") { Note(stage.message ?: stringResource(R.string.cleanup_scan_failed)) }
        is CleanupStage.Starting -> item(key = "starting") {
            StartingCountdownCard(stage.startsIn, busy) {
                view.scan?.let { cancel(it) }
            }
        }
        is CleanupStage.Running -> item(key = "running") {
            RunningProgressCard(stage.done, stage.total, stage.command)
        }
        is CleanupStage.Report -> item(key = "report") { CleanupReportCards(stage.report, again) }
        is CleanupStage.Stopped -> item(key = "stopped") {
            Note(stringResource(R.string.cleanup_stopped) + (stage.refused?.let { "\n${it.message}" } ?: ""))
            TextButton(onClick = again) { Text(stringResource(R.string.cleanup_review_again)) }
        }
        CleanupStage.Review -> reviewItems(
            view = view,
            picked = picked,
            ticks = ticks,
            aiPickedIds = aiPickedIds,
            aiBusy = aiBusy,
            aiResult = aiResult,
            collapsed = collapsed,
            onAiPick = onAiPick,
            onClear = onClear,
            onDefaults = onDefaults,
            onDismissAi = onDismissAi,
            onToggleExpand = onToggleExpand,
            onToggleGroup = onToggleGroup,
            toggle = toggle,
        )
    }
}

private fun LazyListScope.reviewItems(
    view: CleanupView,
    picked: List<CleanupLine>,
    ticks: CleanupTicks,
    aiPickedIds: Set<Long>,
    aiBusy: Boolean,
    aiResult: CleanupAiPick?,
    collapsed: Set<String>,
    onAiPick: () -> Unit,
    onClear: () -> Unit,
    onDefaults: () -> Unit,
    onDismissAi: () -> Unit,
    onToggleExpand: (String) -> Unit,
    onToggleGroup: (String) -> Unit,
    toggle: (CleanupLine) -> Unit,
) {
    val byGroup = view.lines.groupBy { it.group }
    val groups = byGroup.keys + view.more.keys.filter { it !in byGroup }
    val host = view.host
    val mayRemove = cleanupMayRemove(view)
    // An SSH device's scan is only read here: no ticks, AI pick or removal.
    if (host != null) item(key = "device") { Note(stringResource(R.string.cleanup_on_device, host)) }
    if (groups.isEmpty()) {
        item(key = "empty") { Note(stringResource(R.string.cleanup_nothing)) }
        return
    }
    if (mayRemove) item(key = "hero") {
        CleanupHeroCard(
            view = view,
            picked = picked,
            aiBusy = aiBusy,
            aiResult = aiResult,
            onAiPick = onAiPick,
            onClear = onClear,
            onDefaults = onDefaults,
            onDismissAi = onDismissAi,
        )
    }
    groups.forEach { group ->
        item(key = "card:$group") {
            CleanupGroupCard(
                group = group,
                lines = byGroup[group].orEmpty(),
                moreCount = view.more[group] ?: 0,
                ticks = if (mayRemove) ticks else CleanupTicks(emptySet()),
                aiPickedIds = aiPickedIds,
                expanded = group !in collapsed,
                onToggleExpand = { onToggleExpand(group) },
                onToggleGroup = { if (mayRemove) onToggleGroup(group) },
                onToggleLine = { if (mayRemove) toggle(it) },
            )
        }
    }
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(vertical = 12.dp))
}

@Composable
private fun refusalText(why: CleanupRefusal, detail: String?): String = when (why) {
    CleanupRefusal.Outdated -> stringResource(R.string.needs_update)
    CleanupRefusal.Disabled -> stringResource(R.string.cleanup_phone_off)
    CleanupRefusal.NoSecretSet -> stringResource(R.string.cleanup_no_secret_set)
    CleanupRefusal.NotLocal -> stringResource(R.string.cleanup_refused)
    CleanupRefusal.SshDevice -> stringResource(R.string.cleanup_ssh_device_refused)
    CleanupRefusal.BadRequest, CleanupRefusal.NotAllowed -> stringResource(R.string.cleanup_not_allowed)
    CleanupRefusal.Changed -> stringResource(R.string.cleanup_changed)
    CleanupRefusal.Busy -> stringResource(R.string.cleanup_busy)
    CleanupRefusal.NothingPending -> stringResource(R.string.cleanup_nothing_pending)
    CleanupRefusal.TooSoon -> stringResource(R.string.cleanup_too_soon)
    CleanupRefusal.NeedsSecret, CleanupRefusal.Failed -> detail ?: stringResource(R.string.cleanup_failed)
}
