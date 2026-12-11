package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

private const val MAX_PROMPT_TEXT_BYTES = 4_096

/** True only when a blocked agent should poll `/api/agents/<pane>/prompt`. */
internal fun shouldPollPrompt(agent: Agent?, online: Boolean, unsupported: Boolean): Boolean =
    online && !unsupported && agent?.status == "blocked"

/** Checks whether tapping or submitting `choice` with `text` has everything the prompt needs. */
internal fun canSubmitChoice(choice: PromptChoice, text: String): Boolean =
    !choice.text || (text.isNotBlank() && text.toByteArray(Charsets.UTF_8).size <= MAX_PROMPT_TEXT_BYTES)

/** Summarizes the question lines into one compact heading if available. */
internal fun questionSummary(prompt: AgentPrompt): String =
    prompt.question.joinToString("\n").trim()

/** Encodes a `Choose` payload cleanly without pulling Android `org.json` into pure JVM unit tests. */
internal fun encodeChooseJson(prompt: AgentPrompt, choice: PromptChoice, text: String?): String {
    val q = prompt.question.joinToString(",") { "\"${escapeJson(it)}\"" }
    val base = "{\"question\":[$q],\"number\":${choice.number},\"label\":\"${escapeJson(choice.label)}\""
    return if (choice.text && !text.isNullOrBlank()) {
        "$base,\"text\":\"${escapeJson(text)}\"}"
    } else {
        "$base}"
    }
}

private fun escapeJson(value: String): String = buildString(value.length) {
    for (c in value) {
        when (c) {
            '\\' -> append("\\\\")
            '"' -> append("\\\"")
            '\n' -> append("\\n")
            '\r' -> append("\\r")
            '\t' -> append("\\t")
            else -> if (c.code < 0x20) append("\\u%04x".format(c.code)) else append(c)
        }
    }
}

@Composable
fun QuestionCard(
    prompt: AgentPrompt,
    busy: Boolean,
    onChoose: (PromptChoice, String?) -> Unit,
    modifier: Modifier = Modifier,
) {
    var textChoice by remember(prompt) { mutableStateOf<PromptChoice?>(null) }
    var typed by remember(prompt) { mutableStateOf("") }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 6.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(Palette.surfaceContainer)
            .border(1.dp, Palette.warn.copy(alpha = 0.45f), RoundedCornerShape(14.dp))
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Dot(Palette.warn)
            Text(
                stringResource(R.string.question_title),
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.SemiBold,
                color = Palette.warn,
                modifier = Modifier.weight(1f),
            )
            if (busy) {
                CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp, color = Palette.warn)
            }
        }
        val summary = questionSummary(prompt)
        if (summary.isNotEmpty()) {
            Text(
                summary,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
                color = Palette.text,
            )
        }
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            prompt.choices.forEachIndexed { index, choice ->
                val isCursor = index == prompt.selected
                val isTextOpen = textChoice?.number == choice.number
                val shape = RoundedCornerShape(10.dp)
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clip(shape)
                        .background(
                            when {
                                isTextOpen -> Palette.accent.copy(alpha = 0.14f)
                                isCursor -> Palette.raised
                                else -> Palette.surfaceContainer
                            },
                        )
                        .border(
                            1.dp,
                            if (isTextOpen || isCursor) Palette.accent.copy(alpha = 0.45f) else Palette.line,
                            shape,
                        )
                        .clickable(enabled = !busy) {
                            if (choice.text) {
                                textChoice = if (isTextOpen) null else choice
                            } else {
                                onChoose(choice, null)
                            }
                        }
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            "${choice.number}. ${choice.label}",
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = if (isCursor || isTextOpen) FontWeight.SemiBold else FontWeight.Medium,
                            color = if (isTextOpen) Palette.accent else Palette.text,
                            modifier = Modifier.weight(1f),
                        )
                        if (isCursor) {
                            Text(
                                stringResource(R.string.question_selected),
                                style = MaterialTheme.typography.labelSmall,
                                color = Palette.muted,
                            )
                        }
                    }
                    choice.detail?.let { detail ->
                        Spacer(Modifier.height(2.dp))
                        Text(detail, style = MaterialTheme.typography.labelSmall, color = Palette.muted)
                    }
                }
            }
        }
        textChoice?.let { active ->
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedTextField(
                    value = typed,
                    onValueChange = { typed = it },
                    modifier = Modifier.weight(1f),
                    placeholder = { Text(stringResource(R.string.question_type_hint)) },
                    singleLine = true,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = Palette.accent,
                        unfocusedBorderColor = Palette.line,
                        focusedTextColor = Palette.text,
                        unfocusedTextColor = Palette.text,
                    ),
                )
                Button(
                    onClick = { onChoose(active, typed.trim()) },
                    enabled = !busy && canSubmitChoice(active, typed),
                    colors = ButtonDefaults.buttonColors(containerColor = Palette.accent, contentColor = Palette.canvas),
                ) {
                    Text(stringResource(R.string.question_submit))
                }
            }
        }
    }
}
