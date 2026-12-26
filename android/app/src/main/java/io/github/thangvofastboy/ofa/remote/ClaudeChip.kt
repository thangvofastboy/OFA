package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DataUsage
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.SupportAgent
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Claude's status line in its parts. */
data class ClaudeLine(val model: String, val effort: String?, val advisor: String?, val context: String?)

/** `Opus 5.5 · medium · advisor Fable · ctx 515k` as its parts; extra unlabelled parts join the effort. */
fun claudeLine(label: String): ClaudeLine {
    val parts = label.split(" · ").map { it.trim() }.filter { it.isNotEmpty() }
    val advisor = parts.firstOrNull { it.startsWith("advisor ") }
    val context = parts.firstOrNull { it.startsWith("ctx ") }
    val rest = parts.filter { it != advisor && it != context }
    return ClaudeLine(
        model = rest.firstOrNull().orEmpty(),
        effort = rest.drop(1).joinToString(" · ").ifEmpty { null },
        advisor = advisor?.removePrefix("advisor "),
        context = context?.removePrefix("ctx "),
    )
}

/**
 * Claude's model, effort, advisor and context behind one icon, so the header
 * keeps its room for the agents; the menu shows them and opens Claude's pickers.
 */
@Composable
fun ClaudeMenu(
    label: String?,
    expanded: Boolean,
    setExpanded: (Boolean) -> Unit,
    size: Dp = 32.dp,
    endPadding: Dp = 4.dp,
    run: (String) -> Unit,
) {
    val line = label?.let(::claudeLine)
    Box(Modifier.padding(end = endPadding)) {
        GlassIconButton(Icons.Rounded.Tune, stringResource(R.string.model), { setExpanded(true) }, size = size)
        val modelLabel = stringResource(R.string.model)
        val effortLabel = stringResource(R.string.effort)
        val advisorLabel = stringResource(R.string.advisor)
        val contextLabel = stringResource(R.string.context_size)
        TintedMenu(expanded = expanded, onDismissRequest = { setExpanded(false) }) {
            if (line != null) {
                line.model.ifEmpty { null }?.let { info(Icons.Rounded.Psychology, "$modelLabel: $it") }
                line.effort?.let { info(Icons.Rounded.Speed, "$effortLabel: $it") }
                line.advisor?.let { info(Icons.Rounded.SupportAgent, "$advisorLabel: $it") }
                line.context?.let { info(Icons.Rounded.DataUsage, "$contextLabel: $it") }
                divider()
            }
            item(R.string.change_model, Icons.Rounded.Psychology) { run("/model") }
            item(R.string.change_advisor, Icons.Rounded.SupportAgent) { run("/advisor") }
        }
    }
}
