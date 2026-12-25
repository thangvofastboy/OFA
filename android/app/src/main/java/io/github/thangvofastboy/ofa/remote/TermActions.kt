package io.github.thangvofastboy.ofa.remote

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.WrapText
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.rounded.CenterFocusStrong
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.FitScreen
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.Navigation
import androidx.compose.material.icons.rounded.PauseCircle
import androidx.compose.material.icons.rounded.SaveAlt
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SelfImprovement
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Tab
import androidx.compose.material.icons.rounded.VerticalAlignBottom
import androidx.compose.material.icons.rounded.VerticalAlignTop
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import android.content.ActivityNotFoundException
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.CancellationException
import androidx.compose.ui.graphics.vector.ImageVector

/** The header's Actions menu for the terminal tab. */
@Composable
fun TerminalActions(
    expanded: Boolean,
    view: TermOptions,
    dismiss: () -> Unit,
    change: (TermOptions) -> Unit,
    toBottom: () -> Unit,
    toTop: () -> Unit,
    keys: () -> Unit,
    switcher: () -> Unit,
    newTab: () -> Unit,
    pcControl: (() -> Unit)? = null,
    capture: TermCapture,
    say: (String?) -> Unit,
) {
    val context = LocalContext.current
    val resolver = LocalFontFamilyResolver.current
    val scope = rememberCoroutineScope()
    val waiting = stringResource(R.string.terminal_waiting)
    val copied = stringResource(R.string.copied)
    val noApp = stringResource(R.string.no_app)
    val failed = stringResource(R.string.capture_failed)
    val copiedTail = stringResource(R.string.copied_tail)
    val copyFailed = stringResource(R.string.copy_failed)
    val nothing = stringResource(R.string.nothing_to_copy)
    // Outside the menu: a picker's answer arrives after the menu has left.
    val saver = rememberTermSaver(capture, view.hideInput, say)
    // What the tab holds: the loaded scrollback and the screen, input box hidden as it is on screen.
    fun copyAll() {
        val text = capture.text(view.hideInput) ?: return say(waiting)
        if (text.isBlank()) return say(nothing)
        val clip = clipTail(text)
        say(
            when {
                !copyText(context, clip) -> copyFailed
                clip.length < text.length -> copiedTail
                else -> copied
            },
        )
    }
    fun shareImage() {
        val frame = capture.frame ?: return say(waiting)
        scope.launch {
            try {
                val file = withContext(Dispatchers.Default) {
                    val bitmap = drawFrame(frame, view.hideInput, TextMeasurer(resolver, Density(1f), LayoutDirection.Ltr))
                    try {
                        withContext(Dispatchers.IO) { saveCapture(context, bitmap) }
                    } finally {
                        bitmap.recycle()
                    }
                }
                context.startActivity(shareIntent(context, file))
            } catch (_: ActivityNotFoundException) {
                say(noApp)
            } catch (failure: CancellationException) {
                throw failure
            } catch (_: OutOfMemoryError) {
                say(failed)
            } catch (_: Exception) {
                say(failed)
            }
        }
    }
    @Composable
    fun item(label: Int, icon: ImageVector, on: Boolean? = null, act: () -> Unit) {
        DropdownMenuItem(
            text = { Text(stringResource(label)) },
            leadingIcon = { Icon(icon, null, tint = Palette.muted) },
            trailingIcon = { if (on == true) Icon(Icons.Default.Check, null, tint = Palette.accent) },
            onClick = {
                act()
                dismiss()
            },
        )
    }
    SaasMenu(expanded = expanded, onDismissRequest = dismiss) {
        item(R.string.new_tab_action, Icons.Rounded.Tab, act = newTab)
        pcControl?.let { item(R.string.pc_control_title, Icons.Rounded.Computer, act = it) }
        HorizontalDivider()
        item(R.string.all_keys, Icons.Rounded.Keyboard, act = keys)
        item(R.string.quick_switch, Icons.Rounded.SwapHoriz, act = switcher)
        item(R.string.find, Icons.Rounded.Search, view.find) { change(view.copy(find = !view.find)) }
        HorizontalDivider()
        item(R.string.fit, Icons.Rounded.FitScreen, view.fit) { change(view.copy(fit = !view.fit)) }
        item(R.string.pane_only, Icons.Rounded.CenterFocusStrong, view.paneOnly) { change(view.copy(paneOnly = !view.paneOnly)) }
        item(R.string.freeze, Icons.Rounded.PauseCircle, view.freeze) { change(view.copy(freeze = !view.freeze)) }
        item(R.string.zen, Icons.Rounded.SelfImprovement, view.zen) { change(view.copy(zen = !view.zen)) }
        item(R.string.hide_input, Icons.Rounded.VisibilityOff, view.hideInput) { change(view.copy(hideInput = !view.hideInput)) }
        item(R.string.wrap_lines, Icons.AutoMirrored.Rounded.WrapText, view.wrap) { change(view.copy(wrap = !view.wrap)) }
        item(R.string.nav_keys, Icons.Rounded.Navigation, view.navKeys) { change(view.copy(navKeys = !view.navKeys)) }
        item(R.string.focus, Icons.Rounded.Fullscreen, view.focus) { change(view.copy(focus = !view.focus)) }
        HorizontalDivider()
        item(R.string.copy_all, Icons.Rounded.ContentCopy, act = ::copyAll)
        item(R.string.save_text, Icons.Rounded.SaveAlt, act = saver.text)
        item(R.string.save_image, Icons.Rounded.Image, act = saver.image)
        item(R.string.share_image, Icons.Rounded.Share, act = ::shareImage)
        HorizontalDivider()
        // A held screen would not show the computer scrolling.
        item(R.string.scroll_top, Icons.Rounded.VerticalAlignTop) { capture.release(); toTop() }
        item(R.string.scroll_bottom, Icons.Rounded.VerticalAlignBottom) { capture.release(); toBottom() }
    }
}
