package io.github.thangvofastboy.ofa.remote

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import org.json.JSONObject

/** Clean plain-text excerpt from a failed GitHub Actions check job log. */
data class CheckLogExcerpt(
    val check: String,
    val excerpt: String,
    val truncated: Boolean,
)

internal fun JSONObject.toCheckLogExcerpt(): CheckLogExcerpt = CheckLogExcerpt(
    check = text("check").orEmpty(),
    excerpt = text("excerpt").orEmpty(),
    truncated = optBoolean("truncated"),
)

private sealed interface LogState {
    data object Loading : LogState
    data class Ready(val log: CheckLogExcerpt) : LogState
    data class Error(val message: String) : LogState
}

@Composable
fun PrLogDialog(
    index: Int,
    check: PullRequestCheck,
    api: Api,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val externalUrl = safeLogUrl(check.url)
    var state by remember(index, check) { mutableStateOf<LogState>(LogState.Loading) }

    LaunchedEffect(index, check) {
        state = LogState.Loading
        state = try {
            LogState.Ready(api.prCheckLog(index))
        } catch (error: ApiError) {
            LogState.Error(error.message ?: "Unable to load check log")
        } catch (error: Exception) {
            LogState.Error(error.message ?: "Unable to load check log")
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = {
            Text(
                check.name.ifEmpty { stringResource(R.string.pr_log_title) },
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                fontWeight = FontWeight.SemiBold,
            )
        },
        text = {
            when (val current = state) {
                LogState.Loading -> {
                    Row(
                        Modifier.fillMaxWidth().padding(vertical = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = Palette.accent)
                        Text(stringResource(R.string.pr_log_loading), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                    }
                }
                is LogState.Error -> {
                    Text(current.message, style = MaterialTheme.typography.bodySmall, color = Palette.bad)
                }
                is LogState.Ready -> {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (current.log.truncated) {
                            Text(
                                stringResource(R.string.pr_log_truncated),
                                style = MaterialTheme.typography.labelSmall,
                                color = Palette.muted,
                            )
                        }
                        Box(
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = 120.dp, max = 360.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(Palette.surfaceContainer)
                                .padding(10.dp)
                                .verticalScroll(rememberScrollState())
                                .horizontalScroll(rememberScrollState()),
                        ) {
                            Text(
                                current.log.excerpt.ifEmpty { stringResource(R.string.pr_log_empty) },
                                fontFamily = FontFamily.Monospace,
                                fontSize = 11.sp,
                                lineHeight = 16.sp,
                                color = Palette.text,
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.close))
            }
        },
        dismissButton = if (externalUrl != null) {
            {
                TextButton(onClick = {
                    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, externalUrl.toUri())) }
                }) {
                    Text(stringResource(R.string.open_outside))
                }
            }
        } else {
            null
        },
    )
}
