// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-remote-control/src/web/prompt.rs
// (the phone's question contract, commit 8f833ae4f). Changes: a Compose card above the input instead of
// the web page's sheet; an OFA without the route keeps the number chips.
package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject

/** One choice of an agent's menu, as the computer read it. `text`: it takes typed words. */
data class QuestionChoice(val number: Int, val label: String, val detail: String?, val text: Boolean)

/** The numbered menu an agent waits on: what it asks, its choices, and the highlighted one's index. */
data class AgentQuestion(val question: List<String>, val choices: List<QuestionChoice>, val selected: Int)

/** The longest typed answer the computer takes, in UTF-8 bytes. */
internal const val MAX_ANSWER_BYTES = 4 * 1024

/** How long the screen must hold still before its question is read, so a redraw does not ask each frame. */
private const val SETTLE_MS = 300L

internal fun questionPath(paneId: String): String? =
    paneId.takeIf { PANE_ID.matches(it) }?.let { "/api/agents/$it/prompt" }

/** The `prompt` of a `GET /api/agents/<pane>/prompt` answer; null for `{"prompt": null}` or a malformed one. */
internal fun JSONObject.toQuestion(): AgentQuestion? {
    val prompt = optJSONObject("prompt") ?: return null
    val lines = prompt.optJSONArray("question") ?: return null
    val list = prompt.optJSONArray("choices") ?: return null
    val choices = (0 until list.length()).mapNotNull { index ->
        val choice = list.optJSONObject(index) ?: return@mapNotNull null
        val label = choice.text("label") ?: return@mapNotNull null
        QuestionChoice(choice.optInt("number"), label, choice.text("detail"), choice.optBoolean("text"))
    }
    val selected = prompt.optInt("selected", -1)
    if (choices.isEmpty() || selected !in choices.indices) return null
    return AgentQuestion((0 until lines.length()).map { lines.optString(it) }, choices, selected)
}

/** The answer's body: the whole question as shown, so the computer refuses one that changed. */
internal fun answerBody(question: AgentQuestion, choice: QuestionChoice, text: String?): JSONObject =
    JSONObject()
        .put("question", JSONArray(question.question))
        .put("number", choice.number)
        .put("label", choice.label)
        .apply { if (choice.text && text != null) put("text", text) }

/** Whether `text` may go into a choice that takes words: one non-blank line within the computer's limit. */
internal fun answerFits(text: String): Boolean =
    text.isNotBlank() && text.none { it.isISOControl() } && text.toByteArray(Charsets.UTF_8).size <= MAX_ANSWER_BYTES

/**
 * Whether the number chips show on screen `revision`: not on the one an answer was sent from, whose
 * menu the computer has already left though this frame still shows it, so a tap cannot type a stray digit.
 */
internal fun chipsShown(revision: String?, answeredOn: String?): Boolean = answeredOn == null || revision != answeredOn

/** A failure that means the computer's OFA predates the route: the number chips stay for this computer. */
internal fun routeMissing(failure: Throwable): Boolean =
    failure is ApiError && failure.status == 404 && failure.code == "not_found"

/**
 * The question area above the input: the agent's menu as a card when the
 * computer can read it, else `chips`, the older number chips. It asks only
 * while the focused agent is blocked or the screen shows numbered choices.
 * `answer` runs one call at a time with the terminal's error handling and
 * calls `failed` when it fails, which reads the question again.
 */
@Composable
internal fun QuestionArea(
    api: Api,
    secret: String?,
    pane: String?,
    asking: Boolean,
    revision: String?,
    answer: (failed: () -> Unit, act: suspend () -> Unit) -> Unit,
    chips: @Composable () -> Unit,
) {
    var missing by remember(api) { mutableStateOf(false) }
    var shown by remember(api, pane) { mutableStateOf<AgentQuestion?>(null) }
    var again by remember { mutableIntStateOf(0) }
    var answeredOn by remember(api, pane) { mutableStateOf<String?>(null) }
    LaunchedEffect(api, pane, asking, revision, missing, again) {
        if (missing || pane == null || !asking) {
            shown = null
            return@LaunchedEffect
        }
        delay(SETTLE_MS)
        shown = try {
            api.question(pane, secret)
        } catch (failure: CancellationException) {
            throw failure
        } catch (failure: Exception) {
            if (routeMissing(failure)) missing = true
            null
        }
    }
    val question = shown
    if (question == null || pane == null) {
        if (chipsShown(revision, answeredOn)) chips()
        return
    }
    var sending by remember(question) { mutableStateOf(false) }
    QuestionCard(question, sending) { choice, text ->
        sending = true
        val shownOn = revision
        answer({ sending = false; again++ }) {
            api.answer(pane, question, choice, text, secret)
            answeredOn = shownOn
            shown = null
        }
    }
}

@Composable
private fun QuestionCard(question: AgentQuestion, sending: Boolean, choose: (QuestionChoice, String?) -> Unit) {
    var typing by remember(question) { mutableStateOf<QuestionChoice?>(null) }
    var words by remember(question) { mutableStateOf("") }
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp, vertical = 4.dp)
            .glass(MaterialTheme.shapes.medium, Palette.raised, 2.dp)
            .heightIn(max = 320.dp)
            .verticalScroll(rememberScrollState())
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        question.question.forEach { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.text) }
        question.choices.forEachIndexed { index, choice ->
            Column(
                Modifier
                    .fillMaxWidth()
                    .glass(MaterialTheme.shapes.small, if (index == question.selected) Palette.accentSoft else Palette.card, 0.dp)
                    .clickable(enabled = !sending) { if (choice.text) typing = choice else choose(choice, null) }
                    // A one-line choice is still a full-size touch target.
                    .heightIn(min = 48.dp)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.Center,
            ) {
                Text("${choice.number}. ${choice.label}", fontWeight = FontWeight.SemiBold, color = Palette.text)
                choice.detail?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.muted) }
            }
        }
        typing?.let { choice ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    words,
                    { words = it.replace('\n', ' ') },
                    Modifier.weight(1f),
                    placeholder = { Text(stringResource(R.string.question_words_hint)) },
                    singleLine = true,
                )
                Spacer(Modifier.size(6.dp))
                GlassIconButton(
                    Icons.AutoMirrored.Filled.Send,
                    stringResource(R.string.question_send),
                    { if (!sending && answerFits(words)) choose(choice, words) },
                    size = 40.dp,
                )
            }
        }
    }
}
