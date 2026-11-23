package io.github.thangvofastboy.ofa.remote

import androidx.compose.foundation.layout.width
import androidx.compose.ui.semantics.Role
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.ExpandLess
import android.os.Build
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.SmartToy
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import kotlinx.coroutines.launch

// The server's MAX_NAME for a phone's name, in characters.
private const val MAX_NAME = 40

/** The canvas with two soft glows of the accent behind it, for the connect screens. */
@Composable
internal fun Glow(content: @Composable BoxScope.() -> Unit) {
    val accent = Palette.accent
    val second = Palette.good
    Box(
        Modifier
            .fillMaxSize()
            .background(Palette.canvas)
            .drawBehind {
                drawCircle(
                    Brush.radialGradient(listOf(accent.copy(alpha = 0.28f), Color.Transparent), Offset(size.width * 0.15f, size.height * 0.08f), size.width * 0.9f),
                    radius = size.width * 0.9f,
                    center = Offset(size.width * 0.15f, size.height * 0.08f),
                )
                drawCircle(
                    Brush.radialGradient(listOf(second.copy(alpha = 0.12f), Color.Transparent), Offset(size.width * 0.95f, size.height * 0.85f), size.width * 0.8f),
                    radius = size.width * 0.8f,
                    center = Offset(size.width * 0.95f, size.height * 0.85f),
                )
            },
        content = content,
    )
}

/** OFA's icon beside the screen's title and a line under it: compact, so the screen's own controls stay in view. */
@Composable
private fun Hero(title: String, subtitle: String) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier
                .size(52.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(Palette.surfaceContainerHigh)
                .border(Hairline, RoundedCornerShape(16.dp)),
            contentAlignment = Alignment.Center,
        ) {
            // The PNG layer: ic_launcher is an adaptive icon, which painterResource cannot draw.
            Image(painterResource(R.mipmap.ic_launcher_foreground), null, Modifier.size(40.dp))
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(2.dp))
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
    }
}

/** A wide expressive button, the accent's when `primary`. */
@Composable
private fun WideButton(label: String, icon: ImageVector?, primary: Boolean, enabled: Boolean = true, busy: Boolean = false, onClick: () -> Unit) {
    val shape = RoundedCornerShape(20.dp)
    val bg = if (primary) Palette.accent else Palette.surfaceContainerHigh
    val ink = if (primary) Palette.theme.onAccent else Palette.text
    Row(
        Modifier
            .fillMaxWidth()
            .height(56.dp)
            .clip(shape)
            .background(bg)
            .then(if (!primary) Modifier.border(Hairline, shape) else Modifier)
            .clickable(enabled = enabled && !busy, onClick = onClick),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (busy) {
            CircularProgressIndicator(Modifier.size(22.dp), color = ink, strokeWidth = 2.dp)
        } else {
            icon?.let {
                Icon(it, null, Modifier.size(22.dp), tint = ink)
                Spacer(Modifier.size(10.dp))
            }
            Text(label, color = ink, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
        }
    }
}

@Composable
private fun GlassCard(content: @Composable () -> Unit) {
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(24.dp))
            .background(Palette.surfaceContainer)
            .border(Hairline, RoundedCornerShape(24.dp))
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) { content() }
}

/** The line that says "or type it": a tap shows or hides the fields. */
@Composable
private fun OrLine(text: String, open: Boolean, toggle: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button, onClick = toggle).padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        HorizontalDivider(Modifier.weight(1f), color = Palette.line)
        Text(text, style = MaterialTheme.typography.labelMedium, color = Palette.muted, modifier = Modifier.padding(start = 12.dp, end = 4.dp))
        Icon(
            if (open) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
            null,
            Modifier.size(18.dp),
            tint = Palette.muted,
        )
        Spacer(Modifier.width(8.dp))
        HorizontalDivider(Modifier.weight(1f), color = Palette.line)
    }
}

@Composable
private fun SecureNote() {
    Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp), verticalAlignment = Alignment.Top) {
        Icon(Icons.Rounded.VerifiedUser, null, Modifier.size(18.dp), tint = Palette.good)
        Spacer(Modifier.size(8.dp))
        Text(stringResource(R.string.tailscale_note), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
    }
}

