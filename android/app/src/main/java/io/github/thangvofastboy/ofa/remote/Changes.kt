package io.github.thangvofastboy.ofa.remote

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AddComment
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

private val HUNK_REGEX = Regex("""@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@""")

internal fun computeLineNumbers(lines: List<DiffRow>): List<Int?> {
    var oldLine = 1
    var newLine = 1
    return lines.map { row ->
        when (row.kind) {
            '@' -> {
                HUNK_REGEX.find(row.text)?.let { match ->
                    oldLine = match.groupValues[1].toIntOrNull() ?: oldLine
                    newLine = match.groupValues[2].toIntOrNull() ?: newLine
                }
                null
            }
            '+' -> newLine++
            '-' -> oldLine++
            ' ' -> {
                oldLine++
                newLine++
            }
            else -> null
        }
    }
}

/**
 * What the agent changed in the focused workspace and has not committed:
 * each file with its added and removed lines, opened to read and comment on its diff.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChangesScreen(
    api: Api,
    secret: String?,
    say: (String?) -> Unit,
    load: suspend () -> Changes = { api.changes(secret) },
    supportsScope: Boolean = true,
    // Null shows the changes read-only: no line notes and no send bar.
    onFeedback: (suspend (List<DiffLineComment>) -> Unit)? = { api.sendReviewFeedback(it, secret) },
    close: () -> Unit,
) {
    val messages = Messages.current()
    val scope = rememberCoroutineScope()
    var changes by remember { mutableStateOf<Changes?>(null) }
    var loading by remember { mutableStateOf(true) }
    var sending by remember { mutableStateOf(false) }
    var reloads by remember { mutableIntStateOf(0) }
    var diffScope by remember { mutableStateOf(ChangesScope()) }
    var askScopeKind by remember { mutableStateOf<ChangesScopeKind?>(null) }
    var scopeInput by remember { mutableStateOf("") }
    var open by rememberSaveable { mutableStateOf(setOf<String>()) }
    // Lines shown per expanded diff, and each diff's sideways scroll, shared by its rows.
    var paging by rememberSaveable { mutableStateOf(HashMap<String, Int>()) }
    val diffScrolls = remember { HashMap<String, ScrollState>() }
    var draftNotes by remember { mutableStateOf<List<DiffLineComment>>(emptyList()) }
    var targetLine by remember { mutableStateOf<DiffLineComment?>(null) }
    var commentText by remember { mutableStateOf("") }
    val sentToast = stringResource(R.string.review_notes_sent)

    LaunchedEffect(api, reloads, diffScope) {
        loading = true
        try {
            changes = when {
                !supportsScope || diffScope.kind == ChangesScopeKind.Uncommitted -> load()
                diffScope.kind == ChangesScopeKind.Against -> api.changes(secret, against = diffScope.revision)
                else -> api.changes(secret, commit = diffScope.revision)
            }
        } catch (failure: CancellationException) {
            throw failure
        } catch (failure: Exception) {
            say(messages.describe(failure))
        } finally {
            loading = false
        }
    }

    fun sendFeedback() {
        val send = onFeedback ?: return
        if (sending || draftNotes.isEmpty()) return
        sending = true
        scope.launch {
            try {
                send(draftNotes)
                draftNotes = emptyList()
                say(sentToast)
            } catch (failure: CancellationException) {
                throw failure
            } catch (failure: Exception) {
                say(messages.describe(failure))
            } finally {
                sending = false
            }
        }
    }

    BackHandler(onBack = close)
    val current = changes
    Box(Modifier.fillMaxSize()) {
        PullToRefreshBox(
            isRefreshing = loading,
            onRefresh = { reloads += 1 },
            modifier = Modifier.fillMaxSize(),
        ) {
            val padding = readablePadding(
                horizontal = 12.dp,
                top = 12.dp,
                bottom = (if (draftNotes.isNotEmpty()) 88.dp else 16.dp) + bottomClearance(),
            )
            val direction = LocalLayoutDirection.current
            var listWidth by remember { mutableIntStateOf(0) }
            val viewport = with(LocalDensity.current) { listWidth.toDp() } -
                padding.calculateLeftPadding(direction) - padding.calculateRightPadding(direction)
            val expandedDiffs = remember(current, open) {
                current?.files.orEmpty().mapNotNull { file ->
                    val lines = file.lines.takeIf { file.path in open } ?: return@mapNotNull null
                    file.path to PreparedDiff(computeLineNumbers(lines), diffCells(lines))
                }.toMap()
            }
            val measurer = rememberTextMeasurer()
            val density = LocalDensity.current
            val cells = remember(measurer, density) {
                fun cell(size: TextUnit) = with(density) {
                    val style = TextStyle(fontFamily = FontFamily.Monospace, fontSize = size)
                    (measurer.measure("0".repeat(100), style).size.width / 100f).toDp()
                }
                cell(11.sp) to cell(10.sp)
            }
            // No arrangement spacing: it would part the rows of one diff, so each block spaces itself.
            LazyColumn(
                Modifier.fillMaxSize().onSizeChanged { listWidth = it.width },
                contentPadding = padding,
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
                    if (supportsScope) {
                        Row(
                            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(top = 8.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            GlassChip(
                                stringResource(R.string.changes_scope_uncommitted),
                                { diffScope = ChangesScope() },
                                selected = diffScope.kind == ChangesScopeKind.Uncommitted,
                            )
                            val againstLabel = if (diffScope.kind == ChangesScopeKind.Against) {
                                stringResource(R.string.changes_scope_against_rev, diffScope.revision)
                            } else {
                                stringResource(R.string.changes_scope_against)
                            }
                            GlassChip(
                                againstLabel,
                                {
                                    scopeInput = if (diffScope.kind == ChangesScopeKind.Against) diffScope.revision else "main"
                                    askScopeKind = ChangesScopeKind.Against
                                },
                                selected = diffScope.kind == ChangesScopeKind.Against,
                            )
                            val commitLabel = if (diffScope.kind == ChangesScopeKind.Commit) {
                                stringResource(R.string.changes_scope_commit_rev, diffScope.revision)
                            } else {
                                stringResource(R.string.changes_scope_commit)
                            }
                            GlassChip(
                                commitLabel,
                                {
                                    scopeInput = if (diffScope.kind == ChangesScopeKind.Commit) diffScope.revision else "HEAD"
                                    askScopeKind = ChangesScopeKind.Commit
                                },
                                selected = diffScope.kind == ChangesScopeKind.Commit,
                            )
                        }
                    }
                }
                if (current != null && current.files.isEmpty()) {
                    item(key = "empty") {
                        Text(
                            stringResource(R.string.changes_none),
                            color = Palette.muted,
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.padding(top = 30.dp, bottom = 24.dp),
                        )
                    }
                }
                current?.files?.forEach { file ->
                    val expanded = file.path in open
                    val fileNotes = draftNotes.filter { it.path == file.path }
                    item(key = "f:${file.path}") {
                        Box(Modifier.padding(top = 6.dp)) {
                            FileRow(file, expanded, fileNotes.size) { open = if (expanded) open - file.path else open + file.path }
                        }
                    }
                    if (expanded) {
                        val lines = file.lines
                        if (lines == null) {
                            item(key = "n:${file.path}") {
                                Text(
                                    stringResource(R.string.changes_not_shown),
                                    color = Palette.muted,
                                    style = MaterialTheme.typography.bodySmall,
                                    modifier = Modifier.padding(start = 12.dp, top = 6.dp, bottom = 6.dp),
                                )
                            }
                        } else {
                            val diff = expandedDiffs[file.path] ?: return@forEach
                            val pageKey = "${file.path}:${lines.size}"
                            diffItems(
                                path = file.path,
                                lines = lines,
                                diff = diff,
                                fileNotes = fileNotes,
                                shown = paging[pageKey] ?: DIFF_PAGE,
                                showMore = { paging = HashMap(paging).apply { put(pageKey, (get(pageKey) ?: DIFF_PAGE) + DIFF_PAGE) } },
                                scroll = diffScrolls.getOrPut(file.path) { ScrollState(0) },
                                viewport = viewport,
                                cells = cells,
                            ) { lineNum, side, code ->
                                if (onFeedback == null) return@diffItems
                                val existing = draftNotes.firstOrNull { it.path == file.path && it.line == lineNum && it.side == side }
                                targetLine = DiffLineComment(file.path, lineNum, side, code, existing?.comment ?: "")
                                commentText = existing?.comment ?: ""
                            }
                        }
                    }
                }
                if (current != null && current.more > 0) {
                    item(key = "more") {
                        Text(
                            pluralStringResource(R.plurals.changes_more, current.more, current.more),
                            color = Palette.muted,
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.padding(start = 8.dp, top = 14.dp, end = 8.dp, bottom = 8.dp),
                        )
                    }
                }
            }
        }

        if (draftNotes.isNotEmpty()) {
            Row(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .padding(start = 12.dp + LocalReadableGutter.current, end = 12.dp + LocalReadableGutter.current, bottom = 10.dp + bottomClearance())
                    .glass(RoundedCornerShape(16.dp), tint = Palette.raised)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    pluralStringResource(R.plurals.review_notes_count, draftNotes.size, draftNotes.size),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.text,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = { draftNotes = emptyList() }, enabled = !sending) {
                    Text(stringResource(R.string.cleanup_clear))
                }
                Button(onClick = ::sendFeedback, enabled = !sending) {
                    Icon(Icons.Rounded.Send, null, Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text(stringResource(R.string.review_send_agent))
                }
            }
        }
    }

    targetLine?.let { target ->
        AlertDialog(
            onDismissRequest = { targetLine = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = {
                Text(
                    if (target.line != null) "${target.path}:${target.line}" else target.path,
                    style = MaterialTheme.typography.titleSmall,
                    fontFamily = FontFamily.Monospace,
                )
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (target.code.isNotBlank()) {
                        Text(
                            target.code,
                            style = MaterialTheme.typography.bodySmall,
                            fontFamily = FontFamily.Monospace,
                            color = Palette.muted,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(Palette.canvas, MaterialTheme.shapes.small)
                                .padding(6.dp),
                        )
                    }
                    OutlinedTextField(
                        value = commentText,
                        onValueChange = { commentText = it.take(2000) },
                        label = { Text(stringResource(R.string.review_comment_hint)) },
                        maxLines = 4,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            },
            dismissButton = {
                TextButton(onClick = {
                    draftNotes = draftNotes.filterNot { it.path == target.path && it.line == target.line && it.side == target.side }
                    targetLine = null
                }) { Text(stringResource(R.string.remove), color = Palette.bad) }
            },
            confirmButton = {
                Button(
                    onClick = {
                        val trimmed = commentText.trim()
                        if (trimmed.isNotEmpty()) {
                            val updated = target.copy(comment = trimmed)
                            draftNotes = draftNotes.filterNot {
                                it.path == target.path && it.line == target.line && it.side == target.side
                            } + updated
                        }
                        targetLine = null
                    },
                    enabled = commentText.isNotBlank(),
                ) { Text(stringResource(R.string.review_add_note)) }
            },
        )
    }

    askScopeKind?.let { kind ->
        val cleaned = validRevision(scopeInput)
        AlertDialog(
            onDismissRequest = { askScopeKind = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = {
                Text(
                    stringResource(
                        if (kind == ChangesScopeKind.Against) R.string.changes_scope_against_title
                        else R.string.changes_scope_commit_title,
                    ),
                )
            },
            text = {
                OutlinedTextField(
                    value = scopeInput,
                    onValueChange = { scopeInput = it.take(256) },
                    label = { Text(stringResource(R.string.changes_scope_hint)) },
                    singleLine = true,
                    isError = scopeInput.isNotBlank() && cleaned == null,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            dismissButton = { TextButton(onClick = { askScopeKind = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(
                    onClick = {
                        cleaned?.let { rev ->
                            diffScope = ChangesScope(kind, rev)
                            askScopeKind = null
                        }
                    },
                    enabled = cleaned != null,
                ) { Text(stringResource(R.string.changes_scope_apply)) }
            },
        )
    }
}

@Composable
private fun FileRow(file: ChangedFile, expanded: Boolean, noteCount: Int, toggle: () -> Unit) {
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
            file.oldPath?.takeIf { it != file.path }?.let { "$it → ${file.path}" } ?: file.path,
            fontFamily = FontFamily.Monospace,
            style = MaterialTheme.typography.bodySmall,
            maxLines = 1,
            overflow = TextOverflow.StartEllipsis,
            modifier = Modifier.weight(1f),
        )
        if (noteCount > 0) {
            Text(
                "$noteCount",
                color = Palette.accent,
                style = MaterialTheme.typography.labelSmall,
                modifier = Modifier
                    .padding(end = 6.dp)
                    .background(Palette.accentSoft, RoundedCornerShape(50))
                    .padding(horizontal = 6.dp, vertical = 1.dp),
            )
        }
        file.added?.let { Text("+$it", color = Palette.good, style = MaterialTheme.typography.labelSmall, modifier = Modifier.padding(start = 6.dp)) }
        file.removed?.let { Text("−$it", color = Palette.bad, style = MaterialTheme.typography.labelSmall, modifier = Modifier.padding(start = 4.dp)) }
        Icon(if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore, null, tint = Palette.muted, modifier = Modifier.padding(start = 4.dp).size(20.dp))
    }
}

private const val DIFF_PAGE = 400
private val DIFF_CORNER = 8.dp

private class PreparedDiff(val numbers: List<Int?>, val cells: Int)

/** Text cells in the diff's widest row: wide characters count two and a tab eight, so none is clipped. */
internal fun diffCells(lines: List<DiffRow>): Int = lines.maxOfOrNull { row ->
    // Two more for the sign and its space.
    row.text.fold(2) { cells, char ->
        cells + when {
            char == '\t' -> 8
            char >= '\u1100' -> 2
            else -> 1
        }
    }
} ?: 0

