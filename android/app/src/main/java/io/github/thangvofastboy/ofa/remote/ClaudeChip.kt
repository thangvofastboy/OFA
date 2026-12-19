package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DataUsage
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.SupportAgent
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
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
        SaasMenu(expanded = expanded, onDismissRequest = { setExpanded(false) }) {
            @Composable
            fun detail(icon: ImageVector, name: Int, value: String?) {
                value ?: return
                DropdownMenuItem(
                    text = { Text("${stringResource(name)}: $value") },
                    leadingIcon = { Icon(icon, null, tint = Palette.accent) },
                    onClick = {},
                    enabled = false,
                )
            }
            if (line != null) {
                detail(Icons.Rounded.Psychology, R.string.model, line.model.ifEmpty { null })
                detail(Icons.Rounded.Speed, R.string.effort, line.effort)
                detail(Icons.Rounded.SupportAgent, R.string.advisor, line.advisor)
                detail(Icons.Rounded.DataUsage, R.string.context_size, line.context)
                HorizontalDivider()
            }
            DropdownMenuItem(
                text = { Text(stringResource(R.string.change_model)) },
                leadingIcon = { Icon(Icons.Rounded.Psychology, null, tint = Palette.muted) },
                onClick = { setExpanded(false); run("/model") },
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.change_advisor)) },
                leadingIcon = { Icon(Icons.Rounded.SupportAgent, null, tint = Palette.muted) },
                onClick = { setExpanded(false); run("/advisor") },
            )
        }
    }
}
