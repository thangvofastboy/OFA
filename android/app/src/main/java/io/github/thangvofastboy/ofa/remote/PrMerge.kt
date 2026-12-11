package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

/** True only when the desktop opted into `allow_merge = true` and the phone has a live open head OID. */
internal fun canShowMergeAction(pr: PullRequestView, offlineOrStale: Boolean): Boolean =
    pr.allowMerge &&
        !offlineOrStale &&
        pr.state == "open" &&
        pr.headOid.isNotEmpty() &&
        pr.mergeMethods.isNotEmpty()

/** Picks the safest default merge strategy supported by the repository. */
internal fun defaultMergeMethod(methods: List<String>): String? = when {
    "squash" in methods -> "squash"
    "merge" in methods -> "merge"
    "rebase" in methods -> "rebase"
    else -> methods.firstOrNull()
}

/** Human-readable merge readiness text for the card footer. */
internal fun mergeReadinessLabel(pr: PullRequestView): String =
    if (pr.mergeable) "Ready to merge" else pr.mergeReason.ifEmpty { "Not mergeable" }

internal fun mergeMethodLabel(method: String): String = when (method) {
    "squash" -> "Squash"
    "rebase" -> "Rebase"
    "merge" -> "Merge commit"
    else -> method
}

@Composable
fun PrMergeBar(
    pr: PullRequestView,
    api: Api,
    onMerged: () -> Unit,
) {
    var confirmOpen by remember(pr.number, pr.headOid) { mutableStateOf(false) }

    Column {
        HorizontalDivider(color = Palette.outlineVariant)
        Row(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                mergeReadinessLabel(pr),
                modifier = Modifier.weight(1f),
                style = MaterialTheme.typography.labelMedium,
                color = if (pr.mergeable) Palette.good else Palette.warn,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Button(
                onClick = { confirmOpen = true },
                enabled = pr.mergeable,
                shape = RoundedCornerShape(10.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = Palette.good,
                    contentColor = Palette.theme.on(Palette.good),
                ),
            ) {
                Icon(Icons.Rounded.Check, null, Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.pr_merge_button))
            }
        }
    }

    if (confirmOpen) {
        PrMergeDialog(
            pr = pr,
            api = api,
            onDismiss = { confirmOpen = false },
            onMerged = {
                confirmOpen = false
                onMerged()
            },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PrMergeDialog(
    pr: PullRequestView,
    api: Api,
    onDismiss: () -> Unit,
    onMerged: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var method by remember(pr.number, pr.mergeMethods) {
        mutableStateOf(defaultMergeMethod(pr.mergeMethods).orEmpty())
    }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.pr_merge_confirm_title, pr.number), fontWeight = FontWeight.SemiBold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (pr.title.isNotEmpty()) {
                    Text(pr.title, style = MaterialTheme.typography.bodyMedium, color = Palette.text)
                }
                Text(
                    stringResource(R.string.pr_merge_head_sha, pr.headOid.take(7)),
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    color = Palette.muted,
                )
                Text(stringResource(R.string.pr_merge_method_label), style = MaterialTheme.typography.labelMedium, color = Palette.muted)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    pr.mergeMethods.forEach { option ->
                        FilterChip(
                            selected = method == option,
                            onClick = { if (!busy) method = option },
                            label = { Text(mergeMethodLabel(option)) },
                        )
                    }
                }
                error?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.bad)
                }
            }
        },
        confirmButton = {
            Button(
                enabled = !busy && method.isNotEmpty(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = Palette.good,
                    contentColor = Palette.theme.on(Palette.good),
                ),
                onClick = {
                    busy = true
                    error = null
                    scope.launch {
                        try {
                            api.mergePr(pr.headOid, method)
                            onMerged()
                        } catch (e: ApiError) {
                            error = e.message ?: "Merge failed"
                            busy = false
                        } catch (e: Exception) {
                            error = e.message ?: "Merge failed"
                            busy = false
                        }
                    }
                },
            ) {
                if (busy) {
                    CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp, color = Palette.theme.on(Palette.good))
                } else {
                    Text(stringResource(R.string.pr_merge_confirm_action))
                }
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, enabled = !busy) {
                Text(stringResource(R.string.cancel))
            }
        },
    )
}