@Composable
fun ServersScreen(
    servers: List<Server>,
    open: (Server) -> Unit,
    add: () -> Unit,
    remove: (Server) -> Unit,
    rename: (Server, String) -> Unit,
    allAgents: () -> Unit,
    /** Keeps the wake details a computer paired before OFA gave them out has handed over. */
    wakeFound: (Server, Wake) -> Unit = { _, _ -> },
) {
    var naming by remember { mutableStateOf<Server?>(null) }
    val reach = rememberReach(servers, wakeFound)
    Glow {
        Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 20.dp, vertical = 16.dp)) {
            Spacer(Modifier.height(24.dp))
            Hero(stringResource(R.string.servers_title), stringResource(R.string.servers_hint))
            Spacer(Modifier.height(24.dp))
            LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (servers.isNotEmpty()) item(key = "all-agents") { AllAgentsCard(allAgents) }
                items(servers, key = { it.origin }) { server ->
                    ServerCard(server, reach[server.origin], open = { open(server) }, rename = { naming = server }, remove = { remove(server) })
                }
            }
            Spacer(Modifier.height(12.dp))
            WideButton(stringResource(R.string.add_server), Icons.Rounded.Add, primary = true, onClick = add)
        }
    }
    naming?.let { server -> AliasDialog(server, dismiss = { naming = null }) { rename(server, it); naming = null } }
}

@Composable
private fun AllAgentsCard(open: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(22.dp))
            .background(Palette.accentSoft)
            .border(Hairline, RoundedCornerShape(22.dp))
            .clickable(onClick = open)
            .padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.SmartToy, null, tint = Palette.accent)
        Spacer(Modifier.size(14.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.all_agents), style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
            Text(stringResource(R.string.all_agents_hint), style = MaterialTheme.typography.bodySmall, color = Palette.muted)
        }
        Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = Palette.muted)
    }
}

/** Asks what to call `server`; an empty name gives it back its address. */
@Composable
private fun AliasDialog(server: Server, dismiss: () -> Unit, save: (String) -> Unit) {
    var alias by remember(server.origin) { mutableStateOf(server.alias.orEmpty()) }
    AlertDialog(
        onDismissRequest = dismiss,
        containerColor = Palette.raised,
        shape = Popup.shape,
        title = { Text(stringResource(R.string.alias_title)) },
        text = {
            OutlinedTextField(
                alias,
                { alias = it.clip(MAX_ALIAS) },
                Modifier.fillMaxWidth(),
                placeholder = { Text(server.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                supportingText = { Text(stringResource(R.string.alias_hint)) },
                singleLine = true,
            )
        },
        dismissButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.cancel)) } },
        confirmButton = { Button(onClick = { save(alias) }) { Text(stringResource(R.string.save)) } },
    )
}

