package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

internal const val MAX_GIT_MESSAGE = 4096
internal const val MAX_PR_TITLE_LEN = 256

private val VALID_PR_REVIEWS = setOf("approve", "changes", "comment")

/** Pure CLI argument builders for `/api/control` Git and PR actions. */
internal fun gitCommitArgs(message: String): List<String>? {
    val trimmed = message.trim()
    if (trimmed.isEmpty() || trimmed.length > MAX_GIT_MESSAGE) return null
    return listOf("git", "commit", trimmed)
}

internal fun gitPushArgs(): List<String> = listOf("git", "push")

internal fun prCreateArgs(title: String? = null, body: String = ""): List<String>? {
    val cleanTitle = title?.trim()?.takeIf { it.isNotEmpty() }
    if (cleanTitle != null && cleanTitle.length > MAX_PR_TITLE_LEN) return null
    if (body.length > MAX_GIT_MESSAGE) return null
    return buildList {
        add("pr")
        add("create")
        if (cleanTitle != null) {
            add("--title")
            add(cleanTitle)
        }
        val cleanBody = body.trim()
        if (cleanBody.isNotEmpty()) {
            add("--body")
            add(cleanBody)
        }
    }
}

internal fun prCommentArgs(text: String): List<String>? {
    val trimmed = text.trim()
    if (trimmed.isEmpty() || trimmed.length > MAX_GIT_MESSAGE) return null
    return listOf("pr", "comment", trimmed)
}

internal fun prReviewArgs(kind: String, body: String = ""): List<String>? {
    val normalized = kind.trim().lowercase()
    if (normalized !in VALID_PR_REVIEWS) return null
    if (body.length > MAX_GIT_MESSAGE) return null
    return buildList {
        add("pr")
        add("review")
        add(normalized)
        val cleanBody = body.trim()
        if (cleanBody.isNotEmpty()) {
            add("--body")
            add(cleanBody)
        }
    }
}

internal fun prQueueArgs(): List<String> = listOf("pr", "queue")

private enum class GitActionDialog { Commit, CreatePr, Comment, Review }

/** Actions strip attached to `PullRequestCard` for commit, push, PR create/comment/review, and queue. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun GitPrActionsSection(
    api: Api,
    secret: String?,
    hasPr: Boolean,
    onNote: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var confirmStep by remember { mutableStateOf<ConfirmStep>(ConfirmStep.Idle) }
    var busy by remember { mutableStateOf(false) }
    var dialog by remember { mutableStateOf<GitActionDialog?>(null) }
    var primaryText by remember { mutableStateOf("") }
    var secondaryText by remember { mutableStateOf("") }
    var reviewKind by remember { mutableStateOf("approve") }
    val startedText = stringResource(R.string.git_action_started)
    val doneText = stringResource(R.string.relay_done)
    // What was typed stays until the computer accepts it, so a failed send can be retried.
    val drafts = remember { mutableStateMapOf<GitActionDialog, Pair<String, String>>() }
    var sending by remember { mutableStateOf<GitActionDialog?>(null) }

    fun open(kind: GitActionDialog) {
        val (first, second) = drafts[kind] ?: ("" to "")
        primaryText = first
        secondaryText = second
        dialog = kind
    }

    fun accepted() {
        sending?.let(drafts::remove)
        sending = null
    }

    fun dispatch(words: List<String>, ticket: String? = null) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val reply = runControl(api, words, secret, ticket)
                if (reply is Relayed.Started) {
                    accepted()
                    confirmStep = ConfirmStep.Idle
                    onNote(startedText)
                } else if (reply is Relayed.Ran) {
                    accepted()
                    confirmStep = ConfirmStep.Idle
                    onNote(relayedNote(reply) ?: doneText)
                } else {
                    val (next, note) = nextConfirmStep(words, reply)
                    confirmStep = next
                    note?.let(onNote)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                error.message?.let(onNote)
            } finally {
                busy = false
            }
        }
    }

    Column(
        Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            GlassChip(stringResource(R.string.git_commit), { open(GitActionDialog.Commit) })
            GlassChip(stringResource(R.string.git_push), { sending = null; dispatch(gitPushArgs()) })
            GlassChip(stringResource(R.string.pr_create), { open(GitActionDialog.CreatePr) })
            if (hasPr) {
                GlassChip(stringResource(R.string.pr_comment), { open(GitActionDialog.Comment) })
                GlassChip(stringResource(R.string.pr_review), { reviewKind = "approve"; open(GitActionDialog.Review) })
                GlassChip(stringResource(R.string.pr_queue), { sending = null; dispatch(prQueueArgs()) })
            }
        }
    }

    dialog?.let { kind ->
        AlertDialog(
            onDismissRequest = { dialog = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = {
                Text(
                    stringResource(
                        when (kind) {
                            GitActionDialog.Commit -> R.string.git_commit
                            GitActionDialog.CreatePr -> R.string.pr_create
                            GitActionDialog.Comment -> R.string.pr_comment
                            GitActionDialog.Review -> R.string.pr_review
                        },
                    ),
                )
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (kind == GitActionDialog.Review) {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            listOf("approve", "changes", "comment").forEach { choice ->
                                GlassChip(choice, { reviewKind = choice }, selected = reviewKind == choice)
                            }
                        }
                    } else {
                        OutlinedTextField(
                            value = primaryText,
                            onValueChange = { primaryText = it.take(if (kind == GitActionDialog.CreatePr) MAX_PR_TITLE_LEN else MAX_GIT_MESSAGE) },
                            label = {
                                Text(
                                    stringResource(
                                        when (kind) {
                                            GitActionDialog.Commit -> R.string.git_commit_hint
                                            GitActionDialog.CreatePr -> R.string.pr_title_hint
                                            GitActionDialog.Comment -> R.string.pr_comment_hint
                                            GitActionDialog.Review -> R.string.pr_review_note_hint
                                        },
                                    ),
                                )
                            },
                            modifier = Modifier.fillMaxWidth(),
                            maxLines = if (kind == GitActionDialog.CreatePr) 1 else 4,
                        )
                    }
                    if (kind == GitActionDialog.CreatePr || kind == GitActionDialog.Review) {
                        OutlinedTextField(
                            value = secondaryText,
                            onValueChange = { secondaryText = it.take(MAX_GIT_MESSAGE) },
                            label = { Text(stringResource(R.string.pr_body_hint)) },
                            modifier = Modifier.fillMaxWidth(),
                            maxLines = 4,
                        )
                    }
                }
            },
            dismissButton = { TextButton({ dialog = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                val args = when (kind) {
                    GitActionDialog.Commit -> gitCommitArgs(primaryText)
                    GitActionDialog.CreatePr -> prCreateArgs(primaryText, secondaryText)
                    GitActionDialog.Comment -> prCommentArgs(primaryText)
                    GitActionDialog.Review -> prReviewArgs(reviewKind, secondaryText)
                }
                Button(
                    onClick = {
                        dialog = null
                        args?.let {
                            drafts[kind] = primaryText to secondaryText
                            sending = kind
                            dispatch(it)
                        }
                    },
                    enabled = args != null && !busy,
                ) { Text(stringResource(R.string.send)) }
            },
        )
    }

    RemoteConfirmDialog(
        step = confirmStep,
        busy = busy,
        onConfirm = { ask -> dispatch(ask.words, ask.confirm.ticket) },
        onReask = { reask -> dispatch(reask.words) },
        onDismiss = { confirmStep = ConfirmStep.Idle },
    )
}
