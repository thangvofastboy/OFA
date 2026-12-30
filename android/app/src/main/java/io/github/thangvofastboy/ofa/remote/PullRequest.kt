package io.github.thangvofastboy.ofa.remote

import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import org.json.JSONObject
import java.net.URI

/** How long the card waits between asks, while it is shown and the app is in front; longer while asks keep failing. */
internal val PR_STEPS_MS = longArrayOf(30_000, 60_000, 120_000)

/** The longest log link the app will open; the computer keeps no longer one. */
private const val MAX_LINK = 512

enum class CheckOutcome { Passed, Failed, Pending, Skipped }

/** One check as the computer reports it; `url` is its page, `hasLog` whether the computer reads its Actions log. */
data class PullRequestCheck(val name: String, val outcome: CheckOutcome, val url: String?, val hasLog: Boolean = false)

/** How many checks ended each way: all of them, though the list may be cut short. */
data class CheckCounts(val passed: Int, val failed: Int, val pending: Int, val skipped: Int) {
    val total: Int get() = passed + failed + pending + skipped
}

/** The focused workspace's pull request as `GET /api/pr` reports it. */
data class PullRequestView(
    val number: Long,
    val title: String,
    /** `open`, `draft`, `merged` or `closed`. */
    val state: String,
    val head: String,
    val counts: CheckCounts,
    val checks: List<PullRequestCheck>,
    /** More checks exist than `checks` lists. */
    val truncated: Boolean,
    /** The head commit a merge names; empty from an older OFA. */
    val headOid: String = "",
    /** `merge`, `squash` or `rebase`, as the repository allows, in GitHub's order. */
    val mergeMethods: List<String> = emptyList(),
    val mergeable: Boolean = false,
    /** Why it cannot be merged now, as a code (`review_required`, `conflicts`...). */
    val mergeBlock: String? = null,
    /** Whether the computer lets this phone merge (`allow_merge`). */
    val allowMerge: Boolean = false,
)

private fun outcomeOf(name: String?): CheckOutcome = when (name) {
    "passed" -> CheckOutcome.Passed
    "failed" -> CheckOutcome.Failed
    "skipped" -> CheckOutcome.Skipped
    else -> CheckOutcome.Pending
}

/** Null for the empty object an answer of `null` becomes: there is no pull request. */
internal fun JSONObject.toPullRequest(): PullRequestView? {
    val number = long("number") ?: return null
    val counts = optJSONObject("counts")
    val listed = optJSONArray("checks")
    val checks = buildList {
        for (index in 0 until (listed?.length() ?: 0)) {
            val check = listed?.optJSONObject(index) ?: continue
            add(
                PullRequestCheck(
                    check.text("name").orEmpty(),
                    outcomeOf(check.text("outcome")),
                    check.text("url"),
                    hasLog = check.optBoolean("log"),
                ),
            )
        }
    }
    return PullRequestView(
        number = number,
        title = text("title").orEmpty(),
        state = text("state") ?: "open",
        head = text("head").orEmpty(),
        counts = CheckCounts(
            passed = counts?.optInt("passed") ?: 0,
            failed = counts?.optInt("failed") ?: 0,
            pending = counts?.optInt("pending") ?: 0,
            skipped = counts?.optInt("skipped") ?: 0,
        ),
        checks = checks,
        truncated = optBoolean("checks_truncated"),
        headOid = text("head_oid").orEmpty(),
        mergeMethods = optJSONArray("merge_methods")?.let { methods ->
            (0 until methods.length()).mapNotNull { methods.optString(it).takeIf { name -> name in MERGE_METHODS } }
        }.orEmpty(),
        mergeable = optBoolean("mergeable"),
        mergeBlock = text("merge_block"),
        allowMerge = optBoolean("allow_merge"),
    )
}

/** The merge methods this app knows how to name; anything else is left out. */
private val MERGE_METHODS = setOf("merge", "squash", "rebase")

/**
 * A log link the app may open, or null. Only a plain https address: a link in
 * a check is remote text, so `http:`, `intent:`, `javascript:` and the like,
 * an address with a login in it, and one that is long or holds spaces or
 * control characters are all refused.
 */
fun safeLogUrl(url: String?): String? {
    if (url == null || url.length > MAX_LINK || url.any { it.isWhitespace() || it.isISOControl() }) return null
    val parsed = runCatching { URI(url) }.getOrNull() ?: return null
    if (parsed.scheme != "https" || parsed.host.isNullOrEmpty() || parsed.rawUserInfo != null) return null
    return url
}