@Composable
private fun ServerCard(server: Server, reach: Reach?, open: () -> Unit, rename: () -> Unit, remove: () -> Unit) {
    val down = reach == Reach.Down
    val host = remember(server) { parseTarget(server.origin)?.host.orEmpty() }
    val tailnet = remember(host) { onTailnet(host) }
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(22.dp))
            .background(Palette.surfaceContainer)
            .border(Hairline, RoundedCornerShape(22.dp)),
    ) {
        Row(Modifier.fillMaxWidth().clickable(onClick = open).padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier
                    .size(46.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(Palette.accentSoft),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Computer, null, tint = Palette.accent)
            }
            Spacer(Modifier.size(14.dp))
            Column(Modifier.weight(1f)) {
                Text(server.label, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Spacer(Modifier.height(2.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (tailnet) {
                        Text(
                            "Tailscale",
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Medium,
                            color = Palette.good,
                            modifier = Modifier.clip(CircleShape).background(Palette.good.copy(alpha = 0.16f)).padding(horizontal = 6.dp, vertical = 2.dp),
                        )
                        Spacer(Modifier.size(6.dp))
                    }
                    Text(server.origin.removePrefix("http://"), style = MaterialTheme.typography.bodySmall, color = Palette.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            IconButton(onClick = rename) { Icon(Icons.Rounded.Edit, stringResource(R.string.rename), tint = Palette.muted) }
            IconButton(onClick = remove) { Icon(Icons.Rounded.DeleteOutline, stringResource(R.string.remove), tint = Palette.muted) }
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = Palette.muted)
        }
        // Only a silent computer is woken: a refusal means it is on and needs pairing again, not waking.
        if (reach == Reach.Refused) Text(
            stringResource(R.string.fleet_refused, server.label),
            style = MaterialTheme.typography.bodySmall,
            color = Palette.warn,
            modifier = Modifier.padding(start = 14.dp, end = 14.dp, bottom = 12.dp),
        )
        if (down && canWake(server)) WakeAction(server, woken = open, modifier = Modifier.padding(start = 14.dp, end = 14.dp, bottom = 12.dp))
    }
}

@Composable
fun PairScreen(origin: String?, cancel: (() -> Unit)?, paired: (Server) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var address by remember { mutableStateOf(origin.orEmpty()) }
    var pin by remember { mutableStateOf("") }
    var name by remember { mutableStateOf(Build.MODEL.orEmpty()) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    // Typing is the fallback to scanning, so it opens on its own only when
    // there is an address to finish, as when pairing again.
    var manual by rememberSaveable { mutableStateOf(!origin.isNullOrEmpty()) }
    val messages = Messages.current()

    fun pair() {
        val target = parseTarget(address)
        if (target == null) {
            error = messages.badAddress
            return
        }
        if (pin.length != 6) {
            error = messages.badCode
            return
        }
        busy = true
        error = null
        scope.launch {
            try {
                val answer = Api(target.origin, null).pair(pin, name.trim().clip(MAX_NAME))
                paired(Server(target.host, target.origin, answer.token, wake = answer.wake))
            } catch (failure: Exception) {
                error = messages.describe(failure)
            } finally {
                busy = false
            }
        }
    }

    fun scanned(raw: String?) {
        val target = raw?.let(::parseTarget)
        if (target == null) {
            error = messages.badQr
            return
        }
        address = target.origin
        target.code?.let {
            pin = it
            pair()
        }
    }

    Glow {
        Column(
            Modifier.fillMaxSize().safeDrawingPadding().imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Spacer(Modifier.height(4.dp))
            Hero(stringResource(R.string.pair_title), stringResource(R.string.pair_hint))
            Spacer(Modifier.height(4.dp))
            WideButton(stringResource(R.string.scan_qr), Icons.Rounded.QrCodeScanner, primary = true, enabled = !busy) {
                val options = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
                GmsBarcodeScanning.getClient(context, options).startScan()
                    .addOnSuccessListener { scanned(it.rawValue) }
                    .addOnFailureListener { error = messages.describe(it) }
            }
            // Shown whether or not the fields are: a failed scan says why here.
            error?.let { Text(it, color = Palette.bad, style = MaterialTheme.typography.bodySmall) }
            OrLine(stringResource(R.string.or_manual), manual) { manual = !manual }
            if (manual) {
                GlassCard {
                    OutlinedTextField(
                        address, { address = it }, Modifier.fillMaxWidth(),
                        label = { Text(stringResource(R.string.address)) },
                        placeholder = { Text("100.101.102.103:7878") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        // The six digits spaced out, as the computer's window shows them.
                        OutlinedTextField(
                            pin, { value -> pin = value.filter(Char::isDigit).take(6) }, Modifier.weight(1f),
                            label = { Text(stringResource(R.string.code)) },
                            singleLine = true,
                            textStyle = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 20.sp, letterSpacing = 6.sp, color = Palette.text),
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
                        )
                        OutlinedTextField(
                            name, { name = it.clip(MAX_NAME) }, Modifier.weight(1f),
                            label = { Text(stringResource(R.string.phone_name)) },
                            singleLine = true,
                        )
                    }
                    WideButton(stringResource(R.string.pair), null, primary = false, busy = busy, onClick = ::pair)
                }
            }
            cancel?.let {
                TextButton(onClick = it, modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.cancel), color = Palette.muted) }
            }
            SecureNote()
            Spacer(Modifier.height(8.dp))
        }
    }
}
