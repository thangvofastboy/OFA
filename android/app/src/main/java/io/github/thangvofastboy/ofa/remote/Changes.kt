package io.github.thangvofastboy.ofa.remote

import androidx.compose.material3.TextButton
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException

/**
 * What the agent changed in the focused workspace and has not committed:
 * each file with its added and removed lines, opened to read its diff.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChangesScreen(api: Api, secret: String?, say: (String?) -> Unit, close: () -> Unit) {
    val messages = Messages.current()
    var changes by remember { mutableStateOf<Changes?>(null) }
    var loading by remember { mutableStateOf(true) }
    var reloads by remember { mutableIntStateOf(0) }
    var open by rememberSaveable { mutableStateOf(setOf<String>()) }

    LaunchedEffect(api, reloads) {
        loading = true
        try {
            changes = api.changes(secret)
        } catch (failure: CancellationException) {
            throw failure
        } catch (failure: Exception) {
            say(messages.describe(failure))
        } finally {
            loading = false
        }
    }

    BackHandler(onBack = close)
    val current = changes
    PullToRefreshBox(
        isRefreshing = loading,
        onRefresh = { reloads += 1 },
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 12.dp, top = 12.dp, end = 12.dp, bottom = 16.dp + bottomClearance()),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            item(key = "head") {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(stringResource(R.string.changes), style = MaterialTheme.typography.titleMedium)
                        if (current != null) {
                            val files = current.files.size + current.more
                            Text(
                                pluralStringResource(
                                    R.plurals.changes_summary, files,
                                    current.branch, files, current.files.sumOf { it.added ?: 0 }, current.files.sumOf { it.removed ?: 0 },
                                ),
                                style = MaterialTheme.typography.bodySmall,
                                color = Palette.muted,
                                fontFamily = FontFamily.Monospace,
                            )
                        }
                    }
                    GlassIconButton(Icons.Rounded.Refresh, stringResource(R.string.refresh), { reloads += 1 }, size = 36.dp)
                    Spacer(Modifier.size(8.dp))
                    GlassIconButton(Icons.Rounded.Close, stringResource(R.string.close), close, size = 36.dp)
                }
                if (loading) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 8.dp))
            }
            if (current != null && current.files.isEmpty()) {
                item(key = "empty") {
                    Text(
                        stringResource(R.string.changes_none),
                        color = Palette.muted,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(vertical = 24.dp),
                    )
                }
            }
            current?.files?.forEach { file ->
                val expanded = file.path in open
                item(key = "f:${file.path}") {
                    FileRow(file, expanded) { open = if (expanded) open - file.path else open + file.path }
                }
                if (expanded) {
                    val lines = file.lines
                    if (lines == null) {
                        item(key = "n:${file.path}") {
                            Text(
                                stringResource(R.string.changes_not_shown),
                                color = Palette.muted,
                                style = MaterialTheme.typography.bodySmall,
                                modifier = Modifier.padding(start = 12.dp, bottom = 6.dp),
                            )
                        }
                    } else {
                        item(key = "d:${file.path}") { DiffBlock(lines) }
                    }
                }
            }
            if (current != null && current.more > 0) {
                item(key = "more") {
                    Text(
                        pluralStringResource(R.plurals.changes_more, current.more, current.more),
                        color = Palette.muted,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(8.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun FileRow(file: ChangedFile, expanded: Boolean, toggle: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .glass(MaterialTheme.shapes.small, Palette.surfaceContainerLow, 1.dp)
            .clickable(onClick = toggle)
            .padding(horizontal = 10.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val tint = when (file.status) {
            "A" -> Palette.good
            "D" -> Palette.bad
            "R" -> Palette.warn
            else -> Palette.accent
        }
        Text(
            file.status,
            color = tint,
            fontWeight = FontWeight.Bold,
            fontFamily = FontFamily.Monospace,
            modifier = Modifier.background(tint.copy(alpha = 0.15f), MaterialTheme.shapes.extraSmall).padding(horizontal = 6.dp),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            // A rename shows where the file came from.
            file.oldPath?.takeIf { it != file.path }?.let { "$it → ${file.path}" } ?: file.path,
            fontFamily = FontFamily.Monospace,
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
            overflow = TextOverflow.StartEllipsis,
            modifier = Modifier.weight(1f),
        )
        file.added?.let { Text("+$it", color = Palette.good, style = MaterialTheme.typography.labelSmall, modifier = Modifier.padding(start = 6.dp)) }
        file.removed?.let { Text("−$it", color = Palette.bad, style = MaterialTheme.typography.labelSmall, modifier = Modifier.padding(start = 4.dp)) }
        Icon(if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore, null, tint = Palette.muted, modifier = Modifier.padding(start = 4.dp).size(20.dp))
    }
}

/** Lines drawn at once per file; a long diff shows more on request. */
private const val DIFF_PAGE = 400

/** A file's diff, scrolled sideways as one block so long lines keep their shape. */
@Composable
private fun DiffBlock(lines: List<DiffRow>) {
    // Every line of a block is composed at once, so a very long diff is drawn
    // a page at a time rather than all of it on the phone's main thread.
    var shown by rememberSaveable(lines.size) { mutableIntStateOf(DIFF_PAGE) }
    Column(Modifier.fillMaxWidth()) {
        Box(
            Modifier
                .fillMaxWidth()
                .background(Palette.surfaceContainerLow, MaterialTheme.shapes.small)
                .border(BorderStroke(1.dp, Palette.outlineVariant.copy(alpha = 0.4f)), MaterialTheme.shapes.small)
                .horizontalScroll(rememberScrollState())
                .padding(vertical = 4.dp),
        ) {
            // As wide as the longest line, so every tint spans the block.
            Column(Modifier.width(IntrinsicSize.Max)) {
                lines.take(shown).forEach { row ->
                    val (color, tint) = when (row.kind) {
                        '+' -> Palette.good to Palette.good.copy(alpha = 0.14f)
                        '-' -> Palette.bad to Palette.bad.copy(alpha = 0.14f)
                        '@' -> Palette.accent to Palette.accent.copy(alpha = 0.12f)
                        else -> Palette.text to Color.Transparent
                    }
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .background(tint)
                            .padding(horizontal = 8.dp, vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            (if (row.kind == '@' || row.kind == '\\') "" else "${row.kind} ") + row.text,
                            color = if (row.kind == ' ') Palette.muted else color,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 11.sp,
                            lineHeight = 15.sp,
                            softWrap = false,
                        )
                    }
                }
            }
        }
        val rest = lines.size - shown
        if (rest > 0) {
            TextButton(onClick = { shown += DIFF_PAGE }) {
                Text(pluralStringResource(R.plurals.diff_more, rest, rest))
            }
        }
    }
}