/** "✓ 12 / ✗ 1 / ⏳ 2": the counts that are not zero, skipped checks left out. Null with none. */
fun checkSummary(counts: CheckCounts): String? {
    val parts = listOfNotNull(
        counts.passed.takeIf { it > 0 }?.let { "✓ $it" },
        counts.failed.takeIf { it > 0 }?.let { "✗ $it" },
        counts.pending.takeIf { it > 0 }?.let { "⏳ $it" },
    )
    return parts.joinToString(" / ").ifEmpty { null }
}

/** "PR #123 · feat/x"; the branch is left out when the computer sent none. */
fun cardHeading(pr: PullRequestView): String =
    if (pr.head.isEmpty()) "PR #${pr.number}" else "PR #${pr.number} · ${pr.head}"

/** The checks to list: a failed one with a usable link is the only kind that opens anything. */
fun openableLink(check: PullRequestCheck): String? =
    if (check.outcome == CheckOutcome.Failed) safeLogUrl(check.url) else null

/** The last answer ([pr] null: no pull request), and whether the latest ask failed since. */
data class PullRequestReading(val pr: PullRequestView?, val stale: Boolean)

internal sealed interface PullRequestAnswer {
    /** The pull request, or none. */
    class Found(val pr: PullRequestView?) : PullRequestAnswer

    /** An older OFA, with no such route: not worth asking again. */
    data object Missing : PullRequestAnswer

    data object Failed : PullRequestAnswer
}

internal suspend fun askPullRequest(api: Api): PullRequestAnswer = try {
    PullRequestAnswer.Found(api.pullRequest())
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (error: ApiError) {
    if (error.status == 404) PullRequestAnswer.Missing else PullRequestAnswer.Failed
} catch (_: Exception) {
    PullRequestAnswer.Failed
}

/**
 * The pull request, asked every [PR_STEPS_MS] step while the caller is shown and the
 * app is in front. Null until the first answer
 * and after a 404 from an older OFA, which stops the asking. A failed ask keeps
 * the last one but marks it stale, so it never looks current.
 */
@Composable
fun rememberPullRequest(api: Api, online: Boolean = true): PullRequestReading? {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var reading by remember(api) { mutableStateOf<PullRequestReading?>(null) }
    // `online` coming back starts over: asked at once, at the first step.
    LaunchedEffect(api, lifecycle, online) {
        var missing = false
        var failures = 0
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (!missing) {
                when (val answer = askPullRequest(api)) {
                    is PullRequestAnswer.Found -> {
                        reading = PullRequestReading(answer.pr, stale = false)
                        failures = 0
                    }
                    PullRequestAnswer.Missing -> {
                        missing = true
                        reading = null
                    }
                    PullRequestAnswer.Failed -> {
                        reading = reading?.copy(stale = true)
                        failures++
                    }
                }
                // Offline, the live feed already says so: ask as if every ask failed.
                if (!missing) delay(pollWait(PR_STEPS_MS, if (online) failures else failures + 1))
            }
        }
    }
    return reading
}

