package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Persists bounded mobile task dispatches so their agent progress survives restarts. */
class DispatchStore(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun load(): List<DispatchRecord> = decodeDispatchRecords(prefs.getString(KEY_RECORDS, null))

    fun save(records: List<DispatchRecord>) {
        prefs.edit { putString(KEY_RECORDS, encodeDispatchRecords(records)) }
    }

    fun clear() {
        prefs.edit { remove(KEY_RECORDS) }
    }

    companion object {
        private const val PREFS = "dispatch_tracker"
        private const val KEY_RECORDS = "records"
    }
}

class DispatchHistoryState(
    val records: List<DispatchRecord>,
    val add: (DispatchRecord) -> Unit,
    val clear: () -> Unit,
)

@Composable
fun rememberDispatchHistory(
    context: Context,
    machines: List<MachineTelemetry>,
): DispatchHistoryState {
    val store = remember(context) { DispatchStore(context.applicationContext) }
    val scope = rememberCoroutineScope()
    // One lane for the load and every write, in call order: two quick writes
    // cannot land out of order, and no write runs before the load has read.
    val disk = remember { Dispatchers.IO.limitedParallelism(1) }
    var records by remember { mutableStateOf<List<DispatchRecord>>(emptyList()) }
    var loaded by remember { mutableStateOf(false) }

    LaunchedEffect(store) {
        val stored = withContext(disk) { store.load() }
        // Dispatches made before the load finished were kept in memory only.
        val merged = mergeLoadedRecords(stored, records)
        records = merged
        loaded = true
        if (merged != stored) withContext(disk) { store.save(merged) }
    }

    LaunchedEffect(loaded, machines) {
        if (!loaded || records.isEmpty()) return@LaunchedEffect
        val byOrigin = machines.associate { it.server.origin to it.agents?.agents.orEmpty() }
        val pinned = pinPanes(records, byOrigin)
        if (pinned != records) {
            records = pinned
            withContext(disk) { store.save(pinned) }
        }
    }

    return DispatchHistoryState(
        records = records,
        add = { record ->
            val next = addRecord(records, record)
            records = next
            // Before the load, saving would overwrite the stored history; the load merges it instead.
            if (loaded) scope.launch(disk) { store.save(next) }
        },
        clear = {
            records = emptyList()
            scope.launch(disk) { store.clear() }
        },
    )
}

@Composable
fun DispatchTrackerCard(
    records: List<DispatchRecord>,
    machines: List<MachineTelemetry>,
    onOpenChat: (Server, String) -> Unit,
    onClear: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (records.isEmpty()) return
    val byOrigin = remember(machines) { machines.associateBy { it.server.origin } }
    HudCard(accentEdge = FeatureHue.Tasks.color, modifier = modifier) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.RocketLaunch, null, Modifier.size(16.dp), tint = FeatureHue.Tasks.color)
            Spacer(Modifier.width(8.dp))
            Text(
                stringResource(R.string.dispatch_tracker_title),
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.weight(1f),
            )
            StatusPill("${records.size}", Palette.accent)
            IconButton(onClick = onClear, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.DeleteOutline, stringResource(R.string.dispatch_tracker_clear), Modifier.size(16.dp), tint = Palette.muted)
            }
        }
        Spacer(Modifier.height(8.dp))
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            records.take(5).forEach { record ->
                val machine = byOrigin[record.origin]
                val state = trackState(record, machine?.agents?.agents.orEmpty())
                val tone = when (state) {
                    TrackState.Sent -> Palette.accent
                    TrackState.Running -> Palette.good
                    TrackState.Blocked -> Palette.bad
                    TrackState.Done -> Palette.accent
                    TrackState.Idle -> Palette.muted
                }
                val label = when (state) {
                    TrackState.Sent -> stringResource(R.string.dispatch_state_sent)
                    TrackState.Running -> stringResource(R.string.working)
                    TrackState.Blocked -> stringResource(R.string.blocked)
                    TrackState.Done -> stringResource(R.string.linear_state_done)
                    TrackState.Idle -> stringResource(R.string.group_idle)
                }
                val shape = RoundedCornerShape(10.dp)
                val targetServer = machine?.server
                val targetPane = record.paneId
                val clickable = targetServer != null && targetPane != null
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(shape)
                        .background(Palette.surfaceContainerLow)
                        .border(Hairline, shape)
                        .then(
                            if (targetServer != null && targetPane != null) {
                                Modifier.clickable { onOpenChat(targetServer, targetPane) }
                            } else {
                                Modifier
                            },
                        )
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Dot(tone)
                    Spacer(Modifier.width(8.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            record.title,
                            style = MaterialTheme.typography.bodySmall,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        val meta = listOfNotNull(record.computer, record.runtime).joinToString(" · ")
                        Text(
                            meta,
                            style = MaterialTheme.typography.labelSmall,
                            fontFamily = FontFamily.Monospace,
                            color = Palette.muted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Spacer(Modifier.width(6.dp))
                    StatusPill(label, tone)
                    if (clickable) {
                        Spacer(Modifier.width(6.dp))
                        Icon(Icons.Rounded.Forum, stringResource(R.string.tab_chat), Modifier.size(15.dp), tint = FeatureHue.Chat.color)
                    }
                }
            }
        }
    }
}