/** The diff's card, drawn a row at a time: only its first and last rows round and close the border. */
private fun Modifier.diffSegment(first: Boolean, last: Boolean): Modifier {
    val top = if (first) DIFF_CORNER else 0.dp
    val bottom = if (last) DIFF_CORNER else 0.dp
    return this
        .clip(RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom))
        .background(Palette.surfaceContainerLow)
        .drawWithContent {
            drawContent()
            val line = 1.dp.toPx()
            val radius = DIFF_CORNER.toPx()
            // Past the row's edge where the card goes on, so the clip cuts that side off.
            val from = if (first) line / 2 else -2 * radius
            val to = if (last) size.height - line / 2 else size.height + 2 * radius
            drawRoundRect(
                color = Palette.outlineVariant.copy(alpha = 0.4f),
                topLeft = Offset(line / 2, from),
                size = Size(size.width - line, to - from),
                cornerRadius = CornerRadius(radius),
                style = Stroke(line),
            )
        }
}

/** One expanded diff as items of the outer list, so only the rows on screen are composed. */
private fun LazyListScope.diffItems(
    path: String,
    lines: List<DiffRow>,
    diff: PreparedDiff,
    fileNotes: List<DiffLineComment>,
    shown: Int,
    showMore: () -> Unit,
    scroll: ScrollState,
    viewport: Dp,
    cells: Pair<Dp, Dp>,
    onPickLine: (Int?, String, String) -> Unit,
) {
    val count = minOf(shown, lines.size)
    val digits = maxOf(4, diff.numbers.maxOfOrNull { it?.toString()?.length ?: 0 } ?: 0)
    // Every row is as wide as the widest, so they share one sideways scroll and the tints line up.
    val content = 16.dp + cells.second * digits + 6.dp + cells.first * diff.cells + 20.dp
    val width = if (content > viewport) content else viewport
    val notes = fileNotes.associateBy { it.line to it.side }
    items(count = count, key = { "d:$path:$it" }, contentType = { "diff" }) { idx ->
        val row = lines[idx]
        val lineNum = diff.numbers.getOrNull(idx)
        val side = when (row.kind) {
            '+' -> "added"
            '-' -> "removed"
            else -> "unchanged"
        }
        val note = notes[lineNum to side]
        val commentable = row.kind == '+' || row.kind == '-' || row.kind == ' '
        val (color, tint) = when {
            note != null -> Palette.text to Palette.accentSoft.copy(alpha = 0.45f)
            row.kind == '+' -> Palette.good to Palette.good.copy(alpha = 0.14f)
            row.kind == '-' -> Palette.bad to Palette.bad.copy(alpha = 0.14f)
            row.kind == '@' -> Palette.accent to Palette.accent.copy(alpha = 0.12f)
            else -> Palette.text to Color.Transparent
        }
        val first = idx == 0
        val last = idx == count - 1
        Box(
            Modifier
                .padding(top = if (first) 6.dp else 0.dp)
                .fillMaxWidth()
                .diffSegment(first, last)
                .horizontalScroll(scroll)
                .padding(top = if (first) 4.dp else 0.dp, bottom = if (last) 4.dp else 0.dp),
        ) {
            Column(
                Modifier
                    .width(width)
                    .background(tint)
                    .let { if (commentable) it.clickable { onPickLine(lineNum, side, row.text) } else it }
                    .padding(horizontal = 8.dp, vertical = 2.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (lineNum != null) {
                        Text(
                            lineNum.toString().padStart(4),
                            color = Palette.muted.copy(alpha = 0.65f),
                            fontFamily = FontFamily.Monospace,
                            fontSize = 10.sp,
                            modifier = Modifier.padding(end = 6.dp),
                        )
                    }
                    Text(
                        (if (row.kind == '@' || row.kind == '\\') "" else "${row.kind} ") + row.text,
                        color = if (row.kind == ' ') Palette.muted else color,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        lineHeight = 15.sp,
                        softWrap = false,
                    )
                    if (note != null) {
                        Icon(Icons.Rounded.AddComment, null, Modifier.padding(start = 6.dp).size(12.dp), tint = Palette.accent)
                    }
                }
                if (note != null) {
                    Text(
                        "Note: ${note.comment}",
                        color = Palette.accent,
                        style = MaterialTheme.typography.labelSmall,
                        modifier = Modifier.padding(start = 36.dp, top = 2.dp, bottom = 2.dp),
                    )
                }
            }
        }
    }
    val rest = lines.size - count
    if (rest > 0) {
        item(key = "r:$path") {
            TextButton(onClick = showMore) {
                Text(pluralStringResource(R.plurals.diff_more, rest, rest))
            }
        }
    }
}