@Composable
fun PullRequestCard(reading: PullRequestReading, offline: Boolean, api: Api, secret: String?) {
    val stale = reading.stale || offline
    val pr = reading.pr
    if (pr == null) {
        if (!stale) NoPullRequestCard(api, secret)
        return
    }
    var open by remember(pr.number) { mutableStateOf(false) }
    // The place in the list is how the computer is asked for a log.
    var logIndex by remember(pr.number) { mutableStateOf<Int?>(null) }
    val context = LocalContext.current
    val summary = checkSummary(pr.counts)
    val line = buildAnnotatedString {
        withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(cardHeading(pr)) }
        withStyle(SpanStyle(color = Palette.muted)) { append(" · ") }
        if (summary == null) {
            withStyle(SpanStyle(color = Palette.muted)) { append(stringResource(R.string.pr_no_checks)) }
        } else {
            withStyle(SpanStyle(color = if (pr.counts.failed > 0) Palette.bad else Palette.text)) { append(summary) }
        }
    }
    val expandedLabel = stringResource(if (open) R.string.pr_expanded else R.string.pr_collapsed)
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = Palette.surfaceContainer),
        border = Hairline,
    ) {
        Column {
            Row(
                Modifier.fillMaxWidth()
                    .clickable(role = Role.Button) { open = !open }
                    .semantics { stateDescription = expandedLabel }
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Code, null, Modifier.padding(end = 10.dp).size(20.dp).alpha(if (stale) 0.5f else 1f), tint = Palette.accent)
                Column(Modifier.weight(1f)) {
                    Text(line, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val stateLabel = when (pr.state) {
                        "draft" -> stringResource(R.string.pr_state_draft)
                        "merged" -> stringResource(R.string.pr_state_merged)
                        "closed" -> stringResource(R.string.pr_state_closed)
                        else -> null
                    }
                    val second = listOfNotNull(stateLabel, pr.title.ifEmpty { null }).joinToString(" · ")
                    if (second.isNotEmpty()) {
                        // Open, the title wraps in full; closed, it is one line.
                        Text(second, style = MaterialTheme.typography.labelSmall, color = Palette.muted, maxLines = if (open) Int.MAX_VALUE else 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                if (stale) Text(stringResource(R.string.health_stale), style = MaterialTheme.typography.labelSmall, color = Palette.muted, modifier = Modifier.padding(start = 8.dp))
                Icon(if (open) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore, null, Modifier.size(20.dp), tint = Palette.muted)
            }
            if (open) {
                if (pr.checks.isEmpty()) {
                    Text(stringResource(R.string.pr_no_checks), Modifier.padding(horizontal = 14.dp).padding(bottom = 12.dp), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                }
                pr.checks.forEachIndexed { index, check ->
                    val link = openableLink(check)
                    val (mark, color) = when (check.outcome) {
                        CheckOutcome.Passed -> Icons.Rounded.Check to Palette.good
                        CheckOutcome.Failed -> Icons.Rounded.Close to Palette.bad
                        CheckOutcome.Pending -> Icons.Rounded.Schedule to Palette.warn
                        CheckOutcome.Skipped -> Icons.Rounded.Remove to Palette.muted
                    }
                    val outcome = stringResource(
                        when (check.outcome) {
                            CheckOutcome.Passed -> R.string.pr_check_passed
                            CheckOutcome.Failed -> R.string.pr_check_failed
                            CheckOutcome.Pending -> R.string.pr_check_pending
                            CheckOutcome.Skipped -> R.string.pr_check_skipped
                        },
                    )
                    Row(
                        Modifier.fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .then(
                                when {
                                    check.hasLog -> Modifier.clickable(role = Role.Button) { logIndex = index }
                                    link == null -> Modifier
                                    else -> Modifier.clickable(role = Role.Button) {
                                        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, link.toUri())) }
                                    }
                                },
                            )
                            .padding(horizontal = 14.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(mark, outcome, Modifier.padding(end = 10.dp).size(18.dp), tint = color)
                        // Whole name: a check's full name is how it is told apart from the others.
                        Text(check.name, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall)
                        if (check.hasLog) {
                            Icon(Icons.Rounded.Description, stringResource(R.string.pr_log_open), Modifier.size(18.dp), tint = Palette.accent)
                        } else if (link != null) {
                            Icon(Icons.AutoMirrored.Rounded.OpenInNew, stringResource(R.string.open_outside), Modifier.size(18.dp), tint = Palette.accent)
                        }
                    }
                }
                if (pr.truncated) {
                    Text(stringResource(R.string.pr_more_checks), Modifier.padding(horizontal = 14.dp).padding(bottom = 12.dp), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                }
                if (mergeOffered(pr)) MergeSection(api, pr, stale)
                if (!stale) {
                    var note by remember(pr.number) { mutableStateOf<String?>(null) }
                    GitPrActionsSection(api, secret, hasPr = true) { note = it }
                    note?.let {
                        Text(it, Modifier.padding(horizontal = 14.dp).padding(bottom = 10.dp), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                    }
                }
            }
        }
    }
    logIndex?.let { index ->
        pr.checks.getOrNull(index)?.let { check ->
            CheckLogDialog(api, secret, index, check.name, safeLogUrl(check.url)) { logIndex = null }
        }
    }
}

/** Commit, push and create are wanted before there is a pull request. */
@Composable
private fun NoPullRequestCard(api: Api, secret: String?) {
    var note by remember { mutableStateOf<String?>(null) }
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = Palette.surfaceContainer),
        border = Hairline,
    ) {
        GitPrActionsSection(api, secret, hasPr = false) { note = it }
        note?.let {
            Text(it, Modifier.padding(horizontal = 14.dp).padding(bottom = 10.dp), style = MaterialTheme.typography.labelSmall, color = Palette.muted)
        }
    }
}
