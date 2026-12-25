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
import androidx.compose.material.icons.rounded.Close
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

/**
 * Where a menu sits among several questions asked at once: the shown one's place from 1 (null when
 * unknown or on the review screen), how many there are, its tab label, and whether this is the review
 * screen that submits every answer.
 */
data class QuestionStep(val index: Int?, val total: Int, val header: String?, val review: Boolean)

/** The numbered menu an agent waits on: what it asks, its choices, the highlighted one's index, and its step. */
data class AgentQuestion(
    val question: List<String>,
    val choices: List<QuestionChoice>,
    val selected: Int,
    val step: QuestionStep? = null,
    /** Seconds until Claude Code continues on its own, when its screen counts down; nothing is sent to stop it. */
    val autoContinueSecs: Int? = null,
)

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
    return AgentQuestion((0 until lines.length()).map { lines.optString(it) }, choices, selected, prompt.optJSONObject("step")?.toStep(),
        prompt.optInt("auto_continue_secs", 0).takeIf { it > 0 },
    )
}

/** A prompt's optional `step`; null when it lacks a positive `total`, as an older computer sends none. */
internal fun JSONObject.toStep(): QuestionStep? {
    val total = optInt("total", 0).takeIf { it > 0 } ?: return null
    val index = optInt("index", 0).takeIf { it in 1..total }
    return QuestionStep(index, total, text("header"), optBoolean("review"))
}

/** What the card says of its place among several questions, or null for a lone one. */
@Composable
private fun stepLabel(step: QuestionStep?): String? = when {
    step == null -> null
    step.review -> stringResource(R.string.question_review)
    step.index != null -> stringResource(R.string.question_step, step.index, step.total)
    else -> null
}

/** How long after an answer the card keeps reading for the next question before giving up. */
private const val NEXT_TRIES = 10
private const val NEXT_MS = 400L

/** The question's lines as the card shows them: a tab bar is told by the step label instead, though it is still sent back. */
internal fun shownLines(question: AgentQuestion): List<String> =
    if (question.step == null) question.question else question.question.filterNot { it.trimStart().startsWith('←') }

/**
 * Whether two reads show the same question: its lines and choices. The highlight is left out, as the
 * same question with the highlight moved is still the question already answered or closed.
 */
internal fun sameQuestion(a: AgentQuestion?, b: AgentQuestion?): Boolean =
    a != null && b != null && a.question == b.question && a.choices == b.choices

/** Whether `now` is still the question just answered: the computer may not have redrawn yet. */
internal fun stillAnswered(answered: AgentQuestion?, now: AgentQuestion?): Boolean = sameQuestion(answered, now)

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
    // The question last answered, kept until a read shows another one, so it is never offered again.
    var answered by remember(api, pane) { mutableStateOf<AgentQuestion?>(null) }
    // The question the person closed: hidden, nothing sent, until another one shows.
    var dismissed by remember(api, pane) { mutableStateOf<AgentQuestion?>(null) }
    // The last card was one of several questions: its number chips would type a digit into the menu.
    var tabbed by remember(api, pane) { mutableStateOf(false) }
    LaunchedEffect(api, pane, asking, revision, missing, again) {
        if (missing || pane == null || !asking) {
            shown = null
            answered = null
            dismissed = null
            tabbed = false
            return@LaunchedEffect
        }
        delay(SETTLE_MS)
        // After an answer the computer may not have redrawn yet, and with several questions the agent
        // stays blocked throughout, so nothing else asks for a new read: read again, a bounded number of
        // times, until the screen moves on. An agent may ask the same again; that is shown in the end.
        var tries = if (answered != null) NEXT_TRIES else 1
        var read: AgentQuestion?
        while (true) {
            read = try {
                api.question(pane, secret)
            } catch (failure: CancellationException) {
                throw failure
            } catch (failure: Exception) {
                if (routeMissing(failure)) missing = true
                null
            }
            tries--
            // A null read mid-redraw is "not yet": nothing else asks again while the agent stays blocked.
            if (answered == null || tries <= 0 || (read != null && !stillAnswered(answered, read))) break
            delay(NEXT_MS)
        }
        answered = null
        if (read != null && !sameQuestion(read, dismissed)) dismissed = null
        read?.let { tabbed = it.step != null }
        shown = read
    }
    val question = shown
    if (question == null || pane == null || sameQuestion(question, dismissed)) {
        if (question == null && answered == null && !tabbed && chipsShown(revision, answeredOn)) chips()
        return
    }
    // Keyed on what sameQuestion compares: a countdown or highlight redraw keeps a POST's state.
    var sending by remember(question.question, question.choices) { mutableStateOf(false) }
    QuestionCard(question, sending, close = { dismissed = question }) { choice, text ->
        sending = true
        val shownOn = revision
        answer({ sending = false; again++ }) {
            api.answer(pane, question, choice, text, secret)
            answeredOn = shownOn
            answered = question
            shown = null
            again++
        }
    }
}

@Composable
private fun QuestionCard(
    question: AgentQuestion,
    sending: Boolean,
    close: () -> Unit,
    choose: (QuestionChoice, String?) -> Unit,
) {
    var typing by remember(question.question, question.choices) { mutableStateOf<QuestionChoice?>(null) }
    var words by remember(question.question, question.choices) { mutableStateOf("") }
    // Counted down here from the read: a chat reads the question once, so the computer's own count
    // would stand still. Each new read starts it again from the computer's figure.
    var left by remember(question.question, question.choices, question.autoContinueSecs) {
        mutableStateOf(question.autoContinueSecs ?: 0)
    }
    LaunchedEffect(question.question, question.choices, question.autoContinueSecs) {
        while (left > 0) {
            delay(1_000L)
            left--
        }
    }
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
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stepLabel(question.step).orEmpty(),
                Modifier.weight(1f),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.muted,
            )
            // Only hides the card: no key reaches the agent, which still waits on the computer.
            GlassIconButton(Icons.Rounded.Close, stringResource(R.string.question_close), close, size = 32.dp)
        }
        // Claude Code's own countdown: shown so the person knows, never stopped by a key from here.
        if (left > 0) {
            Text(stringResource(R.string.question_auto_continue, left), style = MaterialTheme.typography.labelSmall, color = Palette.warn)
        }
        shownLines(question).forEach { Text(it, style = MaterialTheme.typography.bodySmall, color = Palette.text) }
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
