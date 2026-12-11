package io.github.thangvofastboy.ofa.remote

import android.content.Intent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import kotlinx.coroutines.CancellationException
import org.json.JSONObject

/** The most of an excerpt shown; the computer sends at most 8 KiB. */
private const val MAX_EXCERPT_CHARS = 16 * 1024

/** A check's log as `GET /api/pr/log/<index>` reports it: its end, up to its last error. */
data class CheckLog(val check: String, val excerpt: String, val truncated: Boolean)

/** Remote text: kept as plain text and bounded, never turned into links. */
internal fun JSONObject.toCheckLog() = CheckLog(
    check = text("check").orEmpty(),
    excerpt = text("excerpt").orEmpty().take(MAX_EXCERPT_CHARS),
    truncated = optBoolean("truncated"),
)

/** What the log dialog shows: still reading, the log, or why there is none. */
internal sealed interface LogState {
    data object Loading : LogState
    data class Shown(val log: CheckLog) : LogState
    data class Failed(val message: Int) : LogState
}

/** Why a log could not be read, as the dialog says it. */
internal fun logFailure(error: Throwable): Int = when {
    error !is ApiError -> R.string.pr_log_failed
    error.status == 404 -> R.string.pr_log_none
    error.code == "github" -> R.string.pr_log_github
    error.code == "busy" -> R.string.pr_log_busy
    // The computer gates a log as it does the terminal.
    error.code == "terminal_disabled" || error.code == "terminal_secret" || error.code == "terminal_network" -> R.string.pr_log_terminal
    else -> R.string.pr_log_failed
}

/**
 * The end of check `index`'s log, read when the dialog opens. A failure is
 * shown, not retried; `link` is the check's own page, offered beside it.
 */
@Composable
fun CheckLogDialog(api: Api, secret: String?, index: Int, name: String, link: String?, dismiss: () -> Unit) {
    var state by remember(index) { mutableStateOf<LogState>(LogState.Loading) }
    LaunchedEffect(api, index) {
        state = try {
            LogState.Shown(api.pullRequestLog(index, secret))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            LogState.Failed(logFailure(error))
        }
    }
    val context = LocalContext.current
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        // The computer names the check it read: the list may have changed since it was shown.
        title = {
            val read = (state as? LogState.Shown)?.log?.check?.ifEmpty { null }
            Text(read ?: name, maxLines = 2, overflow = TextOverflow.Ellipsis)
        },
        text = {
            when (val now = state) {
                LogState.Loading -> CircularProgressIndicator(Modifier.size(24.dp))
                is LogState.Failed -> Text(stringResource(now.message), color = Palette.muted)
                is LogState.Shown -> Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState())) {
                    if (now.log.truncated) {
                        Text(
                            stringResource(R.string.pr_log_truncated),
                            Modifier.padding(bottom = 6.dp),
                            style = MaterialTheme.typography.labelSmall,
                            color = Palette.muted,
                        )
                    }
                    SelectionContainer {
                        Text(
                            now.log.excerpt.ifEmpty { stringResource(R.string.pr_log_empty) },
                            style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                        )
                    }
                }
            }
        },
        dismissButton = link?.let { url ->
            @Composable {
                TextButton(onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, url.toUri())) } }) {
                    Text(stringResource(R.string.open_outside))
                }
            }
        },
        confirmButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.close)) } },
    )
}
