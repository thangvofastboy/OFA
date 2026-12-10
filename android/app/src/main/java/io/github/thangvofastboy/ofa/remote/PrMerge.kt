package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The longest message from the computer shown after a merge. */
private const val MAX_MESSAGE = 200

/** How `POST /api/pr/merge` answered. `merged` is false while a merge queue holds it. */
data class MergeResult(val merged: Boolean, val message: String)

internal fun JSONObject.toMergeResult() = MergeResult(optBoolean("merged"), text("message").orEmpty().take(MAX_MESSAGE))

/** Whether the card offers a merge: the computer allows it (`allow_merge`) and the PR is open at a known head. */
fun mergeOffered(pr: PullRequestView): Boolean =
    pr.allowMerge && pr.state == "open" && pr.headOid.isNotEmpty() && pr.mergeMethods.isNotEmpty()

/** Why the PR cannot be merged now, as words; null when GitHub reports it mergeable. */
fun readinessText(pr: PullRequestView): Int? = if (pr.mergeable) null else when (pr.mergeBlock) {
    "review_required" -> R.string.pr_block_review_required
    "changes_requested" -> R.string.pr_block_changes_requested
    "conflicts" -> R.string.pr_block_conflicts
    "behind" -> R.string.pr_block_behind
    "draft" -> R.string.pr_block_draft
    "checking" -> R.string.pr_block_checking
    "closed" -> R.string.pr_block_closed
    else -> R.string.pr_block_blocked
}

fun methodLabel(method: String): Int = when (method) {
    "squash" -> R.string.pr_method_squash
    "rebase" -> R.string.pr_method_rebase
    else -> R.string.pr_method_merge
}

/** The head commit as the confirm sheet names it. */
fun shortHead(oid: String): String = oid.take(7)

/** Why a merge did not go through. Anything unknown, a timeout included, may have merged. */
fun mergeFailure(error: Throwable): Int = when ((error as? ApiError)?.code) {
    "head_moved" -> R.string.pr_merge_moved
    "merge_disabled" -> R.string.pr_merge_disabled
    "not_mergeable" -> R.string.pr_merge_not_ready
    "method_not_allowed" -> R.string.pr_merge_method
    "policy" -> R.string.pr_merge_policy
    "merge_running", "busy" -> R.string.pr_merge_running
    // No pull request the computer can act on: refused before anything was sent.
    "not_followed", "not_found" -> R.string.pr_merge_not_followed
    "github" -> R.string.pr_merge_github
    else -> R.string.pr_merge_unknown
}

/** The computer's own words are worth showing only where they carry GitHub's or the policy's reason. */
fun mergeDetail(error: Throwable): String? =
    (error as? ApiError)?.takeIf { it.code == "github" || it.code == "policy" }?.message?.take(MAX_MESSAGE)

internal sealed interface Merging {
    data object Idle : Merging
    data object Sending : Merging
    data class Done(val result: MergeResult) : Merging
    data class Failed(val message: Int, val detail: String?) : Merging
}

/** What the confirm sheet names, taken when it opens, so the merge sent is the one confirmed. */
private data class Confirming(val head: String, val method: String)

/**
 * The merge part of the pull request card: readiness, the method, and a
 * button that opens a confirm sheet naming the PR, method and head commit.
 * Only that sheet's button sends the merge, once; nothing retries it.
 */
@Composable
fun MergeSection(api: Api, pr: PullRequestView, stale: Boolean) {
    var method by remember(pr.number, pr.mergeMethods) { mutableStateOf(pr.mergeMethods.first()) }
    var confirming by remember(pr.number) { mutableStateOf<Confirming?>(null) }
    var state by remember(pr.number) { mutableStateOf<Merging>(Merging.Idle) }
    val scope = rememberCoroutineScope()
    val blocked = readinessText(pr)
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp).padding(bottom = 12.dp)) {
        Text(
            stringResource(blocked ?: R.string.pr_ready),
            style = MaterialTheme.typography.bodySmall,
            color = if (blocked == null) Palette.good else Palette.muted,
        )
        if (pr.mergeMethods.size > 1) {
            Row {
                pr.mergeMethods.forEach { choice ->
                    val chosen = choice == method
                    TextButton(onClick = { method = choice }, Modifier.semantics { selected = chosen }) {
                        Text(
                            stringResource(methodLabel(choice)),
                            fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (chosen) Palette.accent else Palette.muted,
                        )
                    }
                }
            }
        }
        when (val now = state) {
            is Merging.Done -> Text(
                now.result.message.ifEmpty { stringResource(R.string.pr_merge_done) },
                style = MaterialTheme.typography.bodySmall,
                color = Palette.good,
            )
            is Merging.Failed -> Text(
                listOfNotNull(stringResource(now.message), now.detail).joinToString(" "),
                style = MaterialTheme.typography.bodySmall,
                color = Palette.bad,
            )
            Merging.Idle, Merging.Sending -> Unit
        }
        val sending = state == Merging.Sending
        Button(
            onClick = { confirming = Confirming(pr.headOid, method) },
            enabled = blocked == null && !stale && !sending && state !is Merging.Done,
            modifier = Modifier.padding(top = 6.dp),
        ) {
            Text(stringResource(if (sending) R.string.pr_merging else R.string.pr_merge))
        }
    }
    confirming?.let { asked ->
        AlertDialog(
            onDismissRequest = { confirming = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.pr_merge_confirm_title, pr.number)) },
            text = {
                Text(
                    stringResource(
                        R.string.pr_merge_confirm_text,
                        pr.title,
                        stringResource(methodLabel(asked.method)),
                        shortHead(asked.head),
                    ),
                )
            },
            dismissButton = { TextButton(onClick = { confirming = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                Button(onClick = {
                    confirming = null
                    state = Merging.Sending
                    scope.launch {
                        state = try {
                            Merging.Done(api.mergePullRequest(asked.head, asked.method))
                        } catch (cancelled: CancellationException) {
                            throw cancelled
                        } catch (error: Exception) {
                            Merging.Failed(mergeFailure(error), mergeDetail(error))
                        }
                    }
                }) { Text(stringResource(R.string.pr_merge_confirm)) }
            },
        )
    }
}
