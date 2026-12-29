package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource

/** The longest branch name OFA's `/api/worktrees/new` takes, in bytes. */
const val MAX_BRANCH = 200

private val BAD_BRANCH_CHARS = "~^:?*[\\".toSet()

/**
 * `input` as the branch to send: trimmed, empty when Herdr should name one, or null when it is not a Git branch
 * name the computer would take (the same rules as OFA's own check).
 */
fun branchName(input: String): String? {
    val branch = input.trim()
    if (branch.isEmpty()) return ""
    val bad = branch.toByteArray().size > MAX_BRANCH ||
        branch == "@" || branch == "HEAD" ||
        branch.startsWith('-') || branch.endsWith('.') ||
        branch.contains("..") || branch.contains("@{") ||
        branch.any { it <= ' ' || it == '\u007f' || it in BAD_BRANCH_CHARS } ||
        branch.split('/').any { it.isEmpty() || it.startsWith('.') || it.endsWith(".lock") }
    return branch.takeUnless { bad }
}

/** Whether OFA can make a worktree from `workspace`: a Git checkout, with an id. */
fun canBranch(workspace: Workspace): Boolean = !workspace.id.isNullOrEmpty() && !workspace.branch.isNullOrEmpty()

/** Asks for the new worktree's branch, optional; Create passes the [branchName]-checked name. */
@Composable
fun NewWorktreeDialog(workspace: Workspace, dismiss: () -> Unit, create: (String) -> Unit) {
    var text by remember(workspace.id) { mutableStateOf("") }
    val branch = branchName(text)
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.new_worktree_title, workspace.label)) },
        text = {
            OutlinedTextField(
                text,
                { text = it.take(MAX_BRANCH + 1) },
                Modifier.fillMaxWidth(),
                singleLine = true,
                label = { Text(stringResource(R.string.new_worktree_branch)) },
                isError = branch == null,
                supportingText = { Text(stringResource(if (branch == null) R.string.new_worktree_bad else R.string.new_worktree_hint)) },
            )
        },
        confirmButton = { Button({ branch?.let(create) }, enabled = branch != null) { Text(stringResource(R.string.new_worktree_create)) } },
        dismissButton = { TextButton(dismiss) { Text(stringResource(android.R.string.cancel)) } },
    )
}
