package io.github.thangvofastboy.ofa.remote

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.util.Base64
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

internal const val MAX_INLINE_SCREENSHOT_BASE64 = 246_000

internal fun browserListArgs(): List<String> = listOf("browser", "list")

internal fun browserBackArgs(id: Long): List<String>? =
    if (id > 0L) listOf("browser", "back", id.toString()) else null

internal fun browserForwardArgs(id: Long): List<String>? =
    if (id > 0L) listOf("browser", "forward", id.toString()) else null

internal fun browserTextArgs(id: Long): List<String>? =
    if (id > 0L) listOf("browser", "text", id.toString()) else null

internal fun browserCloseArgs(id: Long): List<String>? =
    if (id > 0L) listOf("browser", "close", id.toString()) else null

internal fun browserScreenshotArgs(id: Long): List<String>? =
    if (id > 0L) listOf("browser", "screenshot", id.toString()) else null

internal fun browserNavigateArgs(id: Long, url: String): List<String>? {
    if (id <= 0L || url.any { it.isISOControl() }) return null
    val trimmed = url.trim()
    if (trimmed.isEmpty() || trimmed.length > 2048 || trimmed.startsWith('-')) return null
    return listOf("browser", "navigate", id.toString(), trimmed)
}

data class PcBrowserTabRow(val id: Long, val title: String, val location: String?, val workspace: String)
data class PcBrowserScreenshot(val tabId: Long, val mime: String, val bytes: ByteArray)

internal fun parseBrowserTabs(list: JSONArray): List<PcBrowserTabRow> = buildList {
    for (i in 0 until list.length()) {
        val obj = list.optJSONObject(i) ?: continue
        val id = obj.optLong("id", 0L)
        if (id <= 0L) continue
        add(
            PcBrowserTabRow(
                id = id,
                title = obj.optString("title", "Tab $id").ifBlank { "Tab $id" },
                location = obj.optString("location").takeIf { it.isNotBlank() && it != "null" },
                workspace = obj.optString("workspace", ""),
            ),
        )
    }
}

internal fun parseBrowserText(json: JSONObject): String = json.optString("text", "")

internal fun parseBrowserScreenshot(json: JSONObject): PcBrowserScreenshot? {
    val tab = json.optLong("tab", 0L)
    val mime = json.optString("mime", "")
    val b64 = json.optString("data_base64", "")
    if (tab <= 0L || mime != "image/png" || b64.isEmpty() || b64.length > MAX_INLINE_SCREENSHOT_BASE64) {
        return null
    }
    val bytes = runCatching { Base64.getDecoder().decode(b64) }.getOrNull() ?: return null
    if (bytes.isEmpty()) return null
    return PcBrowserScreenshot(tab, mime, bytes)
}

