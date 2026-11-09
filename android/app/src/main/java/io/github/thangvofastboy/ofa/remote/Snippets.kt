package io.github.thangvofastboy.ofa.remote

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.rounded.BookmarkAdd
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import org.json.JSONArray

const val MAX_SNIPPETS = 50
const val MAX_SNIPPET = 2000

/** Texts the user keeps to put in the input again, newest first, kept on this phone. */
class SnippetStore(context: Context) {
    private val prefs = context.getSharedPreferences("snippets", Context.MODE_PRIVATE)

    fun load(): List<String> {
        val array = runCatching { JSONArray(prefs.getString("list", "[]")) }.getOrElse { JSONArray() }
        // Distinct: the list keys rows by the text, and a repeat would crash it.
        return List(array.length()) { array.optString(it) }.filter { it.isNotBlank() }.distinct()
    }

    fun save(snippets: List<String>) {
        prefs.edit { putString("list", JSONArray(snippets).toString()) }
    }
}

/** `snippets` with `text` first; a text already kept moves to the top instead of repeating. */
fun List<String>.keeping(text: String): List<String> {
    val kept = text.trim().take(MAX_SNIPPET)
    if (kept.isEmpty()) return this
    return (listOf(kept) + filter { it != kept }).take(MAX_SNIPPETS)
}

/**
 * The kept texts: a tap puts one in the input, the arrow sends it at once.
 * What the input holds now can be kept with one tap, or a new text typed in.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SnippetsSheet(
    snippets: List<String>,
    current: String,
    fill: (String) -> Unit,
    send: (String) -> Unit,
    change: (List<String>) -> Unit,
    dismiss: () -> Unit,
) {
    var adding by remember { mutableStateOf("") }
    ModalBottomSheet(onDismissRequest = dismiss, containerColor = Popup.sheetColor, shape = Popup.sheetShape) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.snippets), style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                if (current.isNotBlank()) {
                    TextButton(onClick = { change(snippets.keeping(current)) }) {
                        Icon(Icons.Rounded.BookmarkAdd, null, Modifier.size(18.dp))
                        Spacer(Modifier.size(6.dp))
                        Text(stringResource(R.string.snippet_keep_input))
                    }
                }
            }
            Spacer(Modifier.size(8.dp))
            if (snippets.isEmpty()) {
                Text(
                    stringResource(R.string.snippets_empty),
                    style = MaterialTheme.typography.bodySmall,
                    color = Palette.muted,
                    modifier = Modifier.padding(vertical = 12.dp),
                )
            }
            LazyColumn(Modifier.heightIn(max = 360.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(snippets, key = { it }) { text ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .glass(MaterialTheme.shapes.small, Palette.raised, 2.dp)
                            .clickable { fill(text) }
                            .padding(start = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text,
                            fontFamily = FontFamily.Monospace,
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 3,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f).padding(vertical = 10.dp),
                        )
                        IconButton(onClick = { send(text) }) {
                            Icon(Icons.AutoMirrored.Filled.Send, stringResource(R.string.send), tint = Palette.accent)
                        }
                        IconButton(onClick = { change(snippets - text) }) {
                            Icon(Icons.Default.Delete, stringResource(R.string.remove), tint = Palette.muted)
                        }
                    }
                }
            }
            Spacer(Modifier.size(8.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    adding, { adding = it.take(MAX_SNIPPET) }, Modifier.weight(1f),
                    placeholder = { Text(stringResource(R.string.snippet_add)) },
                    maxLines = 3,
                )
                IconButton(onClick = { change(snippets.keeping(adding)); adding = "" }, enabled = adding.isNotBlank()) {
                    Icon(Icons.Default.Add, stringResource(R.string.snippet_add))
                }
            }
            Spacer(Modifier.size(16.dp))
        }
    }
}