/** Remote controls for the computer's open browser tabs (list, navigate, back/forward, text, screenshot, close). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PcBrowserTabsSection(api: Api, secret: String?, say: (String?) -> Unit) {
    val scope = rememberCoroutineScope()
    var tabs by remember { mutableStateOf<List<PcBrowserTabRow>>(emptyList()) }
    var refreshTick by remember { mutableIntStateOf(0) }
    var loading by remember { mutableStateOf(true) }
    var loadNote by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var navigateTab by remember { mutableStateOf<PcBrowserTabRow?>(null) }
    var navigateUrl by remember { mutableStateOf("") }
    var shownText by remember { mutableStateOf<Pair<String, String>?>(null) }
    var shownShot by remember { mutableStateOf<Pair<String, PcBrowserScreenshot>?>(null) }
    val unsupportedShot = stringResource(R.string.browser_screenshot_empty)

    LaunchedEffect(api, refreshTick) {
        loading = true
        loadNote = null
        try {
            val reply = runControl(api, browserListArgs(), secret)
            if (reply !is Relayed.Ran) loadNote = relayedNote(reply)
            (reply as? Relayed.Ran)?.list?.let { tabs = parseBrowserTabs(it) }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            loadNote = error.message
            say(error.message)
        } finally {
            loading = false
        }
    }

    fun send(words: List<String>, onRan: (Relayed.Ran) -> Unit = { refreshTick++ }) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                when (val reply = runControl(api, words, secret)) {
                    is Relayed.Ran -> onRan(reply)
                    else -> relayedNote(reply)?.let(say)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                say(error.message)
            } finally {
                busy = false
            }
        }
    }

    Column(Modifier.fillMaxWidth().padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.browser_pc_tabs),
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = { refreshTick++ }, enabled = !busy) {
                Text(stringResource(R.string.refresh))
            }
        }
        LoadStatus(loading, loadNote)
        if (tabs.isEmpty()) {
            Text(stringResource(if (loading) R.string.relay_loading else R.string.browser_pc_tabs_empty), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        } else {
            tabs.forEach { tab ->
                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = Palette.raised,
                    shape = RoundedCornerShape(14.dp),
                ) {
                    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(tab.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        tab.location?.let {
                            Text(it, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace), color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            GlassChip(stringResource(R.string.browser_nav_back), { browserBackArgs(tab.id)?.let(::send) })
                            GlassChip(stringResource(R.string.browser_nav_forward), { browserForwardArgs(tab.id)?.let(::send) })
                            GlassChip(stringResource(R.string.browser_nav_go), { navigateUrl = tab.location.orEmpty(); navigateTab = tab })
                            GlassChip(stringResource(R.string.browser_read_text), {
                                browserTextArgs(tab.id)?.let { args ->
                                    send(args) { shownText = tab.title to parseBrowserText(it.output) }
                                }
                            })
                            GlassChip(stringResource(R.string.browser_screenshot), {
                                browserScreenshotArgs(tab.id)?.let { args ->
                                    send(args) {
                                        val shot = parseBrowserScreenshot(it.output)
                                        if (shot != null) shownShot = tab.title to shot else say(unsupportedShot)
                                    }
                                }
                            })
                            GlassChip(stringResource(R.string.close), { browserCloseArgs(tab.id)?.let(::send) })
                        }
                    }
                }
            }
        }
    }

    navigateTab?.let { tab ->
        AlertDialog(
            onDismissRequest = { navigateTab = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(stringResource(R.string.browser_nav_go)) },
            text = {
                OutlinedTextField(
                    value = navigateUrl,
                    onValueChange = { navigateUrl = it },
                    label = { Text(stringResource(R.string.browser_url_hint)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            dismissButton = { TextButton(onClick = { navigateTab = null }) { Text(stringResource(R.string.cancel)) } },
            confirmButton = {
                val args = browserNavigateArgs(tab.id, navigateUrl)
                Button(
                    onClick = {
                        navigateTab = null
                        args?.let(::send)
                    },
                    enabled = args != null && !busy,
                ) { Text(stringResource(R.string.browser_nav_go)) }
            },
        )
    }

    shownText?.let { (title, text) ->
        AlertDialog(
            onDismissRequest = { shownText = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            text = { Text(text.ifBlank { "…" }, style = MaterialTheme.typography.bodySmall, modifier = Modifier.heightIn(max = 360.dp).verticalScroll(rememberScrollState())) },
            confirmButton = { OutlinedButton(onClick = { shownText = null }) { Text(stringResource(R.string.close)) } },
        )
    }

    shownShot?.let { (title, shot) ->
        val bitmap = remember(shot) { BitmapFactory.decodeByteArray(shot.bytes, 0, shot.bytes.size)?.asImageBitmap() }
        AlertDialog(
            onDismissRequest = { shownShot = null },
            containerColor = Palette.raised,
            shape = Popup.shape,
            title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            text = {
                if (bitmap != null) {
                    Image(bitmap, contentDescription = title, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxWidth().heightIn(max = 360.dp))
                } else {
                    Text(unsupportedShot, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
                }
            },
            confirmButton = { OutlinedButton(onClick = { shownShot = null }) { Text(stringResource(R.string.close)) } },
        )
    }
}
